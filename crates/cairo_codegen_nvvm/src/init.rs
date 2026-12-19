use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::llvm;

static POISONED: AtomicBool = AtomicBool::new(false);
static INIT: Once = Once::new();

pub(crate) fn init() {
    unsafe {
        // Before we touch LLVM, make sure that multithreading is enabled.
        INIT.call_once(|| {
            if llvm::LLVMStartMultithreaded() != 1 {
                // use an extra bool to make sure that all future usage of LLVM
                // cannot proceed despite the Once not running more than once.
                POISONED.store(true, Ordering::SeqCst);
            }

            configure_llvm();
        });

        if POISONED.load(Ordering::SeqCst) {
            panic!("couldn't enable multi-threaded LLVM");
        }
    }
}

unsafe fn configure_llvm() {
    unsafe { llvm::LLVMInitializePasses() };

    unsafe {
        llvm::LLVMInitializeNVPTXTarget();
        llvm::LLVMInitializeNVPTXTargetInfo();
        llvm::LLVMInitializeNVPTXTargetMC();
        llvm::LLVMInitializeNVPTXAsmPrinter();
    }
}
