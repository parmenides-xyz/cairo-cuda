#![feature(extern_types)]

mod abi;
mod allocator;
mod asm;
mod attributes;
mod back;
mod builder;
mod common;
mod const_ty;
mod consts;
mod context;
mod ctx_intrinsics;
mod init;
mod int_replace;
mod intrinsic;
mod link;
mod llvm;
mod lto;
mod mono_item;
mod nvvm;
mod override_fns;
mod ptx_filter;
mod target;
mod ty;

pub use context::{CodegenArgs, DisassembleMode};

use cairo_lang_sierra::{ids::FunctionId, program::Program};
use cairo_native::{OptLevel, error::Error};
use std::ffi::CString;
use tracing::debug;

#[derive(Clone)]
pub struct NvvmCodegenBackend;

unsafe impl Send for NvvmCodegenBackend {}
unsafe impl Sync for NvvmCodegenBackend {}

impl NvvmCodegenBackend {
    pub fn name(&self) -> &'static str {
        "nvvm"
    }

    pub fn codegen_crate(
        &self,
        program: &Program,
        kernels: &[FunctionId],
        opt_level: OptLevel,
    ) -> Result<Vec<u8>, Error> {
        init::init();
        debug!("Codegen crate");
        let module = back::compile_codegen_unit(program, kernels)?;

        unsafe {
            back::optimize(&module, opt_level)?;
            back::codegen(&module)
        }
    }

    pub fn link(&self, args: &CodegenArgs, modules: Vec<Vec<u8>>) -> Result<Vec<u8>, Error> {
        link::link(args, modules)
    }
}

/// Create the LLVM module for the rest of the compilation, this houses
/// the LLVM bitcode we then add to the NVVM program and feed to libnvvm.
/// LLVM's codegen is never actually called.
pub(crate) unsafe fn create_module<'ll>(
    llcx: &'ll llvm::Context,
    mod_name: &str,
) -> &'ll llvm::Module {
    debug!("Creating llvm module with name `{}`", mod_name);
    let mod_name = CString::new(mod_name).expect("nul in module name");
    let llmod = unsafe { llvm::LLVMModuleCreateWithNameInContext(mod_name.as_ptr(), llcx) };

    let data_layout = CString::new(target::DATA_LAYOUT).unwrap();
    unsafe { llvm::LLVMSetDataLayout(llmod, data_layout.as_ptr()) };

    let target = CString::new(target::TARGET_TRIPLE).unwrap();
    unsafe { llvm::LLVMSetTarget(llmod, target.as_ptr()) };

    llmod
}

/// Wrapper over raw llvm structures
pub struct LlvmMod {
    llcx: &'static mut llvm::Context,
    llmod: *const llvm::Module,
}

unsafe impl Send for LlvmMod {}
unsafe impl Sync for LlvmMod {}

impl LlvmMod {
    pub fn new(name: &str) -> Self {
        unsafe {
            // TODO(RDambrosio016): does shouldDiscardNames affect NVVM at all?
            let llcx = llvm::LLVMCairoContextCreate(false);
            let llmod = create_module(llcx, name) as *const _;
            LlvmMod { llcx, llmod }
        }
    }
}

impl Drop for LlvmMod {
    fn drop(&mut self) {
        unsafe {
            llvm::LLVMContextDispose(&mut *(self.llcx as *mut _));
        }
    }
}
