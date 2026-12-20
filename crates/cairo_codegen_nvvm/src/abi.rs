use crate::LlvmMod;
use crate::attributes::{self, InlineAttr};
use crate::builder::Builder;
use crate::int_replace::{get_transformed_type, transmute_llval, type_needs_transformation};
use crate::llvm::{self, Value};
use crate::nvvm::FunctionIter;

pub(crate) fn generate_entry_point_wrapper<'ll>(
    module: &'ll LlvmMod,
    lldecl: &'ll Value,
    public_symbol: &str,
) -> &'ll Value {
    unsafe {
        let llcx = &*module.llcx;
        let llmod = &*module.llmod;
        let fn_ty = llvm::LLVMCairoGetFunctionType(lldecl);
        let llreturn_ty = llvm::LLVMGetReturnType(fn_ty);
        let (new_ret, ret_changed) = get_transformed_type(llcx, llreturn_ty);
        let returns_void = llvm::LLVMCairoGetTypeKind(llreturn_ty) == llvm::TypeKind::Void;

        let args = llvm::get_params(lldecl);
        let mut llargument_tys = Vec::with_capacity(args.len() + 1);
        let mut transformed_types = Vec::new();
        for (idx, arg) in args.iter().enumerate() {
            let llarg_ty = llvm::LLVMTypeOf(arg);
            let (new, changed) = get_transformed_type(llcx, llarg_ty);
            if changed {
                transformed_types.push((idx, llarg_ty));
            }
            llargument_tys.push(new);
        }

        if returns_void && !ret_changed && transformed_types.is_empty() {
            return lldecl;
        }
        if !returns_void {
            #[cfg(feature = "llvm19")]
            llargument_tys.push(llvm::LLVMPointerTypeInContext(llcx, 0));
            #[cfg(not(feature = "llvm19"))]
            llargument_tys.push(llvm::LLVMPointerType(new_ret, 0));
        }
        let ty = llvm::LLVMFunctionType(
            llvm::LLVMVoidTypeInContext(llcx),
            llargument_tys.as_ptr(),
            llargument_tys.len() as u32,
            llvm::False,
        );

        let inner_function_name = format!("impl${public_symbol}");
        llvm::set_value_name(lldecl, inner_function_name.as_bytes());
        llvm::LLVMCairoSetLinkage(lldecl, llvm::Linkage::InternalLinkage);

        let wrapper = llvm::get_or_insert_function(
            llmod,
            public_symbol.as_ptr().cast(),
            public_symbol.len(),
            ty,
        );
        let block = llvm::LLVMAppendBasicBlockInContext(llcx, wrapper, c"entry".as_ptr());
        let builder = Builder::with_cx(module);
        llvm::LLVMPositionBuilderAtEnd(builder.llbuilder, block);

        let mut args = Vec::with_capacity(args.len());
        for i in 0..llvm::LLVMCountParamTypes(fn_ty) {
            args.push(llvm::get_param(wrapper, i));
        }
        for (idx, old_ty) in transformed_types {
            args[idx] = transmute_llval(llcx, builder.llbuilder, args[idx], old_ty);
        }

        let result = llvm::build_call2(
            builder.llbuilder,
            fn_ty,
            lldecl,
            args.as_ptr(),
            args.len() as u32,
            None,
        );
        if !returns_void {
            let result = if ret_changed {
                transmute_llval(llcx, builder.llbuilder, result, new_ret)
            } else {
                result
            };
            llvm::LLVMBuildStore(
                builder.llbuilder,
                result,
                llvm::get_param(wrapper, args.len() as u32),
            );
        }
        llvm::LLVMBuildRetVoid(builder.llbuilder);

        // Inline the original functions so NVVM sees the transformed signatures.
        let iter = FunctionIter::new(&llmod);
        for function in iter {
            if llvm::LLVMIsDeclaration(function) == llvm::True {
                continue;
            }
            if type_needs_transformation(llvm::LLVMCairoGetFunctionReturnType(function))
                || llvm::get_params(function)
                    .iter()
                    .any(|arg| type_needs_transformation(llvm::LLVMTypeOf(arg)))
            {
                llvm::Attribute::NoInline.unapply_llfn(llvm::AttributePlace::Function, function);
                attributes::inline(function, InlineAttr::Always);
            }
        }
        wrapper
    }
}
