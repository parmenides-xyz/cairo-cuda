use crate::llvm;
use tracing::trace;

pub struct ModuleBuffer(&'static mut llvm::ModuleBuffer);

unsafe impl Send for ModuleBuffer {}
unsafe impl Sync for ModuleBuffer {}

impl ModuleBuffer {
    pub(crate) fn new(m: &llvm::Module, is_thin: bool) -> ModuleBuffer {
        if is_thin {
            trace!(
                "serializing thin-LTO input via full-module bitcode; ThinLTO-specific shim APIs remain unwired"
            );
        }
        ModuleBuffer(unsafe { llvm::LLVMCairoModuleBufferCreate(m) })
    }
}

impl ModuleBuffer {
    pub(crate) fn data(&self) -> &[u8] {
        unsafe {
            trace!("Retrieving data in module buffer");
            let ptr = llvm::LLVMCairoModuleBufferPtr(self.0);
            let len = llvm::LLVMCairoModuleBufferLen(self.0);
            std::slice::from_raw_parts(ptr, len)
        }
    }
}

impl Drop for ModuleBuffer {
    fn drop(&mut self) {
        unsafe {
            llvm::LLVMCairoModuleBufferFree(&mut *(self.0 as *mut _));
        }
    }
}
