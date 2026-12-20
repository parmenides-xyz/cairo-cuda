#![no_std]
#![allow(non_snake_case)]
extern crate alloc;

#[cfg(target_arch = "nvptx64")]
use alloc::alloc::*;
#[cfg(target_arch = "nvptx64")]
use core::ffi::c_void;

#[cfg(target_arch = "nvptx64")]
unsafe extern "C" {
    pub fn malloc(size: usize) -> *mut c_void;

    pub fn free(ptr: *mut c_void);
}

pub struct CUDAAllocator;

#[cfg(target_arch = "nvptx64")]
unsafe impl GlobalAlloc for CUDAAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        unsafe { malloc(layout.size()) as *mut u8 }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, _layout: Layout) {
        unsafe {
            free(ptr as *mut _);
        }
    }
}

#[cfg(target_arch = "nvptx64")]
#[global_allocator]
pub static GLOBAL_ALLOCATOR: CUDAAllocator = CUDAAllocator;

use starknet_types_core::felt::{Felt, NonZeroFelt};

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    unsafe extern "C" {
        fn __nvvm_trap() -> !;
    }

    unsafe { __nvvm_trap() };
}

#[export_name = "__nv_cairo_native__felt252_mul"]
pub extern "C" fn cairo_native__felt252_mul(dst: &mut [u8; 32], lhs: &[u8; 32], rhs: &[u8; 32]) {
    let lhs = felt_from_raw_le_bytes(lhs);
    let rhs = Felt::from_bytes_le(rhs);
    let product = lhs * rhs;
    *dst = felt_raw_to_le_bytes(&product);
}

#[export_name = "__nv_cairo_native__felt252_div"]
pub extern "C" fn cairo_native__felt252_div(dst: &mut [u8; 32], lhs: &[u8; 32], rhs: &[u8; 32]) {
    let lhs = felt_from_raw_le_bytes(lhs);
    let rhs = NonZeroFelt::from_felt_unchecked(Felt::from_bytes_le(rhs));
    *dst = felt_raw_to_le_bytes(&lhs.field_div(&rhs));
}

fn felt_from_raw_le_bytes(buffer: &[u8; 32]) -> Felt {
    let mut limbs = [0u64; 4];
    for (i, limb) in limbs.iter_mut().enumerate() {
        *limb = u64::from_le_bytes(buffer[i * 8..i * 8 + 8].try_into().unwrap());
    }
    limbs.reverse();
    Felt::from_raw(limbs)
}

fn felt_raw_to_le_bytes(value: &Felt) -> [u8; 32] {
    let limbs = value.to_raw_reversed();
    let mut buffer = [0u8; 32];
    for (i, limb) in limbs.iter().enumerate() {
        buffer[i * 8..i * 8 + 8].copy_from_slice(&limb.to_le_bytes());
    }
    buffer
}

use core::ffi::c_int;

