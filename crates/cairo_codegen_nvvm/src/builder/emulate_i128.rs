use crate::llvm::{self, IntPredicate, Value};

use super::{Builder, CountZerosKind, UNNAMED};

impl<'ll> Builder<'ll> {
    pub(super) fn is_i128(&self, val: &'ll Value) -> bool {
        let ty = self.val_ty(val);
        if ty == self.type_i128() {
            return true;
        }
        if unsafe { llvm::LLVMCairoGetTypeKind(ty) == llvm::TypeKind::Integer } {
            unsafe { llvm::LLVMGetIntTypeWidth(ty) == 128 }
        } else {
            false
        }
    }

    // Helper to split i128 into low and high u64 parts
