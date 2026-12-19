use crate::builder::Builder;
use crate::llvm::{Type, Value};

impl<'ll> Builder<'ll> {
    pub(crate) fn declare_intrinsic(&self, key: &str) -> Option<(&'ll Type, &'ll Value)> {
        let map = self.intrinsics_map.borrow();
        let (args, ret) = map.get(key)?;
        Some(self.insert_intrinsic(key, Some(args), ret))
    }

    #[rustfmt::skip] // stop rustfmt from making this 2k lines
    pub(crate) fn build_intrinsics_map(&mut self) {
        let mut map = self.intrinsics_map.borrow_mut();

        macro_rules! ifn {
            ($map:expr, $($name:literal)|*, fn($($arg:expr),*) -> $ret:expr) => {
                for name in [$($name),*] {
                    map.insert(name, (vec![$($arg),*], $ret));
                }
            };
        }

        let void = self.type_void();
        let i1 = self.type_i1();
        let t_i64 = self.type_i64();
        let t_i64_i1 = self.type_struct(&[t_i64, i1], false);

        ifn!(map, "llvm.trap" | "llvm.sideeffect", fn() -> void);
        ifn!(map, "llvm.assume", fn(i1) -> void);
        ifn!(map, "llvm.expect.i1", fn(i1, i1) -> i1);
        ifn!(map, "llvm.uadd.with.overflow.i64", fn(t_i64, t_i64) -> t_i64_i1);
        ifn!(map, "llvm.usub.with.overflow.i64", fn(t_i64, t_i64) -> t_i64_i1);
        ifn!(map, "llvm.ctpop.i64", fn(t_i64) -> t_i64);
        ifn!(map, "llvm.bitreverse.i64", fn(t_i64) -> t_i64);
        ifn!(map, "llvm.bswap.i64", fn(t_i64) -> t_i64);
        ifn!(map, "llvm.ctlz.i64", fn(t_i64, i1) -> t_i64);
        ifn!(map, "llvm.cttz.i64", fn(t_i64, i1) -> t_i64);
    }
}
