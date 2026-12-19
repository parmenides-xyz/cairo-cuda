use crate::builder::Builder;
use crate::llvm::{self, False, True, Type, TypeKind, Value};
use tracing::trace;

impl<'ll> Builder<'ll> {
    pub(crate) fn const_undef(&self, t: &'ll Type) -> &'ll Value {
        unsafe { llvm::LLVMGetUndef(t) }
    }

    pub(crate) fn const_int(&self, t: &'ll Type, i: i64) -> &'ll Value {
        unsafe { llvm::LLVMConstInt(t, i as u64, True) }
    }

    pub(crate) fn const_uint(&self, t: &'ll Type, i: u64) -> &'ll Value {
        debug_assert!(
            unsafe { llvm::LLVMCairoGetTypeKind(t) } == TypeKind::Integer,
            "only allows integer types in const_int"
        );
        unsafe { llvm::LLVMConstInt(t, i, False) }
    }

    pub(crate) fn const_uint_big(&self, t: &'ll Type, u: u128) -> &'ll Value {
        debug_assert!(
            unsafe { llvm::LLVMCairoGetTypeKind(t) } == TypeKind::Integer,
            "only allows integer types in const_uint_big"
        );
        unsafe {
            let words = [u as u64, (u >> 64) as u64];
            llvm::LLVMConstIntOfArbitraryPrecision(t, 2, words.as_ptr())
        }
    }

    pub(crate) fn const_bool(&self, val: bool) -> &'ll Value {
        self.const_uint(self.type_i1(), val as u64)
    }

    pub(crate) fn const_i32(&self, i: i32) -> &'ll Value {
        self.const_int(self.type_i32(), i as i64)
    }

    pub(crate) fn const_u64(&self, i: u64) -> &'ll Value {
        self.const_uint(self.type_i64(), i)
    }

    pub(crate) fn const_u128(&self, i: u128) -> &'ll Value {
        trace!("const_u128 i = {i:?}");
        trace!("{}", std::backtrace::Backtrace::force_capture());
        self.const_uint_big(self.type_i128(), i)
    }
}
