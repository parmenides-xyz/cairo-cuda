use crate::attributes::NvvmAttributes;
use crate::llvm;
use tracing::trace;

pub(crate) fn predefine_fn(
    llcx: &llvm::Context,
    llmod: &llvm::Module,
    lldecl: &llvm::Value,
    symbol_name: &str,
    kernel: bool,
    used: bool,
) {
    let nvvm_attrs = NvvmAttributes { kernel, used, ..Default::default() };
    unsafe {
        // if this function is marked as being a kernel, add it
        // to nvvm.annotations per the nvvm ir docs.
        if nvvm_attrs.kernel {
            trace!("Marking function `{:?}` as a kernel", symbol_name);
            let kernel = llvm::LLVMMDStringInContext(llcx, "kernel".as_ptr().cast(), 6);
            let mdvals = &[lldecl, kernel, llvm::LLVMConstInt(llvm::LLVMInt32TypeInContext(llcx), 1, llvm::False)];
            let node =
                llvm::LLVMMDNodeInContext(llcx, mdvals.as_ptr(), mdvals.len() as u32);
            llvm::LLVMAddNamedMetadataOperand(
                llmod,
                c"nvvm.annotations".as_ptr().cast(),
                node,
            );
        }
        if nvvm_attrs.used {
            trace!("Marking function `{:?}` as used", symbol_name);
            let mdvals = &[lldecl];
            let node =
                llvm::LLVMMDNodeInContext(llcx, mdvals.as_ptr(), mdvals.len() as u32);
            llvm::LLVMAddNamedMetadataOperand(
                llmod,
                c"cg_nvvm_used".as_ptr().cast(),
                node,
            );
        }
    }
}
