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
    fn split_i128(&mut self, val: &'ll Value) -> (&'ll Value, &'ll Value) {
        let vec_ty = self.type_vector(self.type_i64(), 2);
        let bitcast = unsafe { llvm::LLVMBuildBitCast(self.llbuilder, val, vec_ty, UNNAMED) };
        let lo = unsafe {
            llvm::LLVMBuildExtractElement(self.llbuilder, bitcast, self.const_i32(0), UNNAMED)
        };
        let hi = unsafe {
            llvm::LLVMBuildExtractElement(self.llbuilder, bitcast, self.const_i32(1), UNNAMED)
        };

        (lo, hi)
    }

    fn ensure_i128(&mut self, val: &'ll Value) -> &'ll Value {
        if self.val_ty(val) == self.type_i128() {
            val
        } else {
            unsafe { llvm::LLVMBuildBitCast(self.llbuilder, val, self.type_i128(), UNNAMED) }
        }
    }
