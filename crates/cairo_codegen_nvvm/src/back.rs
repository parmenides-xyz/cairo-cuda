use cairo_lang_sierra::{ids::FunctionId, program::Program};
use cairo_native::{
    error::Error,
    utils::{generate_function_name, walk_ir::walk_llvm_instructions},
};
use llvm_sys::{
    LLVMIntPredicate::{LLVMIntUGE, LLVMIntUGT, LLVMIntULE, LLVMIntULT},
    LLVMOpcode::{LLVMAdd, LLVMCall, LLVMICmp, LLVMSelect, LLVMSub},
    core::{LLVMGetCalledValue, LLVMGetICmpPredicate, LLVMGetInstructionOpcode, LLVMGetNumArgOperands, LLVMIsAFunction, LLVMInstructionEraseFromParent, LLVMPositionBuilderBefore},
};
use mlir_sys::mlirTranslateModuleToLLVMIR;
use std::ffi::CString;

use crate::llvm::{self};
use crate::{
    LlvmMod, abi, builder::Builder, context::NativeContext,
    int_replace::{get_transformed_type, transmute_llval},
    lto::ModuleBuffer, mono_item, nvvm,
};

pub fn llvm_err(msg: &str) -> Error {
    match llvm::last_error() {
        Some(err) => Error::LLVMCompileError(format!("{msg}: {err}")),
        None => Error::LLVMCompileError(msg.to_string()),
    }
}

pub fn to_llvm_opt_settings(
    cfg: cairo_native::OptLevel,
) -> (llvm::CodeGenOptLevel, llvm::CodeGenOptSize) {
    use cairo_native::OptLevel::*;
    match cfg {
        None => (llvm::CodeGenOptLevel::None, llvm::CodeGenOptSizeNone),
        Less => (llvm::CodeGenOptLevel::Less, llvm::CodeGenOptSizeNone),
        Default => (llvm::CodeGenOptLevel::Default, llvm::CodeGenOptSizeNone),
        Aggressive => (llvm::CodeGenOptLevel::Aggressive, llvm::CodeGenOptSizeNone),
    }
}

/// Compile a single module (in an nvvm context this means getting the llvm bitcode out of it)
pub(crate) unsafe fn codegen(module: &LlvmMod) -> Result<Vec<u8>, Error> {
    let llmod = unsafe { module.llmod.as_ref().unwrap() };

    #[cfg(feature = "llvm19")]
    if let Err(err) = llvm::verify_module(llmod) {
        return Err(Error::LLVMCompileError(err));
    }

    let thin = ModuleBuffer::new(llmod, false);
    let data = thin.data();

    Ok(data.to_vec())
}

