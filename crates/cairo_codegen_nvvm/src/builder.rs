use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::CString;

use libc::{c_char, c_uint};
use tracing::trace;

use crate::LlvmMod;
use crate::llvm::{self, BasicBlock, IntPredicate, Type, Value};

mod emulate_i128;

pub(crate) enum CountZerosKind {
    Leading,
    Trailing,
}

// All Builders must have an llfn associated with them
#[must_use]
pub(crate) struct Builder<'ll> {
    pub llbuilder: &'ll mut llvm::Builder<'ll>,
    pub(crate) cx: &'ll LlvmMod,
    pub(crate) intrinsics: RefCell<HashMap<String, (&'ll Type, &'ll Value)>>,
    pub(crate) intrinsics_map: RefCell<HashMap<&'static str, (Vec<&'ll Type>, &'ll Type)>>,
}

impl Drop for Builder<'_> {
    fn drop(&mut self) {
        unsafe {
            llvm::LLVMDisposeBuilder(&mut *(self.llbuilder as *mut _));
        }
    }
}

const UNNAMED: *const c_char = c"".as_ptr();

/// Empty string, to be used where LLVM expects an instruction name, indicating
/// that the instruction is to be left unnamed (i.e. numbered, in textual IR).
pub(crate) fn unnamed() -> *const c_char {
    UNNAMED
}