#[inline(always)]
pub unsafe fn compare_bytes(s1: *const u8, s2: *const u8, n: usize) -> c_int {
    let mut i = 0;
    while i < n {
        let a = *s1.wrapping_add(i);
        let b = *s2.wrapping_add(i);
        if a != b {
            return c_int::from(a) - c_int::from(b);
        }
        i += 1;
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn memcmp(s1: *const u8, s2: *const u8, n: usize) -> core::ffi::c_int {
    compare_bytes(s1, s2, n)
}

use core::ops::Mul;
use lambdaworks_math::field::fields::mersenne31::extensions::Degree4ExtensionField;
use starknet_curve::curve_params::BETA;
use starknet_types_core::{curve::{AffinePoint, ProjectivePoint}, hash::StarkHash, qm31::QM31};

pub const EC_POINT_NUM_FELTS: usize = 2;
pub const EC_STATE_NUM_FELTS: usize = 3;

pub(crate) fn felt_from_slot(slot: &[u8; 32]) -> Felt {
    let mut slot = *slot;
    slot[31] &= 0x0F;
    Felt::from_bytes_le(&slot)
}

#[export_name = "__nv_cairo_native__u8_square_root"]
pub extern "C" fn cairo_native__u8_square_root(value: u8) -> u8 {
    value.isqrt()
}

#[export_name = "__nv_cairo_native__u16_square_root"]
pub extern "C" fn cairo_native__u16_square_root(value: u16) -> u8 {
    value.isqrt() as u8
}

#[export_name = "__nv_cairo_native__u32_square_root"]
pub extern "C" fn cairo_native__u32_square_root(value: u32) -> u16 {
    value.isqrt() as u16
}

#[export_name = "__nv_cairo_native__u64_square_root"]
pub extern "C" fn cairo_native__u64_square_root(value: u64) -> u32 {
    value.isqrt() as u32
}

#[export_name = "__nv_cairo_native__u128_square_root"]
pub extern "C" fn cairo_native__u128_square_root(value: u128) -> u64 {
    value.isqrt() as u64
}

#[export_name = "__nv_cairo_native__u256_square_root"]
pub extern "C" fn cairo_native__u256_square_root(lo: u128, hi: u128) -> u128 {
    let value = crypto_bigint::U256::from_words([
        lo as u64,
        (lo >> 64) as u64,
        hi as u64,
        (hi >> 64) as u64,
    ]);
    let root = value.sqrt_vartime().to_words();
    u128::from(root[0]) | (u128::from(root[1]) << 64)
}

#[export_name = "__nv_cairo_native__libfunc__pedersen"]
pub unsafe extern "C" fn cairo_native__libfunc__pedersen(
    dst: &mut [u8; 32],
    lhs: &[u8; 32],
    rhs: &[u8; 32],
) {
    let mut lhs = *lhs;
    let mut rhs = *rhs;

    lhs[31] &= 0x0F;
    rhs[31] &= 0x0F;

    let lhs = Felt::from_bytes_le(&lhs);
    let rhs = Felt::from_bytes_le(&rhs);

    let res = starknet_types_core::hash::Pedersen::hash(&lhs, &rhs);
    *dst = res.to_bytes_le();
}

#[export_name = "__nv_cairo_native__libfunc__hades_permutation"]
pub unsafe extern "C" fn cairo_native__libfunc__hades_permutation(
    op0: &mut [u8; 32],
    op1: &mut [u8; 32],
    op2: &mut [u8; 32],
) {
    op0[31] &= 0x0F;
    op1[31] &= 0x0F;
    op2[31] &= 0x0F;

    let mut state = [
        Felt::from_bytes_le(op0),
        Felt::from_bytes_le(op1),
        Felt::from_bytes_le(op2),
    ];

    starknet_types_core::hash::Poseidon::hades_permutation(&mut state);

    *op0 = state[0].to_bytes_le();
    *op1 = state[1].to_bytes_le();
    *op2 = state[2].to_bytes_le();
}

#[export_name = "__nv_cairo_native__libfunc__blake_compress"]
pub unsafe extern "C" fn cairo_native__libfunc__blake_compress(
    out_state: &mut [u32; 8],
    state: &[u32; 8],
    message: &[u32; 16],
    count_bytes: u32,
    finalize: bool,
) {
    let new_state = blake_utils::blake2s_compress(
        state,
        message,
        count_bytes,
        0,
        if finalize { 0xFFFFFFFF } else { 0 },
        0,
    );

    *out_state = new_state;
}

#[export_name = "__nv_cairo_native__libfunc__ec__ec_point_from_x_nz"]
pub unsafe extern "C" fn cairo_native__libfunc__ec__ec_point_from_x_nz(
    point_ptr: &mut [[u8; 32]; EC_POINT_NUM_FELTS],
) -> bool {
    let x = felt_from_slot(&point_ptr[0]);

    let x2 = x * x;
    let x3 = x2 * x;
    let alpha_x_plus_beta = x + BETA;
    let rhs = x3 + alpha_x_plus_beta;
    let y = rhs
        .sqrt()
        .unwrap_or_else(|| (Felt::THREE * rhs).sqrt().unwrap());
    let y = y.min(-y);

    match AffinePoint::new(x, y) {
        Ok(point) => {
            point_ptr[1] = point.y().to_bytes_le();
            true
        }
        Err(_) => false,
    }
}

#[export_name = "__nv_cairo_native__libfunc__ec__ec_point_try_new_nz"]
pub unsafe extern "C" fn cairo_native__libfunc__ec__ec_point_try_new_nz(
    point_ptr: &mut [[u8; 32]; EC_POINT_NUM_FELTS],
) -> bool {
    let x = felt_from_slot(&point_ptr[0]);
    let y = felt_from_slot(&point_ptr[1]);

    match AffinePoint::new(x, y) {
        Ok(point) => {
            point_ptr[0] = point.x().to_bytes_le();
            point_ptr[1] = point.y().to_bytes_le();
            true
        }
        Err(_) => false,
    }
}

fn ec_read_state(state_ptr: &[[u8; 32]; EC_STATE_NUM_FELTS]) -> ProjectivePoint {
    ProjectivePoint::new_unchecked(
        felt_from_slot(&state_ptr[0]),
        felt_from_slot(&state_ptr[1]),
        felt_from_slot(&state_ptr[2]),
    )
}

fn ec_write_state(state_ptr: &mut [[u8; 32]; EC_STATE_NUM_FELTS], state: &ProjectivePoint) {
    state_ptr[0] = state.x().to_bytes_le();
    state_ptr[1] = state.y().to_bytes_le();
    state_ptr[2] = state.z().to_bytes_le();
}

#[export_name = "__nv_cairo_native__libfunc__ec__ec_state_add"]
pub unsafe extern "C" fn cairo_native__libfunc__ec__ec_state_add(
    state_ptr: &mut [[u8; 32]; EC_STATE_NUM_FELTS],
    point_ptr: &[[u8; 32]; EC_POINT_NUM_FELTS],
) {
    let mut state = ec_read_state(state_ptr);
    let point = ProjectivePoint::from_affine_unchecked(
        felt_from_slot(&point_ptr[0]),
        felt_from_slot(&point_ptr[1]),
    );

    state += &point;
    ec_write_state(state_ptr, &state);
}

#[export_name = "__nv_cairo_native__libfunc__ec__ec_state_add_mul"]
pub unsafe extern "C" fn cairo_native__libfunc__ec__ec_state_add_mul(
    state_ptr: &mut [[u8; 32]; EC_STATE_NUM_FELTS],
    scalar_ptr: &[u8; 32],
    point_ptr: &[[u8; 32]; EC_POINT_NUM_FELTS],
) {
    let mut state = ec_read_state(state_ptr);
    let point = ProjectivePoint::from_affine_unchecked(
        felt_from_slot(&point_ptr[0]),
        felt_from_slot(&point_ptr[1]),
    );

    state += &point.mul(felt_from_slot(scalar_ptr));
    ec_write_state(state_ptr, &state);
}

#[export_name = "__nv_cairo_native__libfunc__ec__ec_state_try_finalize_nz"]
pub unsafe extern "C" fn cairo_native__libfunc__ec__ec_state_try_finalize_nz(
    point_ptr: &mut [[u8; 32]; EC_POINT_NUM_FELTS],
    state_ptr: &[[u8; 32]; EC_STATE_NUM_FELTS],
) -> bool {
    match ec_read_state(state_ptr).to_affine() {
        Ok(point) => {
            point_ptr[0] = point.x().to_bytes_le();
            point_ptr[1] = point.y().to_bytes_le();
            true
        }
        Err(_) => {
            *point_ptr = [[0u8; 32]; EC_POINT_NUM_FELTS];
            false
        }
    }
}

#[export_name = "__nv_cairo_native__libfunc__qm31__qm31_add"]
pub unsafe extern "C" fn cairo_native__libfunc__qm31__qm31_add(
    lhs: &[u32; 4],
    rhs: &[u32; 4],
    res: &mut [u32; 4],
) {
    let lhs = QM31(Degree4ExtensionField::const_from_coefficients(
        lhs[0], lhs[1], lhs[2], lhs[3],
    ));
    let rhs = QM31(Degree4ExtensionField::const_from_coefficients(
        rhs[0], rhs[1], rhs[2], rhs[3],
    ));

    *res = qm31_to_representative_coefficients(lhs + rhs);
}

#[export_name = "__nv_cairo_native__libfunc__qm31__qm31_sub"]
pub unsafe extern "C" fn cairo_native__libfunc__qm31__qm31_sub(
    lhs: &[u32; 4],
    rhs: &[u32; 4],
    res: &mut [u32; 4],
) {
    let lhs = QM31(Degree4ExtensionField::const_from_coefficients(
        lhs[0], lhs[1], lhs[2], lhs[3],
    ));
    let rhs = QM31(Degree4ExtensionField::const_from_coefficients(
        rhs[0], rhs[1], rhs[2], rhs[3],
    ));

    *res = qm31_to_representative_coefficients(lhs - rhs);
}

#[export_name = "__nv_cairo_native__libfunc__qm31__qm31_mul"]
pub unsafe extern "C" fn cairo_native__libfunc__qm31__qm31_mul(
    lhs: &[u32; 4],
    rhs: &[u32; 4],
    res: &mut [u32; 4],
) {
    let lhs = QM31(Degree4ExtensionField::const_from_coefficients(
        lhs[0], lhs[1], lhs[2], lhs[3],
    ));
    let rhs = QM31(Degree4ExtensionField::const_from_coefficients(
        rhs[0], rhs[1], rhs[2], rhs[3],
    ));

    *res = qm31_to_representative_coefficients(lhs * rhs);
}

#[export_name = "__nv_cairo_native__libfunc__qm31__qm31_div"]
pub unsafe extern "C" fn cairo_native__libfunc__qm31__qm31_div(
    lhs: &[u32; 4],
    rhs: &[u32; 4],
    res: &mut [u32; 4],
) {
    let lhs = QM31(Degree4ExtensionField::const_from_coefficients(
        lhs[0], lhs[1], lhs[2], lhs[3],
    ));
    let rhs = QM31(Degree4ExtensionField::const_from_coefficients(
        rhs[0], rhs[1], rhs[2], rhs[3],
    ));

    *res = qm31_to_representative_coefficients((lhs / rhs).expect("rhs should not be a QM31 0"));
}

pub fn qm31_to_representative_coefficients(qm31: QM31) -> [u32; 4] {
    let [a, b] = qm31.0.value();

    let [c1, c2] = a.value();
    let [c3, c4] = b.value();

    [
        c1.representative(),
        c2.representative(),
        c3.representative(),
        c4.representative(),
    ]
}

mod blake_utils {

    use core::ops::Shl;
    use alloc::{vec, vec::Vec};

    pub const IV: [u32; 8] = [
        0x6A09E667, 0xBB67AE85, 0x3C6EF372, 0xA54FF53A, 0x510E527F, 0x9B05688C, 0x1F83D9AB, 0x5BE0CD19,
    ];

    const SIGMA: [[usize; 16]; 10] = [
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
        [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
        [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
        [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
        [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
        [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
        [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
        [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
        [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
        [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
    ];

    fn right_rot(value: u32, n: u32) -> u32 {
        (value >> n) | ((value & (1_u32.shl(n) - 1)) << (32 - n))
    }

    fn mix(a: u32, b: u32, c: u32, d: u32, m0: u32, m1: u32) -> (u32, u32, u32, u32) {
        let a = a.wrapping_add(b).wrapping_add(m0);
        let d = right_rot(d ^ a, 16);
        let c = c.wrapping_add(d);
        let b = right_rot(b ^ c, 12);
        let a = a.wrapping_add(b).wrapping_add(m1);
        let d = right_rot(d ^ a, 8);
        let c = c.wrapping_add(d);
        let b = right_rot(b ^ c, 7);
        (a, b, c, d)
    }

    fn blake_round(mut state: Vec<u32>, message: &[u32; 16], sigma: [usize; 16]) -> Vec<u32> {
        (state[0], state[4], state[8], state[12]) = mix(
            state[0],
            state[4],
            state[8],
            state[12],
            message[sigma[0]],
            message[sigma[1]],
        );
        (state[1], state[5], state[9], state[13]) = mix(
            state[1],
            state[5],
            state[9],
            state[13],
            message[sigma[2]],
            message[sigma[3]],
        );
        (state[2], state[6], state[10], state[14]) = mix(
            state[2],
            state[6],
            state[10],
            state[14],
            message[sigma[4]],
            message[sigma[5]],
        );
        (state[3], state[7], state[11], state[15]) = mix(
            state[3],
            state[7],
            state[11],
            state[15],
            message[sigma[6]],
            message[sigma[7]],
        );
        (state[0], state[5], state[10], state[15]) = mix(
            state[0],
            state[5],
            state[10],
            state[15],
            message[sigma[8]],
            message[sigma[9]],
        );
        (state[1], state[6], state[11], state[12]) = mix(
            state[1],
            state[6],
            state[11],
            state[12],
            message[sigma[10]],
            message[sigma[11]],
        );
        (state[2], state[7], state[8], state[13]) = mix(
            state[2],
            state[7],
            state[8],
            state[13],
            message[sigma[12]],
            message[sigma[13]],
        );
        (state[3], state[4], state[9], state[14]) = mix(
            state[3],
            state[4],
            state[9],
            state[14],
            message[sigma[14]],
            message[sigma[15]],
        );
        state
    }

    pub fn blake2s_compress(
        h: &[u32; 8],
        message: &[u32; 16],
        t0: u32,
        t1: u32,
        f0: u32,
        f1: u32,
    ) -> [u32; 8] {
        let mut state = h.to_vec();
        state.extend(&IV[0..4]);
        state.extend(&vec![
            (IV[4] ^ t0),
            (IV[5] ^ t1),
            (IV[6] ^ f0),
            (IV[7] ^ f1),
        ]);
        for sigma_list in SIGMA {
            state = blake_round(state, message, sigma_list);
        }
        let mut new_state = [0; 8];
        for i in 0..8 {
            new_state[i] = h[i] ^ state[i] ^ state[8 + i];
        }
        new_state
    }
}