/// Compile a Sierra program to an LLVM module.
pub fn compile_codegen_unit(program: &Program, kernels: &[FunctionId]) -> Result<LlvmMod, Error> {
    let native_context = NativeContext::new();
    let native_module = native_context.compile(program, true, Some(Default::default()), None)?;

    unsafe {
        let llcx = llvm::LLVMCairoContextCreate(false);
        let op = native_module.module().as_operation().to_raw();

        let llmod =
            mlirTranslateModuleToLLVMIR(op, llcx as *mut _ as *mut _) as *const llvm::Module;

        if llmod.is_null() {
            llvm::LLVMContextDispose(llcx);
            return Err(Error::LLVMCompileError(
                "MLIR to LLVM translation failed".into(),
            ));
        }

        let module = LlvmMod { llcx, llmod };
        crate::allocator::codegen(&module);
        #[cfg(feature = "llvm19")]
        crate::override_fns::define_or_override_fn(&module);
        {
            let mut replaced = Vec::new();
            let mut builder = Builder::with_cx(&module);

            walk_llvm_instructions(module.llmod as *mut _, |instruction| {
                let opcode = LLVMGetInstructionOpcode(instruction);
                if opcode == LLVMCall {
                    let value = &*(instruction as *const llvm::Value);
                    let ty = llvm::LLVMTypeOf(value);
                    if llvm::LLVMCairoGetTypeKind(ty) == llvm::TypeKind::Integer
                        && llvm::LLVMGetIntTypeWidth(ty) == 128
                    {
                        let callee = LLVMGetCalledValue(instruction);
                        if LLVMIsAFunction(callee).is_null() {
                            return;
                        }
                        let callee = &*(callee as *const llvm::Value);
                        if let Ok(name) = std::str::from_utf8(llvm::get_value_name(callee)) {
                            let args = (0..LLVMGetNumArgOperands(instruction))
                                .map(|i| llvm::LLVMGetOperand(value, i))
                                .collect::<Vec<_>>();
                            LLVMPositionBuilderBefore(builder.llbuilder as *mut _ as *mut _, instruction);
                            if let Some(result) = crate::intrinsic::handle_128_bit_intrinsic(&mut builder, name, &args) {
                                llvm::LLVMReplaceAllUsesWith(value, result);
                                replaced.push(instruction);
                            }
                        }
                    }
                    return;
                }
                if !matches!(opcode, LLVMAdd | LLVMSub | LLVMICmp | LLVMSelect) {
                    return;
                }

                let value = &*(instruction as *const llvm::Value);
                let ty = if opcode == LLVMICmp {
                    llvm::LLVMTypeOf(llvm::LLVMGetOperand(value, 0))
                } else {
                    llvm::LLVMTypeOf(value)
                };
                if llvm::LLVMCairoGetTypeKind(ty) != llvm::TypeKind::Integer
                    || llvm::LLVMGetIntTypeWidth(ty) != 256
                {
                    return;
                }
                if opcode == LLVMICmp && !matches!(LLVMGetICmpPredicate(instruction), LLVMIntUGE | LLVMIntUGT | LLVMIntULE | LLVMIntULT) {
                    return;
                }

                LLVMPositionBuilderBefore(builder.llbuilder as *mut _ as *mut _, instruction);
                let (vector_ty, _) = get_transformed_type(module.llcx, ty);
                let offset = if opcode == LLVMSelect { 1 } else { 0 };
                let lhs = transmute_llval(module.llcx, builder.llbuilder, llvm::LLVMGetOperand(value, offset), vector_ty);
                let rhs = transmute_llval(module.llcx, builder.llbuilder, llvm::LLVMGetOperand(value, offset + 1), vector_ty);
                let result = match opcode {
                    LLVMAdd => builder.emulate_i256_add(lhs, rhs),
                    LLVMSub => builder.emulate_i256_sub(lhs, rhs),
                    LLVMSelect => builder.select(llvm::LLVMGetOperand(value, 0), lhs, rhs),
                    LLVMICmp => match LLVMGetICmpPredicate(instruction) {
                        LLVMIntUGE => builder.emulate_i256_uge(lhs, rhs),
                        LLVMIntULE => builder.emulate_i256_uge(rhs, lhs),
                        LLVMIntULT => {
                            let ge = builder.emulate_i256_uge(lhs, rhs);
                            llvm::LLVMBuildNot(builder.llbuilder, ge, crate::builder::unnamed())
                        }
                        LLVMIntUGT => {
                            let le = builder.emulate_i256_uge(rhs, lhs);
                            llvm::LLVMBuildNot(builder.llbuilder, le, crate::builder::unnamed())
                        }
                        _ => unreachable!(),
                    },
                    _ => unreachable!(),
                };
                let result = if opcode == LLVMICmp {
                    result
                } else {
                    transmute_llval(module.llcx, builder.llbuilder, result, ty)
                };

                llvm::LLVMReplaceAllUsesWith(value, result);
                replaced.push(instruction);
            });

            for instruction in replaced {
                LLVMInstructionEraseFromParent(instruction);
            }
        }

        for kernel in kernels {
            let function_name = generate_function_name(kernel, true);
            let function_name = format!("_mlir_ciface_{function_name}");
            let symbol = CString::new(function_name.as_str())
                .map_err(|err| Error::LLVMCompileError(err.to_string()))?;
            let lldecl = llvm::LLVMGetNamedFunction(&*module.llmod, symbol.as_ptr())
                .ok_or_else(|| Error::LLVMCompileError(format!("Missing function {function_name}")))?;
            let lldecl = abi::generate_entry_point_wrapper(&module, lldecl, &function_name);
            mono_item::predefine_fn(module.llcx, &*module.llmod, lldecl, &function_name, true, false);
        }

        if !kernels.is_empty() {
            nvvm::internalize_pass(&*module.llmod, module.llcx);
        }

        Ok(module)
    }
}

