use crate::LlvmMod;
use crate::llvm::{self, False, True};
use crate::target;

// adapted from rustc_codegen_llvm
pub(crate) fn codegen(mods: &LlvmMod) {
    unsafe {
        let llcx = &*mods.llcx;
        let llmod = mods.llmod.as_ref().unwrap();
        let Some(global) = llvm::LLVMGetNamedGlobal(llmod, c"cairo_native__arena_alloc".as_ptr()) else {
            return;
        };
        let usize = target::usize_ty(llcx);
        #[cfg(feature = "llvm19")]
        let i8p = llvm::LLVMPointerTypeInContext(llcx, 0);
        #[cfg(not(feature = "llvm19"))]
        let i8p = llvm::LLVMPointerType(llvm::LLVMInt8TypeInContext(llcx), 0);

        let args = [usize, usize];
        let ty = llvm::LLVMFunctionType(i8p, args.as_ptr(), args.len() as u32, False);
        let from_name = "__nv_cairo_native__arena_alloc";
        let llfn = llvm::get_or_insert_function(llmod, from_name.as_ptr().cast(), from_name.len(), ty);

        // CUDA device malloc is aligned for the layouts produced by Cairo Native.
        let malloc_ty = llvm::LLVMFunctionType(i8p, &usize, 1, False);
        let to_name = "malloc";
        let callee = llvm::get_or_insert_function(llmod, to_name.as_ptr().cast(), to_name.len(), malloc_ty);

        let llbb = llvm::LLVMAppendBasicBlockInContext(llcx, llfn, c"entry".as_ptr());
        let llbuilder = llvm::LLVMCreateBuilderInContext(llcx);
        llvm::LLVMPositionBuilderAtEnd(llbuilder, llbb);
        let args = [llvm::get_param(llfn, 0)];
        let ret = llvm::build_call2(llbuilder, malloc_ty, callee, args.as_ptr(), args.len() as u32, None);
        llvm::LLVMSetTailCall(ret, True);
        llvm::LLVMBuildRet(llbuilder, ret);
        llvm::LLVMDisposeBuilder(llbuilder);

        llvm::LLVMSetInitializer(global, llfn);
        llvm::LLVMSetGlobalConstant(global, True);
        llvm::LLVMCairoSetLinkage(global, llvm::Linkage::InternalLinkage);
    }
}
