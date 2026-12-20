use cairo_native::error::Error;
use tracing::debug;

use crate::LlvmMod;
use crate::context::CodegenArgs;
use crate::ptx_filter::{PtxFilter, PtxFilterConfig};

/// Link LLVM bitcode modules into PTX.
pub fn link(args: &CodegenArgs, modules: Vec<Vec<u8>>) -> Result<Vec<u8>, Error> {
    debug!("Codegenning crate into PTX");

    let cx = LlvmMod::new("link_tmp");

    let ptx_bytes = match crate::nvvm::codegen_bitcode_modules(args, modules, cx.llcx) {
        Ok(bytes) => bytes,
        Err(err) => {
            // TODO(RDambrosio016): maybe include the nvvm log with this fatal error
            return Err(Error::LLVMCompileError(err.to_string()))
        }
    };

    // If disassembly is requested, print PTX to stderr
    if args.disassemble.is_some()
        && let Ok(ptx_str) = std::str::from_utf8(&ptx_bytes)
    {
        let config = PtxFilterConfig::from_codegen_args(args);
        let filter = PtxFilter::new(config);
        let output = filter.filter(ptx_str);
        if !output.is_empty() {
            // Replace tabs with spaces for cleaner output
            let output = output.replace('\t', "    ");
            eprintln!("{output}");
        }
    }

    Ok(ptx_bytes)
}