/// Run LLVM optimization passes before serializing the module to bitcode.
pub(crate) unsafe fn optimize(
    module: &LlvmMod,
    optlvl: cairo_native::OptLevel,
) -> Result<(), Error> {
    #[cfg(feature = "llvm19")]
    unsafe {
        use cairo_native::error::panic::ToNativeAssertError;
        use llvm_sys::{
            error::{LLVMDisposeErrorMessage, LLVMGetErrorMessage},
            transforms::pass_builder::{LLVMCreatePassBuilderOptions, LLVMDisposePassBuilderOptions, LLVMRunPasses},
        };
        use std::ffi::CStr;

        let opt = match optlvl {
            cairo_native::OptLevel::None => 0,
            cairo_native::OptLevel::Less => 1,
            cairo_native::OptLevel::Default => 2,
            cairo_native::OptLevel::Aggressive => 3,
        };
        let passes = CString::new(format!("default<O{opt}>,globaldce"))
            .to_native_assert_error("only fails if the hardcoded string contains a null byte")?;
        let opts = LLVMCreatePassBuilderOptions();
        let error = LLVMRunPasses(module.llmod as *mut _, passes.as_ptr(), std::ptr::null_mut(), opts);
        LLVMDisposePassBuilderOptions(opts);
        if !error.is_null() {
            let msg = LLVMGetErrorMessage(error);
            let error = CStr::from_ptr(msg).to_string_lossy().into_owned();
            LLVMDisposeErrorMessage(msg);
            return Err(Error::LLVMCompileError(error));
        }
    }

    #[cfg(not(feature = "llvm19"))]
    unsafe {
        let llmod = &*module.llmod;
        let (opt_level, opt_size) = to_llvm_opt_settings(optlvl);

        let fpm = llvm::LLVMCreateFunctionPassManagerForModule(llmod);
        let mpm = llvm::LLVMCreatePassManager();

        with_llvm_pmb(llmod, opt_level, opt_size, &mut |b| {
            llvm::LLVMPassManagerBuilderPopulateFunctionPassManager(b, fpm);
            llvm::LLVMPassManagerBuilderPopulateModulePassManager(b, mpm);
        });

        // Finally, run the actual optimization passes
        llvm::LLVMCairoRunFunctionPassManager(fpm, llmod);
        llvm::LLVMRunPassManager(mpm, llmod);

        // Deallocate managers that we're now done with
        llvm::LLVMDisposePassManager(fpm);
        llvm::LLVMDisposePassManager(mpm);
    }

    Ok(())
}

unsafe fn with_llvm_pmb(
    llmod: &llvm::Module,
    opt_level: llvm::CodeGenOptLevel,
    opt_size: llvm::CodeGenOptSize,
    f: &mut impl FnMut(&llvm::PassManagerBuilder),
) {
    unsafe {
        use std::ptr;

        let builder = llvm::LLVMPassManagerBuilderCreate();
        // Enable loop vectorization at O2+ and SLP vectorization at O3,
        // matching the upstream compiler's default optimization settings.
        let vectorize_loop = matches!(
            opt_level,
            llvm::CodeGenOptLevel::Default | llvm::CodeGenOptLevel::Aggressive
        );
        let vectorize_slp = opt_level == llvm::CodeGenOptLevel::Aggressive;

        llvm::LLVMCairoConfigurePassManagerBuilder(
            builder,
            opt_level,
            crate::target::MERGE_FUNCTIONS,
            vectorize_slp,
            vectorize_loop,
            false,
            ptr::null(),
            ptr::null(),
        );

        llvm::LLVMPassManagerBuilderSetSizeLevel(builder, opt_size as u32);

        if opt_size != llvm::CodeGenOptSizeNone {
            llvm::LLVMPassManagerBuilderSetDisableUnrollLoops(builder, 1);
        }

        llvm::LLVMCairoAddBuilderLibraryInfo(builder, llmod, false);

        // Here we match what clang does (kinda). For O0 we only inline
        // always-inline functions (but don't add lifetime intrinsics), at O1 we
        // inline with lifetime intrinsics, and O2+ we add an inliner with a
        // thresholds copied from clang.
        match (opt_level, opt_size) {
            (llvm::CodeGenOptLevel::Aggressive, ..) => {
                llvm::LLVMPassManagerBuilderUseInlinerWithThreshold(builder, 275);
            }
            (_, llvm::CodeGenOptSizeDefault) => {
                llvm::LLVMPassManagerBuilderUseInlinerWithThreshold(builder, 75);
            }
            (_, llvm::CodeGenOptSizeAggressive) => {
                llvm::LLVMPassManagerBuilderUseInlinerWithThreshold(builder, 25);
            }
            (llvm::CodeGenOptLevel::None, ..) => {
                llvm::LLVMCairoAddAlwaysInlinePass(builder, false);
            }
            (llvm::CodeGenOptLevel::Less, ..) => {
                llvm::LLVMCairoAddAlwaysInlinePass(builder, true);
            }
            (llvm::CodeGenOptLevel::Default, ..) => {
                llvm::LLVMPassManagerBuilderUseInlinerWithThreshold(builder, 225);
            }
            (llvm::CodeGenOptLevel::Other, ..) => {
                unreachable!("CodeGenOptLevel::Other selected")
            }
        }

        f(builder);
        llvm::LLVMPassManagerBuilderDispose(builder);
    }
}
