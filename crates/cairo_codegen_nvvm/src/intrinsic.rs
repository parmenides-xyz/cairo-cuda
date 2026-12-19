use tracing::trace;

use crate::builder::{Builder, CountZerosKind};
use crate::llvm::Value;

pub(crate) fn handle_128_bit_intrinsic<'ll>(
    b: &mut Builder<'ll>,
    name: &str,
    args: &[&'ll Value],
) -> Option<&'ll Value> {
    Some(match name {
        "llvm.ctlz.i128" | "llvm.cttz.i128" => {
            // TODO(@LegNeato): LLVM 7.1 doesn't have llvm.ctlz.i128/llvm.cttz.i128
            // When we upgrade NVVM, we can call the real intrinsic directly
            let kind = if name == "llvm.ctlz.i128" {
                CountZerosKind::Leading
            } else {
                CountZerosKind::Trailing
            };
            let is_nonzero = unsafe { llvm_sys::core::LLVMConstIntGetZExtValue(args[1] as *const _ as *mut _) != 0 };
            b.emulate_i128_count_zeros(args[0], kind, is_nonzero)
        }
        "llvm.ctpop.i128" => {
            // TODO(@LegNeato): LLVM 7.1 doesn't have llvm.ctpop.i128
            // When we upgrade NVVM, we can call the real intrinsic directly
            b.emulate_i128_ctpop(args[0])
        }
        "llvm.bswap.i128" => {
            // TODO(@LegNeato): LLVM 7.1 doesn't have llvm.bswap.i128 (added in LLVM 9.0)
            // When we upgrade NVVM, we can call the real intrinsic directly
            // For now, emulate it by swapping the two i64 halves and byte-swapping each
            b.emulate_i128_bswap(args[0])
        }
        "llvm.bitreverse.i128" => {
            // TODO(@LegNeato): LLVM 7.1 doesn't have llvm.bitreverse.i128
            // When we upgrade NVVM, we can call the real intrinsic directly
            b.emulate_i128_bitreverse(args[0])
        }
        "llvm.fshl.i128" | "llvm.fshr.i128" if args[0] == args[1] => {
            // TODO(@LegNeato): LLVM 7.1 doesn't have llvm.fshl.i128/llvm.fshr.i128
            // When we upgrade NVVM, we can call the real intrinsic directly
            let is_left = name == "llvm.fshl.i128";
            let val = args[0];
            let shift = args[2];
            b.emulate_i128_rotate(val, shift, is_left)
        }
        _ => return None,
    })
}

impl<'ll> Builder<'ll> {
    pub(crate) fn abort(&mut self) {
        trace!("Generate abort call");
        self.call_intrinsic("llvm.trap", &[]);
    }

    pub(crate) fn assume(&mut self, val: &'ll Value) {
        trace!("Generate assume call with `{:?}`", val);
        self.call_intrinsic("llvm.assume", &[val]);
    }

    pub(crate) fn expect(&mut self, cond: &'ll Value, expected: bool) -> &'ll Value {
        trace!("Generate expect call with `{:?}`, {}", cond, expected);
        self.call_intrinsic("llvm.expect.i1", &[cond, self.const_bool(expected)])
    }
}