macro_rules! imath_builder_methods {
    ($($self_:ident.$name:ident($($arg:ident),*) => $llvm_capi:ident => $op:block)+) => {
        $(fn $name(&mut $self_, $($arg: &'ll Value),*) -> &'ll Value {
            // Dispatch to i128 emulation when any operand is 128 bits wide.
            if $($self_.is_i128($arg))||*
                $op
            else {
                unsafe {
                    trace!("binary expr: {:?} with args {:?}", stringify!($name), [$($arg),*]);
                    llvm::$llvm_capi($self_.llbuilder, $($arg,)* UNNAMED)
                }
            }
        })+
    }
}

impl<'ll> Builder<'ll> {
    fn build(cx: &'ll LlvmMod, llbb: &'ll BasicBlock) -> Self {
        let bx = Builder::with_cx(cx);
        unsafe {
            llvm::LLVMPositionBuilderAtEnd(bx.llbuilder, llbb);
        }
        bx
    }

    fn llbb(&self) -> &'ll BasicBlock {
        unsafe { llvm::LLVMGetInsertBlock(self.llbuilder) }
    }

    fn append_block(cx: &'ll LlvmMod, llfn: &'ll Value, name: &str) -> &'ll BasicBlock {
        unsafe {
            let name = CString::new(name).unwrap();
            llvm::LLVMAppendBasicBlockInContext(cx.llcx, llfn, name.as_ptr())
        }
    }

    fn append_sibling_block(&mut self, name: &str) -> &'ll BasicBlock {
        Self::append_block(self.cx, self.llfn(), name)
    }

    fn cond_br(
        &mut self,
        cond: &'ll Value,
        then_llbb: &'ll BasicBlock,
        else_llbb: &'ll BasicBlock,
    ) {
        trace!("Cond br `{:?}`", cond);
        unsafe {
            llvm::LLVMBuildCondBr(self.llbuilder, cond, then_llbb, else_llbb);
        }
    }

    fn unreachable(&mut self) {
        trace!("Unreachable");
        unsafe {
            llvm::LLVMBuildUnreachable(self.llbuilder);
        }
    }

    pub(crate) fn with_cx(cx: &'ll LlvmMod) -> Self {
        // Create a fresh builder from the crate context.
        let llbuilder = unsafe { llvm::LLVMCreateBuilderInContext(cx.llcx) };
        let mut builder = Builder {
            llbuilder,
            cx,
            intrinsics: RefCell::new(HashMap::new()),
            intrinsics_map: RefCell::new(HashMap::new()),
        };
        builder.build_intrinsics_map();
        builder
    }

    pub fn llfn(&self) -> &'ll Value {
        unsafe { llvm::LLVMGetBasicBlockParent(self.llbb()) }
    }

    fn trunc(&mut self, val: &'ll Value, dest_ty: &'ll Type) -> &'ll Value {
        trace!("trunc {:?} to {:?}", val, dest_ty);
        unsafe { llvm::LLVMBuildTrunc(self.llbuilder, val, dest_ty, UNNAMED) }
    }

    fn intcast(&mut self, val: &'ll Value, dest_ty: &'ll Type, is_signed: bool) -> &'ll Value {
        trace!("Intcast `{:?}` to ty `{:?}`", val, dest_ty);
        unsafe { llvm::LLVMCairoBuildIntCast(self.llbuilder, val, dest_ty, is_signed) }
    }

    fn icmp(&mut self, op: IntPredicate, mut lhs: &'ll Value, rhs: &'ll Value) -> &'ll Value {
        trace!("Icmp lhs: `{:?}`, rhs: `{:?}`", lhs, rhs);
        // FIXME(FractalFir): Once again, a bunch of nosense to make the LLVM typed pointers happy.
        // Get rid of this as soon as we move past typed pointers.
        let lhs_ty = self.val_ty(lhs);
        let rhs_ty = self.val_ty(rhs);
        if lhs_ty != rhs_ty {
            lhs = unsafe {
                llvm::LLVMBuildBitCast(self.llbuilder, lhs, rhs_ty, c"icmp_cast".as_ptr())
            };
        }
        unsafe {
            llvm::LLVMBuildICmp(self.llbuilder, op as c_uint, lhs, rhs, unnamed())
        }
    }

    pub(crate) fn select(
        &mut self,
        mut cond: &'ll Value,
        then_val: &'ll Value,
        else_val: &'ll Value,
    ) -> &'ll Value {
        unsafe {
            if self.val_ty(cond) == llvm::LLVMVectorType(self.type_i1(), 2) {
                cond = self.const_bool(false);
            }
            llvm::LLVMBuildSelect(self.llbuilder, cond, then_val, else_val, unnamed())
        }
    }

    fn extract_value(&mut self, agg_val: &'ll Value, idx: u64) -> &'ll Value {
        trace!("extract value {:?}, {:?}", agg_val, idx);
        assert_eq!(idx as c_uint as u64, idx);
        unsafe { llvm::LLVMBuildExtractValue(self.llbuilder, agg_val, idx as c_uint, unnamed()) }
    }

    fn zext(&mut self, val: &'ll Value, dest_ty: &'ll Type) -> &'ll Value {
        trace!("Zext {:?} to {:?}", val, dest_ty);
        unsafe { llvm::LLVMBuildZExt(self.llbuilder, val, dest_ty, unnamed()) }
    }

    imath_builder_methods! {
        self.add(a, b) => LLVMBuildAdd => { self.emulate_i128_add(a, b) }
        self.unchecked_uadd(a, b) => LLVMBuildNUWAdd => { self.emulate_i128_add(a, b) }
        self.unchecked_sadd(a, b) => LLVMBuildNSWAdd => { self.emulate_i128_add(a, b) }

        self.sub(a, b) => LLVMBuildSub => { self.emulate_i128_sub(a, b) }
        self.unchecked_usub(a, b) => LLVMBuildNUWSub => { self.emulate_i128_sub(a, b) }
        self.unchecked_ssub(a, b) => LLVMBuildNSWSub => { self.emulate_i128_sub(a, b) }

        self.mul(a, b) => LLVMBuildMul => { self.emulate_i128_mul(a, b) }
        self.unchecked_umul(a, b) => LLVMBuildNUWMul => { self.emulate_i128_mul(a, b) }
        self.unchecked_smul(a, b) => LLVMBuildNSWMul => { self.emulate_i128_mul(a, b) }

        self.udiv(a, b) => LLVMBuildUDiv => { self.emulate_i128_udiv(a, b) }
        self.exactudiv(a, b) => LLVMBuildExactUDiv => { self.emulate_i128_udiv(a, b) }
        self.sdiv(a, b) => LLVMBuildSDiv => { self.emulate_i128_sdiv(a, b) }
        self.exactsdiv(a, b) => LLVMBuildExactSDiv => { self.emulate_i128_sdiv(a, b) }
        self.urem(a, b) => LLVMBuildURem => { self.emulate_i128_urem(a, b) }
        self.srem(a, b) => LLVMBuildSRem => { self.emulate_i128_srem(a, b) }

        self.shl(a, b) => LLVMBuildShl => {
            let b = self.trunc(b, self.type_i32());
            self.emulate_i128_shl(a, b)
        }
        self.lshr(a, b) => LLVMBuildLShr => {
            let b = self.trunc(b, self.type_i32());
            self.emulate_i128_lshr(a, b)
        }
        self.ashr(a, b) => LLVMBuildAShr => {
            let b = self.trunc(b, self.type_i32());
            self.emulate_i128_ashr(a, b)
        }

        self.and(a, b) => LLVMBuildAnd => { self.emulate_i128_and(a, b) }
        self.or(a, b) => LLVMBuildOr => { self.emulate_i128_or(a, b) }
        self.xor(a, b) => LLVMBuildXor => { self.emulate_i128_xor(a, b) }
        self.neg(a) => LLVMBuildNeg => { self.emulate_i128_neg(a) }
        self.not(a) => LLVMBuildNot => { self.emulate_i128_not(a) }
    }

    pub(crate) fn call(&mut self, llty: &'ll Type, llfn: &'ll Value, args: &[&'ll Value]) -> &'ll Value {
        trace!("Calling fn {:?} with args {:?}", llfn, args);
        unsafe {
            llvm::build_call2(
                self.llbuilder,
                llty,
                llfn,
                args.as_ptr(),
                args.len() as c_uint,
                None,
            )
        }
    }

    pub(crate) fn call_intrinsic(&mut self, intrinsic: &str, args: &[&'ll Value]) -> &'ll Value {
        let (ty, f) = self.get_intrinsic(intrinsic);
        self.call(ty, f, args)
    }
}
