//! Functions for overriding Cairo Native runtime bindings with GPU device functions.

#[cfg(feature = "llvm19")]
use crate::{LlvmMod, builder::unnamed, llvm, nvvm::{FunctionIter, GlobalIter, LIBCAIRO_RUNTIME}};
#[cfg(feature = "llvm19")]
use std::ffi::CString;

/// Override Cairo Native runtime bindings with the matching compiled GPU functions.
#[cfg(feature = "llvm19")]
pub(crate) fn define_or_override_fn(cx: &LlvmMod) {
    unsafe {
        let llmod = &*cx.llmod;
        if !GlobalIter::new(&llmod).any(|global| should_override(llvm::get_value_name(global))) {
            return;
        }
        let runtime = llvm::LLVMCairoParseBitcodeForLTO(
            cx.llcx,
            LIBCAIRO_RUNTIME.as_ptr(),
            LIBCAIRO_RUNTIME.len(),
            unnamed(),
            0,
        ).expect("Failed to parse runtime module bitcode");

        for function in FunctionIter::new(&runtime) {
            let name = llvm::get_value_name(function);
            if let Some(name) = name.strip_prefix(b"__nv_") {
                if should_override(name) {
                    let symbol = CString::new(name).unwrap();
                    if let Some(global) = llvm::LLVMGetNamedGlobal(llmod, symbol.as_ptr()) {
                        override_runtime_function(function, cx, global);
                    }
                }
            }
        }
        llvm_sys::core::LLVMDisposeModule(runtime as *const _ as *mut _);
    }
}

#[cfg(feature = "llvm19")]
fn should_override(name: &[u8]) -> bool {
    name.starts_with(b"cairo_native__")
}

#[cfg(feature = "llvm19")]
fn override_runtime_function(function: &llvm::Value, cx: &LlvmMod, global: &llvm::Value) {
    let nv_name = llvm::get_value_name(function);
    unsafe {
        let ty = llvm::LLVMCairoGetFunctionType(function);
        let llfn = llvm::get_or_insert_function(&*cx.llmod, nv_name.as_ptr().cast(), nv_name.len(), ty);
        llvm::LLVMSetInitializer(global, llfn);
        llvm::LLVMSetGlobalConstant(global, llvm::True);
        llvm::LLVMCairoSetLinkage(global, llvm::Linkage::InternalLinkage);
    }
}
