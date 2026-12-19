use crate::llvm::{self, Type};
use cairo_native::error::{Error, Result};
use llvm_sys::{
    core::LLVMDisposeMessage,
    target_machine::{LLVMGetTargetFromTriple, LLVMTargetRef},
};
use std::{
    ffi::CStr,
    mem::MaybeUninit,
    ptr::{addr_of_mut, null_mut},
};

// This data layout must match `datalayout` in `crates/cairo_codegen_nvvm/libintrinsics.ll`.
// Both LLVM 7 and LLVM 21 accept this string; the explicit specs are equivalent to the
// defaults LLVM would fill in from the shorter `clang-19 -target nvptx64-nvidia-cuda`
// output.
pub const DATA_LAYOUT: &str = "e-p:64:64:64-i1:8:8-i8:8:8-i16:16:16-i32:32:32-i64:64:64-i128:128:128-f32:32:32-f64:64:64-v16:16:16-v32:32:32-v64:64:64-v128:128:128-n16:32:64";
pub const TARGET_TRIPLE: &str = "nvptx64-nvidia-cuda";
pub const POINTER_WIDTH: u32 = 64;
// Disable MergeFunctions LLVM optimisation pass because it can produce kernel
// functions that call other kernel functions, which is not supported by PTX ISA.
pub const MERGE_FUNCTIONS: bool = false;

/// The pointer width of the current target
pub(crate) unsafe fn usize_ty(llcx: &'_ llvm::Context) -> &'_ Type {
    unsafe { llvm::LLVMInt64TypeInContext(llcx) }
}

pub fn target() -> Result<LLVMTargetRef> {
    unsafe {
        let mut null = null_mut();
        let error_buffer = addr_of_mut!(null);

        let target_triple = c"nvptx64-nvidia-cuda".as_ptr();
        let mut target: MaybeUninit<LLVMTargetRef> = MaybeUninit::uninit();

        if LLVMGetTargetFromTriple(target_triple, target.as_mut_ptr(), error_buffer) != 0 {
            let error = CStr::from_ptr(*error_buffer);
            let err = error.to_string_lossy().to_string();
            LLVMDisposeMessage(*error_buffer);
            Err(Error::LLVMCompileError(err))?;
        }
        if !(*error_buffer).is_null() {
            LLVMDisposeMessage(*error_buffer);
        }

        Ok(target.assume_init())
    }
}
