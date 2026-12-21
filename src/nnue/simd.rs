use crate::nnue::constants::{
    EVAL_SCALE, HALF_HL, HL_SIZE, L1_CHUNKS, L1_DEQUANT, L1_INPUTS, L2_DUAL_SIZE, L2_SIZE, L3_SIZE,
    NNZ_LUT, OUT_BUCKETS, PSQT_DEQUANT,
};
use crate::nnue::network::NetworkData;
use crate::nnue::scalar;

#[inline(always)]
#[allow(unreachable_code)]
pub fn active_backend_name() -> &'static str {
    #[cfg(all(
        target_arch = "x86_64",
        target_feature = "avx512f",
        target_feature = "avx512bw",
        target_feature = "avx512vl",
        target_feature = "avx512vnni"
    ))]
    {
        return "AVX-512+VNNI+BMI2 (compile-time)";
    }
    #[cfg(all(
        target_arch = "x86_64",
        target_feature = "avx2",
        target_feature = "bmi2"
    ))]
    {
        return "AVX2+BMI2 (compile-time)";
    }
    #[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
    {
        return "AVX2 (compile-time)";
    }
    #[cfg(all(target_arch = "x86_64", not(target_feature = "avx2")))]
    {
        if std::is_x86_feature_detected!("avx2") {
            return "AVX2 (runtime)";
        }
    }
    #[cfg(target_arch = "aarch64")]
    {
        return "NEON (compile-time)";
    }
    #[allow(unreachable_code)]
    "Scalar"
}

#[inline(always)]
fn use_avx2() -> bool {
    #[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
    {
        true
    }
    #[cfg(all(target_arch = "x86_64", not(target_feature = "avx2")))]
    {
        std::is_x86_feature_detected!("avx2")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        false
    }
}

/// Specialized 1-add + 1-sub copy kernel (quiet moves): reads `src` once, writes `dst` once.
#[inline]
#[allow(unreachable_code)]
pub fn ft_copy_add1_sub1(
    src_acc: &[i16; HL_SIZE],
    dst_acc: &mut [i16; HL_SIZE],
    src_psqt: &[i32; OUT_BUCKETS],
    dst_psqt: &mut [i32; OUT_BUCKETS],
    add_idx: usize,
    sub_idx: usize,
    net: &NetworkData,
) {
    #[cfg(all(
        target_arch = "x86_64",
        target_feature = "avx512f",
        target_feature = "avx512bw",
        target_feature = "avx512vl",
        target_feature = "avx512vnni"
    ))]
    {
        unsafe {
            avx512::ft_copy_add1_sub1(src_acc, dst_acc, src_psqt, dst_psqt, add_idx, sub_idx, net);
        }
        return;
    }
    #[cfg(target_arch = "x86_64")]
    if use_avx2() {
        unsafe {
            avx2::ft_copy_add1_sub1(src_acc, dst_acc, src_psqt, dst_psqt, add_idx, sub_idx, net);
        }
        return;
    }
    #[cfg(target_arch = "aarch64")]
    {
        unsafe {
            neon::ft_copy_add1_sub1(src_acc, dst_acc, src_psqt, dst_psqt, add_idx, sub_idx, net);
        }
        return;
    }

    let aw = &net.l0w[add_idx];
    let sw = &net.l0w[sub_idx];
    for i in 0..HL_SIZE {
        dst_acc[i] = src_acc[i].wrapping_add(aw[i]).wrapping_sub(sw[i]);
    }
    let ap = &net.psqt[add_idx];
    let sp = &net.psqt[sub_idx];
    for b in 0..OUT_BUCKETS {
        dst_psqt[b] = src_psqt[b] + ap[b] as i32 - sp[b] as i32;
    }
}

/// Specialized 1-add + 2-sub copy kernel (captures): reads `src` once, writes `dst` once.
#[inline]
#[allow(clippy::too_many_arguments, unreachable_code)]
pub fn ft_copy_add1_sub2(
    src_acc: &[i16; HL_SIZE],
    dst_acc: &mut [i16; HL_SIZE],
    src_psqt: &[i32; OUT_BUCKETS],
    dst_psqt: &mut [i32; OUT_BUCKETS],
    add_idx: usize,
    sub1_idx: usize,
    sub2_idx: usize,
    net: &NetworkData,
) {
    #[cfg(all(
        target_arch = "x86_64",
        target_feature = "avx512f",
        target_feature = "avx512bw",
        target_feature = "avx512vl",
        target_feature = "avx512vnni"
    ))]
    {
        unsafe {
            avx512::ft_copy_add1_sub2(
                src_acc, dst_acc, src_psqt, dst_psqt, add_idx, sub1_idx, sub2_idx, net,
            );
        }
        return;
    }
    #[cfg(target_arch = "x86_64")]
    if use_avx2() {
        unsafe {
            avx2::ft_copy_add1_sub2(
                src_acc, dst_acc, src_psqt, dst_psqt, add_idx, sub1_idx, sub2_idx, net,
            );
        }
        return;
    }
    #[cfg(target_arch = "aarch64")]
    {
        unsafe {
            neon::ft_copy_add1_sub2(
                src_acc, dst_acc, src_psqt, dst_psqt, add_idx, sub1_idx, sub2_idx, net,
            );
        }
        return;
    }

    let aw = &net.l0w[add_idx];
    let s1 = &net.l0w[sub1_idx];
    let s2 = &net.l0w[sub2_idx];
    for i in 0..HL_SIZE {
        dst_acc[i] = src_acc[i]
            .wrapping_add(aw[i])
            .wrapping_sub(s1[i])
            .wrapping_sub(s2[i]);
    }
    let ap = &net.psqt[add_idx];
    let sp1 = &net.psqt[sub1_idx];
    let sp2 = &net.psqt[sub2_idx];
    for b in 0..OUT_BUCKETS {
        dst_psqt[b] = src_psqt[b] + ap[b] as i32 - sp1[b] as i32 - sp2[b] as i32;
    }
}

/// General delta copy kernel: applies `adds` and `subs` from `src` into `dst` in 128-element tiles.
#[inline]
#[allow(unreachable_code)]
pub fn ft_copy_delta(
    src_acc: &[i16; HL_SIZE],
    dst_acc: &mut [i16; HL_SIZE],
    src_psqt: &[i32; OUT_BUCKETS],
    dst_psqt: &mut [i32; OUT_BUCKETS],
    adds: &[usize],
    subs: &[usize],
    net: &NetworkData,
) {
    #[cfg(all(
        target_arch = "x86_64",
        target_feature = "avx512f",
        target_feature = "avx512bw",
        target_feature = "avx512vl",
        target_feature = "avx512vnni"
    ))]
    {
        unsafe {
            avx512::ft_copy_delta(src_acc, dst_acc, src_psqt, dst_psqt, adds, subs, net);
        }
        return;
    }
    #[cfg(target_arch = "x86_64")]
    if use_avx2() {
        unsafe {
            avx2::ft_copy_delta(src_acc, dst_acc, src_psqt, dst_psqt, adds, subs, net);
        }
        return;
    }
    #[cfg(target_arch = "aarch64")]
    {
        unsafe {
            neon::ft_copy_delta(src_acc, dst_acc, src_psqt, dst_psqt, adds, subs, net);
        }
        return;
    }

    dst_acc.copy_from_slice(src_acc);
    for &idx in adds {
        let w = &net.l0w[idx];
        for i in 0..HL_SIZE {
            dst_acc[i] = dst_acc[i].wrapping_add(w[i]);
        }
    }
    for &idx in subs {
        let w = &net.l0w[idx];
        for i in 0..HL_SIZE {
            dst_acc[i] = dst_acc[i].wrapping_sub(w[i]);
        }
    }

    *dst_psqt = *src_psqt;
    for &idx in adds {
        let p = &net.psqt[idx];
        for b in 0..OUT_BUCKETS {
            dst_psqt[b] += p[b] as i32;
        }
    }
    for &idx in subs {
        let p = &net.psqt[idx];
        for b in 0..OUT_BUCKETS {
            dst_psqt[b] -= p[b] as i32;
        }
    }
}

/// Single-pass Finny Table update + store into `dst_acc` & `dst_psqt` (no second memcpy).
#[inline]
#[allow(unreachable_code)]
pub fn ft_update_finny_and_copy(
    finny_acc: &mut [i16; HL_SIZE],
    dst_acc: &mut [i16; HL_SIZE],
    finny_psqt: &mut [i32; OUT_BUCKETS],
    dst_psqt: &mut [i32; OUT_BUCKETS],
    adds: &[usize],
    subs: &[usize],
    net: &NetworkData,
) {
    #[cfg(all(
        target_arch = "x86_64",
        target_feature = "avx512f",
        target_feature = "avx512bw",
        target_feature = "avx512vl",
        target_feature = "avx512vnni"
    ))]
    {
        unsafe {
            avx512::ft_update_finny_and_copy(
                finny_acc, dst_acc, finny_psqt, dst_psqt, adds, subs, net,
            );
        }
        return;
    }
    #[cfg(target_arch = "x86_64")]
    if use_avx2() {
        unsafe {
            avx2::ft_update_finny_and_copy(
                finny_acc, dst_acc, finny_psqt, dst_psqt, adds, subs, net,
            );
        }
        return;
    }
    #[cfg(target_arch = "aarch64")]
    {
        unsafe {
            neon::ft_update_finny_and_copy(
                finny_acc, dst_acc, finny_psqt, dst_psqt, adds, subs, net,
            );
        }
        return;
    }

    for &idx in adds {
        let w = &net.l0w[idx];
        for i in 0..HL_SIZE {
            finny_acc[i] = finny_acc[i].wrapping_add(w[i]);
        }
        let p = &net.psqt[idx];
        for b in 0..OUT_BUCKETS {
            finny_psqt[b] += p[b] as i32;
        }
    }
    for &idx in subs {
        let w = &net.l0w[idx];
        for i in 0..HL_SIZE {
            finny_acc[i] = finny_acc[i].wrapping_sub(w[i]);
        }
        let p = &net.psqt[idx];
        for b in 0..OUT_BUCKETS {
            finny_psqt[b] -= p[b] as i32;
        }
    }
    dst_acc.copy_from_slice(finny_acc);
    *dst_psqt = *finny_psqt;
}

/// SIMD forward pass from precomputed accumulators (bit-exact `max_abs_diff == 0` vs scalar).
#[inline]
#[allow(unreachable_code)]
pub fn forward_simd(
    acc: &[[i16; HL_SIZE]; 2],
    psqt_acc: &[[i32; OUT_BUCKETS]; 2],
    stm: usize,
    out_bucket: usize,
    net: &NetworkData,
) -> i32 {
    #[cfg(all(
        target_arch = "x86_64",
        target_feature = "avx512f",
        target_feature = "avx512bw",
        target_feature = "avx512vl",
        target_feature = "avx512vnni"
    ))]
    {
        return unsafe { avx512::forward_avx512(acc, psqt_acc, stm, out_bucket, net) };
    }
    #[cfg(target_arch = "x86_64")]
    if use_avx2() {
        return unsafe { avx2::forward_avx2(acc, psqt_acc, stm, out_bucket, net) };
    }
    #[cfg(target_arch = "aarch64")]
    {
        return unsafe { neon::forward_neon(acc, psqt_acc, stm, out_bucket, net) };
    }
    #[allow(unreachable_code)]
    {
        let (cp, _, _, _) = scalar::forward_scalar(acc, psqt_acc, stm, out_bucket, net);
        cp
    }
}

#[cfg(target_arch = "x86_64")]
mod avx2 {
    use super::*;
    use std::arch::x86_64::*;

    #[repr(C, align(64))]
    struct AlignedFtOut([u8; L1_INPUTS]);

    #[repr(C, align(64))]
    struct AlignedHl2([f32; L2_DUAL_SIZE]);

    #[repr(C, align(64))]
    struct AlignedL3Prods([f32; L3_SIZE]);

    #[target_feature(enable = "avx2")]
    pub unsafe fn ft_copy_add1_sub1(
        src_acc: &[i16; HL_SIZE],
        dst_acc: &mut [i16; HL_SIZE],
        src_psqt: &[i32; OUT_BUCKETS],
        dst_psqt: &mut [i32; OUT_BUCKETS],
        add_idx: usize,
        sub_idx: usize,
        net: &NetworkData,
    ) {
        let src = src_acc.as_ptr();
        let dst = dst_acc.as_mut_ptr();
        let aw = net.l0w.get_unchecked(add_idx).as_ptr();
        let sw = net.l0w.get_unchecked(sub_idx).as_ptr();

        let mut i = 0usize;
        while i < HL_SIZE {
            let mut r0 = _mm256_load_si256(src.add(i) as *const __m256i);
            let mut r1 = _mm256_load_si256(src.add(i + 16) as *const __m256i);
            let mut r2 = _mm256_load_si256(src.add(i + 32) as *const __m256i);
            let mut r3 = _mm256_load_si256(src.add(i + 48) as *const __m256i);
            let mut r4 = _mm256_load_si256(src.add(i + 64) as *const __m256i);
            let mut r5 = _mm256_load_si256(src.add(i + 80) as *const __m256i);
            let mut r6 = _mm256_load_si256(src.add(i + 96) as *const __m256i);
            let mut r7 = _mm256_load_si256(src.add(i + 112) as *const __m256i);

            r0 = _mm256_add_epi16(r0, _mm256_load_si256(aw.add(i) as *const __m256i));
            r1 = _mm256_add_epi16(r1, _mm256_load_si256(aw.add(i + 16) as *const __m256i));
            r2 = _mm256_add_epi16(r2, _mm256_load_si256(aw.add(i + 32) as *const __m256i));
            r3 = _mm256_add_epi16(r3, _mm256_load_si256(aw.add(i + 48) as *const __m256i));
            r4 = _mm256_add_epi16(r4, _mm256_load_si256(aw.add(i + 64) as *const __m256i));
            r5 = _mm256_add_epi16(r5, _mm256_load_si256(aw.add(i + 80) as *const __m256i));
            r6 = _mm256_add_epi16(r6, _mm256_load_si256(aw.add(i + 96) as *const __m256i));
            r7 = _mm256_add_epi16(r7, _mm256_load_si256(aw.add(i + 112) as *const __m256i));

            r0 = _mm256_sub_epi16(r0, _mm256_load_si256(sw.add(i) as *const __m256i));
            r1 = _mm256_sub_epi16(r1, _mm256_load_si256(sw.add(i + 16) as *const __m256i));
            r2 = _mm256_sub_epi16(r2, _mm256_load_si256(sw.add(i + 32) as *const __m256i));
            r3 = _mm256_sub_epi16(r3, _mm256_load_si256(sw.add(i + 48) as *const __m256i));
            r4 = _mm256_sub_epi16(r4, _mm256_load_si256(sw.add(i + 64) as *const __m256i));
            r5 = _mm256_sub_epi16(r5, _mm256_load_si256(sw.add(i + 80) as *const __m256i));
            r6 = _mm256_sub_epi16(r6, _mm256_load_si256(sw.add(i + 96) as *const __m256i));
            r7 = _mm256_sub_epi16(r7, _mm256_load_si256(sw.add(i + 112) as *const __m256i));

            _mm256_store_si256(dst.add(i) as *mut __m256i, r0);
            _mm256_store_si256(dst.add(i + 16) as *mut __m256i, r1);
            _mm256_store_si256(dst.add(i + 32) as *mut __m256i, r2);
            _mm256_store_si256(dst.add(i + 48) as *mut __m256i, r3);
            _mm256_store_si256(dst.add(i + 64) as *mut __m256i, r4);
            _mm256_store_si256(dst.add(i + 80) as *mut __m256i, r5);
            _mm256_store_si256(dst.add(i + 96) as *mut __m256i, r6);
            _mm256_store_si256(dst.add(i + 112) as *mut __m256i, r7);
            i += 128;
        }

        let mut p = _mm256_loadu_si256(src_psqt.as_ptr() as *const __m256i);
        let pa = _mm256_cvtepi16_epi32(_mm_loadu_si128(
            net.psqt.get_unchecked(add_idx).as_ptr() as *const __m128i
        ));
        let ps = _mm256_cvtepi16_epi32(_mm_loadu_si128(
            net.psqt.get_unchecked(sub_idx).as_ptr() as *const __m128i
        ));
        p = _mm256_sub_epi32(_mm256_add_epi32(p, pa), ps);
        _mm256_storeu_si256(dst_psqt.as_mut_ptr() as *mut __m256i, p);
    }

    #[target_feature(enable = "avx2")]
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn ft_copy_add1_sub2(
        src_acc: &[i16; HL_SIZE],
        dst_acc: &mut [i16; HL_SIZE],
        src_psqt: &[i32; OUT_BUCKETS],
        dst_psqt: &mut [i32; OUT_BUCKETS],
        add_idx: usize,
        sub1_idx: usize,
        sub2_idx: usize,
        net: &NetworkData,
    ) {
        let src = src_acc.as_ptr();
        let dst = dst_acc.as_mut_ptr();
        let aw = net.l0w.get_unchecked(add_idx).as_ptr();
        let s1 = net.l0w.get_unchecked(sub1_idx).as_ptr();
        let s2 = net.l0w.get_unchecked(sub2_idx).as_ptr();

        let mut i = 0usize;
        while i < HL_SIZE {
            let mut r0 = _mm256_load_si256(src.add(i) as *const __m256i);
            let mut r1 = _mm256_load_si256(src.add(i + 16) as *const __m256i);
            let mut r2 = _mm256_load_si256(src.add(i + 32) as *const __m256i);
            let mut r3 = _mm256_load_si256(src.add(i + 48) as *const __m256i);
            let mut r4 = _mm256_load_si256(src.add(i + 64) as *const __m256i);
            let mut r5 = _mm256_load_si256(src.add(i + 80) as *const __m256i);
            let mut r6 = _mm256_load_si256(src.add(i + 96) as *const __m256i);
            let mut r7 = _mm256_load_si256(src.add(i + 112) as *const __m256i);

            r0 = _mm256_add_epi16(r0, _mm256_load_si256(aw.add(i) as *const __m256i));
            r1 = _mm256_add_epi16(r1, _mm256_load_si256(aw.add(i + 16) as *const __m256i));
            r2 = _mm256_add_epi16(r2, _mm256_load_si256(aw.add(i + 32) as *const __m256i));
            r3 = _mm256_add_epi16(r3, _mm256_load_si256(aw.add(i + 48) as *const __m256i));
            r4 = _mm256_add_epi16(r4, _mm256_load_si256(aw.add(i + 64) as *const __m256i));
            r5 = _mm256_add_epi16(r5, _mm256_load_si256(aw.add(i + 80) as *const __m256i));
            r6 = _mm256_add_epi16(r6, _mm256_load_si256(aw.add(i + 96) as *const __m256i));
            r7 = _mm256_add_epi16(r7, _mm256_load_si256(aw.add(i + 112) as *const __m256i));

            r0 = _mm256_sub_epi16(r0, _mm256_load_si256(s1.add(i) as *const __m256i));
            r1 = _mm256_sub_epi16(r1, _mm256_load_si256(s1.add(i + 16) as *const __m256i));
            r2 = _mm256_sub_epi16(r2, _mm256_load_si256(s1.add(i + 32) as *const __m256i));
            r3 = _mm256_sub_epi16(r3, _mm256_load_si256(s1.add(i + 48) as *const __m256i));
            r4 = _mm256_sub_epi16(r4, _mm256_load_si256(s1.add(i + 64) as *const __m256i));
            r5 = _mm256_sub_epi16(r5, _mm256_load_si256(s1.add(i + 80) as *const __m256i));
            r6 = _mm256_sub_epi16(r6, _mm256_load_si256(s1.add(i + 96) as *const __m256i));
            r7 = _mm256_sub_epi16(r7, _mm256_load_si256(s1.add(i + 112) as *const __m256i));

            r0 = _mm256_sub_epi16(r0, _mm256_load_si256(s2.add(i) as *const __m256i));
            r1 = _mm256_sub_epi16(r1, _mm256_load_si256(s2.add(i + 16) as *const __m256i));
            r2 = _mm256_sub_epi16(r2, _mm256_load_si256(s2.add(i + 32) as *const __m256i));
            r3 = _mm256_sub_epi16(r3, _mm256_load_si256(s2.add(i + 48) as *const __m256i));
            r4 = _mm256_sub_epi16(r4, _mm256_load_si256(s2.add(i + 64) as *const __m256i));
            r5 = _mm256_sub_epi16(r5, _mm256_load_si256(s2.add(i + 80) as *const __m256i));
            r6 = _mm256_sub_epi16(r6, _mm256_load_si256(s2.add(i + 96) as *const __m256i));
            r7 = _mm256_sub_epi16(r7, _mm256_load_si256(s2.add(i + 112) as *const __m256i));

            _mm256_store_si256(dst.add(i) as *mut __m256i, r0);
            _mm256_store_si256(dst.add(i + 16) as *mut __m256i, r1);
            _mm256_store_si256(dst.add(i + 32) as *mut __m256i, r2);
            _mm256_store_si256(dst.add(i + 48) as *mut __m256i, r3);
            _mm256_store_si256(dst.add(i + 64) as *mut __m256i, r4);
            _mm256_store_si256(dst.add(i + 80) as *mut __m256i, r5);
            _mm256_store_si256(dst.add(i + 96) as *mut __m256i, r6);
            _mm256_store_si256(dst.add(i + 112) as *mut __m256i, r7);
            i += 128;
        }

        let mut p = _mm256_loadu_si256(src_psqt.as_ptr() as *const __m256i);
        let pa = _mm256_cvtepi16_epi32(_mm_loadu_si128(
            net.psqt.get_unchecked(add_idx).as_ptr() as *const __m128i
        ));
        let ps1 = _mm256_cvtepi16_epi32(_mm_loadu_si128(
            net.psqt.get_unchecked(sub1_idx).as_ptr() as *const __m128i
        ));
        let ps2 = _mm256_cvtepi16_epi32(_mm_loadu_si128(
            net.psqt.get_unchecked(sub2_idx).as_ptr() as *const __m128i
        ));
        p = _mm256_sub_epi32(_mm256_sub_epi32(_mm256_add_epi32(p, pa), ps1), ps2);
        _mm256_storeu_si256(dst_psqt.as_mut_ptr() as *mut __m256i, p);
    }

    #[target_feature(enable = "avx2")]
    pub unsafe fn ft_copy_delta(
        src_acc: &[i16; HL_SIZE],
        dst_acc: &mut [i16; HL_SIZE],
        src_psqt: &[i32; OUT_BUCKETS],
        dst_psqt: &mut [i32; OUT_BUCKETS],
        adds: &[usize],
        subs: &[usize],
        net: &NetworkData,
    ) {
        let src = src_acc.as_ptr();
        let dst = dst_acc.as_mut_ptr();

        let mut i = 0usize;
        while i < HL_SIZE {
            let mut r0 = _mm256_load_si256(src.add(i) as *const __m256i);
            let mut r1 = _mm256_load_si256(src.add(i + 16) as *const __m256i);
            let mut r2 = _mm256_load_si256(src.add(i + 32) as *const __m256i);
            let mut r3 = _mm256_load_si256(src.add(i + 48) as *const __m256i);
            let mut r4 = _mm256_load_si256(src.add(i + 64) as *const __m256i);
            let mut r5 = _mm256_load_si256(src.add(i + 80) as *const __m256i);
            let mut r6 = _mm256_load_si256(src.add(i + 96) as *const __m256i);
            let mut r7 = _mm256_load_si256(src.add(i + 112) as *const __m256i);

            for &idx in adds {
                let w = net.l0w.get_unchecked(idx).as_ptr();
                r0 = _mm256_add_epi16(r0, _mm256_load_si256(w.add(i) as *const __m256i));
                r1 = _mm256_add_epi16(r1, _mm256_load_si256(w.add(i + 16) as *const __m256i));
                r2 = _mm256_add_epi16(r2, _mm256_load_si256(w.add(i + 32) as *const __m256i));
                r3 = _mm256_add_epi16(r3, _mm256_load_si256(w.add(i + 48) as *const __m256i));
                r4 = _mm256_add_epi16(r4, _mm256_load_si256(w.add(i + 64) as *const __m256i));
                r5 = _mm256_add_epi16(r5, _mm256_load_si256(w.add(i + 80) as *const __m256i));
                r6 = _mm256_add_epi16(r6, _mm256_load_si256(w.add(i + 96) as *const __m256i));
                r7 = _mm256_add_epi16(r7, _mm256_load_si256(w.add(i + 112) as *const __m256i));
            }
            for &idx in subs {
                let w = net.l0w.get_unchecked(idx).as_ptr();
                r0 = _mm256_sub_epi16(r0, _mm256_load_si256(w.add(i) as *const __m256i));
                r1 = _mm256_sub_epi16(r1, _mm256_load_si256(w.add(i + 16) as *const __m256i));
                r2 = _mm256_sub_epi16(r2, _mm256_load_si256(w.add(i + 32) as *const __m256i));
                r3 = _mm256_sub_epi16(r3, _mm256_load_si256(w.add(i + 48) as *const __m256i));
                r4 = _mm256_sub_epi16(r4, _mm256_load_si256(w.add(i + 64) as *const __m256i));
                r5 = _mm256_sub_epi16(r5, _mm256_load_si256(w.add(i + 80) as *const __m256i));
                r6 = _mm256_sub_epi16(r6, _mm256_load_si256(w.add(i + 96) as *const __m256i));
                r7 = _mm256_sub_epi16(r7, _mm256_load_si256(w.add(i + 112) as *const __m256i));
            }

            _mm256_store_si256(dst.add(i) as *mut __m256i, r0);
            _mm256_store_si256(dst.add(i + 16) as *mut __m256i, r1);
            _mm256_store_si256(dst.add(i + 32) as *mut __m256i, r2);
            _mm256_store_si256(dst.add(i + 48) as *mut __m256i, r3);
            _mm256_store_si256(dst.add(i + 64) as *mut __m256i, r4);
            _mm256_store_si256(dst.add(i + 80) as *mut __m256i, r5);
            _mm256_store_si256(dst.add(i + 96) as *mut __m256i, r6);
            _mm256_store_si256(dst.add(i + 112) as *mut __m256i, r7);
            i += 128;
        }

        let mut p = _mm256_loadu_si256(src_psqt.as_ptr() as *const __m256i);
        for &idx in adds {
            let pa = _mm256_cvtepi16_epi32(_mm_loadu_si128(
                net.psqt.get_unchecked(idx).as_ptr() as *const __m128i
            ));
            p = _mm256_add_epi32(p, pa);
        }
        for &idx in subs {
            let ps = _mm256_cvtepi16_epi32(_mm_loadu_si128(
                net.psqt.get_unchecked(idx).as_ptr() as *const __m128i
            ));
            p = _mm256_sub_epi32(p, ps);
        }
        _mm256_storeu_si256(dst_psqt.as_mut_ptr() as *mut __m256i, p);
    }

    #[target_feature(enable = "avx2")]
    pub unsafe fn ft_update_finny_and_copy(
        finny_acc: &mut [i16; HL_SIZE],
        dst_acc: &mut [i16; HL_SIZE],
        finny_psqt: &mut [i32; OUT_BUCKETS],
        dst_psqt: &mut [i32; OUT_BUCKETS],
        adds: &[usize],
        subs: &[usize],
        net: &NetworkData,
    ) {
        let fin = finny_acc.as_mut_ptr();
        let dst = dst_acc.as_mut_ptr();

        let mut i = 0usize;
        while i < HL_SIZE {
            let mut r0 = _mm256_load_si256(fin.add(i) as *const __m256i);
            let mut r1 = _mm256_load_si256(fin.add(i + 16) as *const __m256i);
            let mut r2 = _mm256_load_si256(fin.add(i + 32) as *const __m256i);
            let mut r3 = _mm256_load_si256(fin.add(i + 48) as *const __m256i);
            let mut r4 = _mm256_load_si256(fin.add(i + 64) as *const __m256i);
            let mut r5 = _mm256_load_si256(fin.add(i + 80) as *const __m256i);
            let mut r6 = _mm256_load_si256(fin.add(i + 96) as *const __m256i);
            let mut r7 = _mm256_load_si256(fin.add(i + 112) as *const __m256i);

            for &idx in adds {
                let w = net.l0w.get_unchecked(idx).as_ptr();
                r0 = _mm256_add_epi16(r0, _mm256_load_si256(w.add(i) as *const __m256i));
                r1 = _mm256_add_epi16(r1, _mm256_load_si256(w.add(i + 16) as *const __m256i));
                r2 = _mm256_add_epi16(r2, _mm256_load_si256(w.add(i + 32) as *const __m256i));
                r3 = _mm256_add_epi16(r3, _mm256_load_si256(w.add(i + 48) as *const __m256i));
                r4 = _mm256_add_epi16(r4, _mm256_load_si256(w.add(i + 64) as *const __m256i));
                r5 = _mm256_add_epi16(r5, _mm256_load_si256(w.add(i + 80) as *const __m256i));
                r6 = _mm256_add_epi16(r6, _mm256_load_si256(w.add(i + 96) as *const __m256i));
                r7 = _mm256_add_epi16(r7, _mm256_load_si256(w.add(i + 112) as *const __m256i));
            }
            for &idx in subs {
                let w = net.l0w.get_unchecked(idx).as_ptr();
                r0 = _mm256_sub_epi16(r0, _mm256_load_si256(w.add(i) as *const __m256i));
                r1 = _mm256_sub_epi16(r1, _mm256_load_si256(w.add(i + 16) as *const __m256i));
                r2 = _mm256_sub_epi16(r2, _mm256_load_si256(w.add(i + 32) as *const __m256i));
                r3 = _mm256_sub_epi16(r3, _mm256_load_si256(w.add(i + 48) as *const __m256i));
                r4 = _mm256_sub_epi16(r4, _mm256_load_si256(w.add(i + 64) as *const __m256i));
                r5 = _mm256_sub_epi16(r5, _mm256_load_si256(w.add(i + 80) as *const __m256i));
                r6 = _mm256_sub_epi16(r6, _mm256_load_si256(w.add(i + 96) as *const __m256i));
                r7 = _mm256_sub_epi16(r7, _mm256_load_si256(w.add(i + 112) as *const __m256i));
            }

            _mm256_store_si256(fin.add(i) as *mut __m256i, r0);
            _mm256_store_si256(fin.add(i + 16) as *mut __m256i, r1);
            _mm256_store_si256(fin.add(i + 32) as *mut __m256i, r2);
            _mm256_store_si256(fin.add(i + 48) as *mut __m256i, r3);
            _mm256_store_si256(fin.add(i + 64) as *mut __m256i, r4);
            _mm256_store_si256(fin.add(i + 80) as *mut __m256i, r5);
            _mm256_store_si256(fin.add(i + 96) as *mut __m256i, r6);
            _mm256_store_si256(fin.add(i + 112) as *mut __m256i, r7);

            _mm256_store_si256(dst.add(i) as *mut __m256i, r0);
            _mm256_store_si256(dst.add(i + 16) as *mut __m256i, r1);
            _mm256_store_si256(dst.add(i + 32) as *mut __m256i, r2);
            _mm256_store_si256(dst.add(i + 48) as *mut __m256i, r3);
            _mm256_store_si256(dst.add(i + 64) as *mut __m256i, r4);
            _mm256_store_si256(dst.add(i + 80) as *mut __m256i, r5);
            _mm256_store_si256(dst.add(i + 96) as *mut __m256i, r6);
            _mm256_store_si256(dst.add(i + 112) as *mut __m256i, r7);
            i += 128;
        }

        let mut p = _mm256_loadu_si256(finny_psqt.as_ptr() as *const __m256i);
        for &idx in adds {
            let pa = _mm256_cvtepi16_epi32(_mm_loadu_si128(
                net.psqt.get_unchecked(idx).as_ptr() as *const __m128i
            ));
            p = _mm256_add_epi32(p, pa);
        }
        for &idx in subs {
            let ps = _mm256_cvtepi16_epi32(_mm_loadu_si128(
                net.psqt.get_unchecked(idx).as_ptr() as *const __m128i
            ));
            p = _mm256_sub_epi32(p, ps);
        }
        _mm256_storeu_si256(finny_psqt.as_mut_ptr() as *mut __m256i, p);
        _mm256_storeu_si256(dst_psqt.as_mut_ptr() as *mut __m256i, p);
    }

    #[target_feature(enable = "avx2")]
    pub unsafe fn forward_avx2(
        acc: &[[i16; HL_SIZE]; 2],
        psqt_acc: &[[i32; OUT_BUCKETS]; 2],
        stm: usize,
        out_bucket: usize,
        net: &NetworkData,
    ) -> i32 {
        let nstm = stm ^ 1;
        let zero_i = _mm256_setzero_si256();
        let qa_vec = _mm256_set1_epi16(255);

        let mut ft_out = AlignedFtOut([0u8; L1_INPUTS]);
        let mut nnz = [0u16; L1_CHUNKS + 8];
        let mut nnz_count = 0usize;

        // Step 2: Bit-exact CReLU + PairwiseMul + Branchless NNZ Extraction
        let persps = [stm, nstm];
        for (slot, &p) in persps.iter().enumerate() {
            let acc_ptr = acc.get_unchecked(p).as_ptr();
            let out_base = slot * HALF_HL;
            let mut chunk_base = (slot * (HALF_HL / 4)) as i16;

            let mut i = 0usize;
            while i < HALF_HL {
                let lo0 = _mm256_min_epi16(
                    _mm256_max_epi16(_mm256_load_si256(acc_ptr.add(i) as *const __m256i), zero_i),
                    qa_vec,
                );
                let hi0 = _mm256_min_epi16(
                    _mm256_max_epi16(
                        _mm256_load_si256(acc_ptr.add(i + HALF_HL) as *const __m256i),
                        zero_i,
                    ),
                    qa_vec,
                );
                let prod0 = _mm256_mulhi_epu16(_mm256_slli_epi16(lo0, 7), hi0);

                let lo1 = _mm256_min_epi16(
                    _mm256_max_epi16(
                        _mm256_load_si256(acc_ptr.add(i + 16) as *const __m256i),
                        zero_i,
                    ),
                    qa_vec,
                );
                let hi1 = _mm256_min_epi16(
                    _mm256_max_epi16(
                        _mm256_load_si256(acc_ptr.add(i + HALF_HL + 16) as *const __m256i),
                        zero_i,
                    ),
                    qa_vec,
                );
                let prod1 = _mm256_mulhi_epu16(_mm256_slli_epi16(lo1, 7), hi1);

                let packed = _mm256_permute4x64_epi64(_mm256_packus_epi16(prod0, prod1), 0xD8);
                _mm256_store_si256(
                    ft_out.0.as_mut_ptr().add(out_base + i) as *mut __m256i,
                    packed,
                );

                let eq_zero = _mm256_cmpeq_epi32(packed, zero_i);
                let mask = (!(_mm256_movemask_ps(_mm256_castsi256_ps(eq_zero)) as u32)) & 0xFF;

                let lut_row = _mm_loadu_si128(
                    NNZ_LUT.0.get_unchecked(mask as usize).as_ptr() as *const __m128i
                );
                let indices = _mm_add_epi16(lut_row, _mm_set1_epi16(chunk_base));
                _mm_storeu_si128(nnz.as_mut_ptr().add(nnz_count) as *mut __m128i, indices);
                nnz_count += mask.count_ones() as usize;

                chunk_base += 8;
                i += 32;
            }
        }

        // Step 3: Sparse L1 (1536 -> 16, 4x unrolled dual-accumulator int8 dot product, inlined)
        let ft_u32 = ft_out.0.as_ptr() as *const i32;
        let l1w_b = net.l1w.get_unchecked(out_bucket);
        let ones16 = _mm256_set1_epi16(1);

        let mut acc0a = zero_i;
        let mut acc1a = zero_i;
        let mut acc0b = zero_i;
        let mut acc1b = zero_i;

        let mut idx = 0usize;
        while idx + 4 <= nnz_count {
            if idx + 8 < nnz_count {
                let pf = *nnz.get_unchecked(idx + 4) as usize;
                _mm_prefetch(l1w_b.get_unchecked(pf).as_ptr() as *const i8, _MM_HINT_T0);
            }

            let c0 = *nnz.get_unchecked(idx) as usize;
            let c1 = *nnz.get_unchecked(idx + 1) as usize;
            let c2 = *nnz.get_unchecked(idx + 2) as usize;
            let c3 = *nnz.get_unchecked(idx + 3) as usize;

            let in0 = _mm256_set1_epi32(*ft_u32.add(c0));
            let w0_ptr = l1w_b.get_unchecked(c0).as_ptr() as *const __m256i;
            acc0a = _mm256_add_epi32(
                acc0a,
                _mm256_madd_epi16(_mm256_maddubs_epi16(in0, _mm256_load_si256(w0_ptr)), ones16),
            );
            acc1a = _mm256_add_epi32(
                acc1a,
                _mm256_madd_epi16(
                    _mm256_maddubs_epi16(in0, _mm256_load_si256(w0_ptr.add(1))),
                    ones16,
                ),
            );

            let in1 = _mm256_set1_epi32(*ft_u32.add(c1));
            let w1_ptr = l1w_b.get_unchecked(c1).as_ptr() as *const __m256i;
            acc0b = _mm256_add_epi32(
                acc0b,
                _mm256_madd_epi16(_mm256_maddubs_epi16(in1, _mm256_load_si256(w1_ptr)), ones16),
            );
            acc1b = _mm256_add_epi32(
                acc1b,
                _mm256_madd_epi16(
                    _mm256_maddubs_epi16(in1, _mm256_load_si256(w1_ptr.add(1))),
                    ones16,
                ),
            );

            let in2 = _mm256_set1_epi32(*ft_u32.add(c2));
            let w2_ptr = l1w_b.get_unchecked(c2).as_ptr() as *const __m256i;
            acc0a = _mm256_add_epi32(
                acc0a,
                _mm256_madd_epi16(_mm256_maddubs_epi16(in2, _mm256_load_si256(w2_ptr)), ones16),
            );
            acc1a = _mm256_add_epi32(
                acc1a,
                _mm256_madd_epi16(
                    _mm256_maddubs_epi16(in2, _mm256_load_si256(w2_ptr.add(1))),
                    ones16,
                ),
            );

            let in3 = _mm256_set1_epi32(*ft_u32.add(c3));
            let w3_ptr = l1w_b.get_unchecked(c3).as_ptr() as *const __m256i;
            acc0b = _mm256_add_epi32(
                acc0b,
                _mm256_madd_epi16(_mm256_maddubs_epi16(in3, _mm256_load_si256(w3_ptr)), ones16),
            );
            acc1b = _mm256_add_epi32(
                acc1b,
                _mm256_madd_epi16(
                    _mm256_maddubs_epi16(in3, _mm256_load_si256(w3_ptr.add(1))),
                    ones16,
                ),
            );

            idx += 4;
        }

        let mut acc0 = _mm256_add_epi32(acc0a, acc0b);
        let mut acc1 = _mm256_add_epi32(acc1a, acc1b);

        while idx < nnz_count {
            let c = *nnz.get_unchecked(idx) as usize;
            let inp = _mm256_set1_epi32(*ft_u32.add(c));
            let w_ptr = l1w_b.get_unchecked(c).as_ptr() as *const __m256i;
            acc0 = _mm256_add_epi32(
                acc0,
                _mm256_madd_epi16(_mm256_maddubs_epi16(inp, _mm256_load_si256(w_ptr)), ones16),
            );
            acc1 = _mm256_add_epi32(
                acc1,
                _mm256_madd_epi16(
                    _mm256_maddubs_epi16(inp, _mm256_load_si256(w_ptr.add(1))),
                    ones16,
                ),
            );
            idx += 1;
        }

        // Dequantize L1 + bias + residual skip
        let v_dequant = _mm256_set1_ps(L1_DEQUANT);
        let l1b_ptr = net.l1b.get_unchecked(out_bucket).as_ptr();
        let f0 = _mm256_add_ps(
            _mm256_mul_ps(_mm256_cvtepi32_ps(acc0), v_dequant),
            _mm256_load_ps(l1b_ptr),
        );
        let f1 = _mm256_add_ps(
            _mm256_mul_ps(_mm256_cvtepi32_ps(acc1), v_dequant),
            _mm256_load_ps(l1b_ptr.add(8)),
        );
        let skip_val = _mm256_cvtss_f32(f0);

        // Step 4: Dual Activation (CReLU || SCReLU) + 16-bit non-zero mask
        let zero_f = _mm256_setzero_ps();
        let one_f = _mm256_set1_ps(1.0);
        let c0 = _mm256_min_ps(_mm256_max_ps(f0, zero_f), one_f);
        let c1 = _mm256_min_ps(_mm256_max_ps(f1, zero_f), one_f);
        let s0 = _mm256_mul_ps(c0, c0);
        let s1 = _mm256_mul_ps(c1, c1);

        let mut hl2 = AlignedHl2([0.0f32; L2_DUAL_SIZE]);
        _mm256_store_ps(hl2.0.as_mut_ptr(), c0);
        _mm256_store_ps(hl2.0.as_mut_ptr().add(8), c1);
        _mm256_store_ps(hl2.0.as_mut_ptr().add(16), s0);
        _mm256_store_ps(hl2.0.as_mut_ptr().add(24), s1);

        let m0 = _mm256_movemask_ps(_mm256_cmp_ps(c0, zero_f, _CMP_GT_OQ)) as u32;
        let m1 = _mm256_movemask_ps(_mm256_cmp_ps(c1, zero_f, _CMP_GT_OQ)) as u32;
        let nz_mask = m0 | (m1 << 8);

        // Step 5: Sparse L2 (32 -> 32 float32), exact ascending `i` order for IEEE bit-exact parity
        let l2b_ptr = net.l2b.get_unchecked(out_bucket).as_ptr();
        let mut o0 = _mm256_load_ps(l2b_ptr);
        let mut o1 = _mm256_load_ps(l2b_ptr.add(8));
        let mut o2 = _mm256_load_ps(l2b_ptr.add(16));
        let mut o3 = _mm256_load_ps(l2b_ptr.add(24));

        let l2w_b = net.l2w.get_unchecked(out_bucket);

        let mut m = nz_mask;
        while m != 0 {
            let i = m.trailing_zeros() as usize;
            m &= m - 1;
            let v = _mm256_set1_ps(*hl2.0.get_unchecked(i));
            let row = l2w_b.get_unchecked(i).as_ptr();
            o0 = _mm256_add_ps(o0, _mm256_mul_ps(v, _mm256_load_ps(row)));
            o1 = _mm256_add_ps(o1, _mm256_mul_ps(v, _mm256_load_ps(row.add(8))));
            o2 = _mm256_add_ps(o2, _mm256_mul_ps(v, _mm256_load_ps(row.add(16))));
            o3 = _mm256_add_ps(o3, _mm256_mul_ps(v, _mm256_load_ps(row.add(24))));
        }

        let mut m = nz_mask;
        while m != 0 {
            let i = (m.trailing_zeros() as usize) + L2_SIZE;
            m &= m - 1;
            let v = _mm256_set1_ps(*hl2.0.get_unchecked(i));
            let row = l2w_b.get_unchecked(i).as_ptr();
            o0 = _mm256_add_ps(o0, _mm256_mul_ps(v, _mm256_load_ps(row)));
            o1 = _mm256_add_ps(o1, _mm256_mul_ps(v, _mm256_load_ps(row.add(8))));
            o2 = _mm256_add_ps(o2, _mm256_mul_ps(v, _mm256_load_ps(row.add(16))));
            o3 = _mm256_add_ps(o3, _mm256_mul_ps(v, _mm256_load_ps(row.add(24))));
        }

        // Step 6: L3 (32 -> 1 float32) + SCReLU + Skip + PSQT
        let l3w_ptr = net.l3w.get_unchecked(out_bucket).as_ptr();
        let cl0 = _mm256_min_ps(_mm256_max_ps(o0, zero_f), one_f);
        let cl1 = _mm256_min_ps(_mm256_max_ps(o1, zero_f), one_f);
        let cl2 = _mm256_min_ps(_mm256_max_ps(o2, zero_f), one_f);
        let cl3 = _mm256_min_ps(_mm256_max_ps(o3, zero_f), one_f);

        let mut prods = AlignedL3Prods([0.0f32; L3_SIZE]);
        _mm256_store_ps(
            prods.0.as_mut_ptr(),
            _mm256_mul_ps(_mm256_mul_ps(cl0, cl0), _mm256_load_ps(l3w_ptr)),
        );
        _mm256_store_ps(
            prods.0.as_mut_ptr().add(8),
            _mm256_mul_ps(_mm256_mul_ps(cl1, cl1), _mm256_load_ps(l3w_ptr.add(8))),
        );
        _mm256_store_ps(
            prods.0.as_mut_ptr().add(16),
            _mm256_mul_ps(_mm256_mul_ps(cl2, cl2), _mm256_load_ps(l3w_ptr.add(16))),
        );
        _mm256_store_ps(
            prods.0.as_mut_ptr().add(24),
            _mm256_mul_ps(_mm256_mul_ps(cl3, cl3), _mm256_load_ps(l3w_ptr.add(24))),
        );

        let mut l3_out = *net.l3b.get_unchecked(out_bucket);
        for i in 0..L3_SIZE {
            l3_out += *prods.0.get_unchecked(i);
        }

        let psqt_val = ((*psqt_acc.get_unchecked(stm).get_unchecked(out_bucket)
            - *psqt_acc.get_unchecked(nstm).get_unchecked(out_bucket))
            as f32)
            * PSQT_DEQUANT;
        ((l3_out + skip_val + psqt_val) * (EVAL_SCALE as f32)).round() as i32
    }
}

#[cfg(all(
    target_arch = "x86_64",
    target_feature = "avx512f",
    target_feature = "avx512bw",
    target_feature = "avx512vl",
    target_feature = "avx512vnni"
))]
mod avx512 {
    use super::*;
    use std::arch::x86_64::*;

    #[repr(C, align(64))]
    struct AlignedFtOut([u8; L1_INPUTS]);

    #[repr(C, align(64))]
    struct AlignedHl2([f32; L2_DUAL_SIZE]);

    #[repr(C, align(64))]
    struct AlignedL3Prods([f32; L3_SIZE]);

    #[target_feature(enable = "avx512f,avx512bw,avx512vl,avx512vnni")]
    pub unsafe fn ft_copy_add1_sub1(
        src_acc: &[i16; HL_SIZE],
        dst_acc: &mut [i16; HL_SIZE],
        src_psqt: &[i32; OUT_BUCKETS],
        dst_psqt: &mut [i32; OUT_BUCKETS],
        add_idx: usize,
        sub_idx: usize,
        net: &NetworkData,
    ) {
        let src = src_acc.as_ptr();
        let dst = dst_acc.as_mut_ptr();
        let aw = net.l0w.get_unchecked(add_idx).as_ptr();
        let sw = net.l0w.get_unchecked(sub_idx).as_ptr();

        let mut i = 0usize;
        while i < HL_SIZE {
            let mut r0 = _mm512_load_si512(src.add(i) as *const __m512i);
            let mut r1 = _mm512_load_si512(src.add(i + 32) as *const __m512i);
            let mut r2 = _mm512_load_si512(src.add(i + 64) as *const __m512i);
            let mut r3 = _mm512_load_si512(src.add(i + 96) as *const __m512i);

            r0 = _mm512_add_epi16(r0, _mm512_load_si512(aw.add(i) as *const __m512i));
            r1 = _mm512_add_epi16(r1, _mm512_load_si512(aw.add(i + 32) as *const __m512i));
            r2 = _mm512_add_epi16(r2, _mm512_load_si512(aw.add(i + 64) as *const __m512i));
            r3 = _mm512_add_epi16(r3, _mm512_load_si512(aw.add(i + 96) as *const __m512i));

            r0 = _mm512_sub_epi16(r0, _mm512_load_si512(sw.add(i) as *const __m512i));
            r1 = _mm512_sub_epi16(r1, _mm512_load_si512(sw.add(i + 32) as *const __m512i));
            r2 = _mm512_sub_epi16(r2, _mm512_load_si512(sw.add(i + 64) as *const __m512i));
            r3 = _mm512_sub_epi16(r3, _mm512_load_si512(sw.add(i + 96) as *const __m512i));

            _mm512_store_si512(dst.add(i) as *mut __m512i, r0);
            _mm512_store_si512(dst.add(i + 32) as *mut __m512i, r1);
            _mm512_store_si512(dst.add(i + 64) as *mut __m512i, r2);
            _mm512_store_si512(dst.add(i + 96) as *mut __m512i, r3);
            i += 128;
        }

        let mut p = _mm256_loadu_si256(src_psqt.as_ptr() as *const __m256i);
        let pa = _mm256_cvtepi16_epi32(_mm_loadu_si128(
            net.psqt.get_unchecked(add_idx).as_ptr() as *const __m128i
        ));
        let ps = _mm256_cvtepi16_epi32(_mm_loadu_si128(
            net.psqt.get_unchecked(sub_idx).as_ptr() as *const __m128i
        ));
        p = _mm256_sub_epi32(_mm256_add_epi32(p, pa), ps);
        _mm256_storeu_si256(dst_psqt.as_mut_ptr() as *mut __m256i, p);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512vl,avx512vnni")]
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn ft_copy_add1_sub2(
        src_acc: &[i16; HL_SIZE],
        dst_acc: &mut [i16; HL_SIZE],
        src_psqt: &[i32; OUT_BUCKETS],
        dst_psqt: &mut [i32; OUT_BUCKETS],
        add_idx: usize,
        sub1_idx: usize,
        sub2_idx: usize,
        net: &NetworkData,
    ) {
        let src = src_acc.as_ptr();
        let dst = dst_acc.as_mut_ptr();
        let aw = net.l0w.get_unchecked(add_idx).as_ptr();
        let s1 = net.l0w.get_unchecked(sub1_idx).as_ptr();
        let s2 = net.l0w.get_unchecked(sub2_idx).as_ptr();

        let mut i = 0usize;
        while i < HL_SIZE {
            let mut r0 = _mm512_load_si512(src.add(i) as *const __m512i);
            let mut r1 = _mm512_load_si512(src.add(i + 32) as *const __m512i);
            let mut r2 = _mm512_load_si512(src.add(i + 64) as *const __m512i);
            let mut r3 = _mm512_load_si512(src.add(i + 96) as *const __m512i);

            r0 = _mm512_add_epi16(r0, _mm512_load_si512(aw.add(i) as *const __m512i));
            r1 = _mm512_add_epi16(r1, _mm512_load_si512(aw.add(i + 32) as *const __m512i));
            r2 = _mm512_add_epi16(r2, _mm512_load_si512(aw.add(i + 64) as *const __m512i));
            r3 = _mm512_add_epi16(r3, _mm512_load_si512(aw.add(i + 96) as *const __m512i));

            r0 = _mm512_sub_epi16(r0, _mm512_load_si512(s1.add(i) as *const __m512i));
            r1 = _mm512_sub_epi16(r1, _mm512_load_si512(s1.add(i + 32) as *const __m512i));
            r2 = _mm512_sub_epi16(r2, _mm512_load_si512(s1.add(i + 64) as *const __m512i));
            r3 = _mm512_sub_epi16(r3, _mm512_load_si512(s1.add(i + 96) as *const __m512i));

            r0 = _mm512_sub_epi16(r0, _mm512_load_si512(s2.add(i) as *const __m512i));
            r1 = _mm512_sub_epi16(r1, _mm512_load_si512(s2.add(i + 32) as *const __m512i));
            r2 = _mm512_sub_epi16(r2, _mm512_load_si512(s2.add(i + 64) as *const __m512i));
            r3 = _mm512_sub_epi16(r3, _mm512_load_si512(s2.add(i + 96) as *const __m512i));

            _mm512_store_si512(dst.add(i) as *mut __m512i, r0);
            _mm512_store_si512(dst.add(i + 32) as *mut __m512i, r1);
            _mm512_store_si512(dst.add(i + 64) as *mut __m512i, r2);
            _mm512_store_si512(dst.add(i + 96) as *mut __m512i, r3);
            i += 128;
        }

        let mut p = _mm256_loadu_si256(src_psqt.as_ptr() as *const __m256i);
        let pa = _mm256_cvtepi16_epi32(_mm_loadu_si128(
            net.psqt.get_unchecked(add_idx).as_ptr() as *const __m128i
        ));
        let ps1 = _mm256_cvtepi16_epi32(_mm_loadu_si128(
            net.psqt.get_unchecked(sub1_idx).as_ptr() as *const __m128i
        ));
        let ps2 = _mm256_cvtepi16_epi32(_mm_loadu_si128(
            net.psqt.get_unchecked(sub2_idx).as_ptr() as *const __m128i
        ));
        p = _mm256_sub_epi32(_mm256_sub_epi32(_mm256_add_epi32(p, pa), ps1), ps2);
        _mm256_storeu_si256(dst_psqt.as_mut_ptr() as *mut __m256i, p);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512vl,avx512vnni")]
    pub unsafe fn ft_copy_delta(
        src_acc: &[i16; HL_SIZE],
        dst_acc: &mut [i16; HL_SIZE],
        src_psqt: &[i32; OUT_BUCKETS],
        dst_psqt: &mut [i32; OUT_BUCKETS],
        adds: &[usize],
        subs: &[usize],
        net: &NetworkData,
    ) {
        let src = src_acc.as_ptr();
        let dst = dst_acc.as_mut_ptr();

        let mut i = 0usize;
        while i < HL_SIZE {
            let mut r0 = _mm512_load_si512(src.add(i) as *const __m512i);
            let mut r1 = _mm512_load_si512(src.add(i + 32) as *const __m512i);
            let mut r2 = _mm512_load_si512(src.add(i + 64) as *const __m512i);
            let mut r3 = _mm512_load_si512(src.add(i + 96) as *const __m512i);

            for &idx in adds {
                let w = net.l0w.get_unchecked(idx).as_ptr();
                r0 = _mm512_add_epi16(r0, _mm512_load_si512(w.add(i) as *const __m512i));
                r1 = _mm512_add_epi16(r1, _mm512_load_si512(w.add(i + 32) as *const __m512i));
                r2 = _mm512_add_epi16(r2, _mm512_load_si512(w.add(i + 64) as *const __m512i));
                r3 = _mm512_add_epi16(r3, _mm512_load_si512(w.add(i + 96) as *const __m512i));
            }
            for &idx in subs {
                let w = net.l0w.get_unchecked(idx).as_ptr();
                r0 = _mm512_sub_epi16(r0, _mm512_load_si512(w.add(i) as *const __m512i));
                r1 = _mm512_sub_epi16(r1, _mm512_load_si512(w.add(i + 32) as *const __m512i));
                r2 = _mm512_sub_epi16(r2, _mm512_load_si512(w.add(i + 64) as *const __m512i));
                r3 = _mm512_sub_epi16(r3, _mm512_load_si512(w.add(i + 96) as *const __m512i));
            }

            _mm512_store_si512(dst.add(i) as *mut __m512i, r0);
            _mm512_store_si512(dst.add(i + 32) as *mut __m512i, r1);
            _mm512_store_si512(dst.add(i + 64) as *mut __m512i, r2);
            _mm512_store_si512(dst.add(i + 96) as *mut __m512i, r3);
            i += 128;
        }

        let mut p = _mm256_loadu_si256(src_psqt.as_ptr() as *const __m256i);
        for &idx in adds {
            let pa = _mm256_cvtepi16_epi32(_mm_loadu_si128(
                net.psqt.get_unchecked(idx).as_ptr() as *const __m128i
            ));
            p = _mm256_add_epi32(p, pa);
        }
        for &idx in subs {
            let ps = _mm256_cvtepi16_epi32(_mm_loadu_si128(
                net.psqt.get_unchecked(idx).as_ptr() as *const __m128i
            ));
            p = _mm256_sub_epi32(p, ps);
        }
        _mm256_storeu_si256(dst_psqt.as_mut_ptr() as *mut __m256i, p);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512vl,avx512vnni")]
    pub unsafe fn ft_update_finny_and_copy(
        finny_acc: &mut [i16; HL_SIZE],
        dst_acc: &mut [i16; HL_SIZE],
        finny_psqt: &mut [i32; OUT_BUCKETS],
        dst_psqt: &mut [i32; OUT_BUCKETS],
        adds: &[usize],
        subs: &[usize],
        net: &NetworkData,
    ) {
        let fin = finny_acc.as_mut_ptr();
        let dst = dst_acc.as_mut_ptr();

        let mut i = 0usize;
        while i < HL_SIZE {
            let mut r0 = _mm512_load_si512(fin.add(i) as *const __m512i);
            let mut r1 = _mm512_load_si512(fin.add(i + 32) as *const __m512i);
            let mut r2 = _mm512_load_si512(fin.add(i + 64) as *const __m512i);
            let mut r3 = _mm512_load_si512(fin.add(i + 96) as *const __m512i);

            for &idx in adds {
                let w = net.l0w.get_unchecked(idx).as_ptr();
                r0 = _mm512_add_epi16(r0, _mm512_load_si512(w.add(i) as *const __m512i));
                r1 = _mm512_add_epi16(r1, _mm512_load_si512(w.add(i + 32) as *const __m512i));
                r2 = _mm512_add_epi16(r2, _mm512_load_si512(w.add(i + 64) as *const __m512i));
                r3 = _mm512_add_epi16(r3, _mm512_load_si512(w.add(i + 96) as *const __m512i));
            }
            for &idx in subs {
                let w = net.l0w.get_unchecked(idx).as_ptr();
                r0 = _mm512_sub_epi16(r0, _mm512_load_si512(w.add(i) as *const __m512i));
                r1 = _mm512_sub_epi16(r1, _mm512_load_si512(w.add(i + 32) as *const __m512i));
                r2 = _mm512_sub_epi16(r2, _mm512_load_si512(w.add(i + 64) as *const __m512i));
                r3 = _mm512_sub_epi16(r3, _mm512_load_si512(w.add(i + 96) as *const __m512i));
            }

            _mm512_store_si512(fin.add(i) as *mut __m512i, r0);
            _mm512_store_si512(fin.add(i + 32) as *mut __m512i, r1);
            _mm512_store_si512(fin.add(i + 64) as *mut __m512i, r2);
            _mm512_store_si512(fin.add(i + 96) as *mut __m512i, r3);

            _mm512_store_si512(dst.add(i) as *mut __m512i, r0);
            _mm512_store_si512(dst.add(i + 32) as *mut __m512i, r1);
            _mm512_store_si512(dst.add(i + 64) as *mut __m512i, r2);
            _mm512_store_si512(dst.add(i + 96) as *mut __m512i, r3);
            i += 128;
        }

        let mut p = _mm256_loadu_si256(finny_psqt.as_ptr() as *const __m256i);
        for &idx in adds {
            let pa = _mm256_cvtepi16_epi32(_mm_loadu_si128(
                net.psqt.get_unchecked(idx).as_ptr() as *const __m128i
            ));
            p = _mm256_add_epi32(p, pa);
        }
        for &idx in subs {
            let ps = _mm256_cvtepi16_epi32(_mm_loadu_si128(
                net.psqt.get_unchecked(idx).as_ptr() as *const __m128i
            ));
            p = _mm256_sub_epi32(p, ps);
        }
        _mm256_storeu_si256(finny_psqt.as_mut_ptr() as *mut __m256i, p);
        _mm256_storeu_si256(dst_psqt.as_mut_ptr() as *mut __m256i, p);
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512vl,avx512vnni")]
    pub unsafe fn forward_avx512(
        acc: &[[i16; HL_SIZE]; 2],
        psqt_acc: &[[i32; OUT_BUCKETS]; 2],
        stm: usize,
        out_bucket: usize,
        net: &NetworkData,
    ) -> i32 {
        let nstm = stm ^ 1;
        let zero_i = _mm256_setzero_si256();
        let qa_vec = _mm256_set1_epi16(255);

        let mut ft_out = AlignedFtOut([0u8; L1_INPUTS]);
        let mut nnz = [0u16; L1_CHUNKS + 8];
        let mut nnz_count = 0usize;

        let persps = [stm, nstm];
        for (slot, &p) in persps.iter().enumerate() {
            let acc_ptr = acc.get_unchecked(p).as_ptr();
            let out_base = slot * HALF_HL;
            let mut chunk_base = (slot * (HALF_HL / 4)) as i16;

            let mut i = 0usize;
            while i < HALF_HL {
                let lo0 = _mm256_min_epi16(
                    _mm256_max_epi16(_mm256_load_si256(acc_ptr.add(i) as *const __m256i), zero_i),
                    qa_vec,
                );
                let hi0 = _mm256_min_epi16(
                    _mm256_max_epi16(
                        _mm256_load_si256(acc_ptr.add(i + HALF_HL) as *const __m256i),
                        zero_i,
                    ),
                    qa_vec,
                );
                let prod0 = _mm256_mulhi_epu16(_mm256_slli_epi16(lo0, 7), hi0);

                let lo1 = _mm256_min_epi16(
                    _mm256_max_epi16(
                        _mm256_load_si256(acc_ptr.add(i + 16) as *const __m256i),
                        zero_i,
                    ),
                    qa_vec,
                );
                let hi1 = _mm256_min_epi16(
                    _mm256_max_epi16(
                        _mm256_load_si256(acc_ptr.add(i + HALF_HL + 16) as *const __m256i),
                        zero_i,
                    ),
                    qa_vec,
                );
                let prod1 = _mm256_mulhi_epu16(_mm256_slli_epi16(lo1, 7), hi1);

                let packed = _mm256_permute4x64_epi64(_mm256_packus_epi16(prod0, prod1), 0xD8);
                _mm256_store_si256(
                    ft_out.0.as_mut_ptr().add(out_base + i) as *mut __m256i,
                    packed,
                );

                let eq_zero = _mm256_cmpeq_epi32(packed, zero_i);
                let mask = (!(_mm256_movemask_ps(_mm256_castsi256_ps(eq_zero)) as u32)) & 0xFF;

                let lut_row = _mm_loadu_si128(
                    NNZ_LUT.0.get_unchecked(mask as usize).as_ptr() as *const __m128i
                );
                let indices = _mm_add_epi16(lut_row, _mm_set1_epi16(chunk_base));
                _mm_storeu_si128(nnz.as_mut_ptr().add(nnz_count) as *mut __m128i, indices);
                nnz_count += mask.count_ones() as usize;

                chunk_base += 8;
                i += 32;
            }
        }

        // Step 3: 512-bit VNNI sparse L1 (all 16 outputs in ONE ZMM register per chunk!)
        let ft_u32 = ft_out.0.as_ptr() as *const i32;
        let l1w_b = net.l1w.get_unchecked(out_bucket);
        let mut acc_a = _mm512_setzero_si512();
        let mut acc_b = _mm512_setzero_si512();

        let mut idx = 0usize;
        while idx + 4 <= nnz_count {
            if idx + 8 < nnz_count {
                let pf = *nnz.get_unchecked(idx + 4) as usize;
                _mm_prefetch(l1w_b.get_unchecked(pf).as_ptr() as *const i8, _MM_HINT_T0);
            }
            let c0 = *nnz.get_unchecked(idx) as usize;
            let c1 = *nnz.get_unchecked(idx + 1) as usize;
            let c2 = *nnz.get_unchecked(idx + 2) as usize;
            let c3 = *nnz.get_unchecked(idx + 3) as usize;

            acc_a = _mm512_dpbusd_epi32(
                acc_a,
                _mm512_set1_epi32(*ft_u32.add(c0)),
                _mm512_load_si512(l1w_b.get_unchecked(c0).as_ptr() as *const __m512i),
            );
            acc_b = _mm512_dpbusd_epi32(
                acc_b,
                _mm512_set1_epi32(*ft_u32.add(c1)),
                _mm512_load_si512(l1w_b.get_unchecked(c1).as_ptr() as *const __m512i),
            );
            acc_a = _mm512_dpbusd_epi32(
                acc_a,
                _mm512_set1_epi32(*ft_u32.add(c2)),
                _mm512_load_si512(l1w_b.get_unchecked(c2).as_ptr() as *const __m512i),
            );
            acc_b = _mm512_dpbusd_epi32(
                acc_b,
                _mm512_set1_epi32(*ft_u32.add(c3)),
                _mm512_load_si512(l1w_b.get_unchecked(c3).as_ptr() as *const __m512i),
            );
            idx += 4;
        }
        let mut acc_all = _mm512_add_epi32(acc_a, acc_b);
        while idx < nnz_count {
            let c = *nnz.get_unchecked(idx) as usize;
            acc_all = _mm512_dpbusd_epi32(
                acc_all,
                _mm512_set1_epi32(*ft_u32.add(c)),
                _mm512_load_si512(l1w_b.get_unchecked(c).as_ptr() as *const __m512i),
            );
            idx += 1;
        }

        // Dequantize L1 + bias + dual activation in 512-bit float
        let l1b_ptr = net.l1b.get_unchecked(out_bucket).as_ptr();
        let f_all = _mm512_add_ps(
            _mm512_mul_ps(_mm512_cvtepi32_ps(acc_all), _mm512_set1_ps(L1_DEQUANT)),
            _mm512_load_ps(l1b_ptr),
        );
        let f0 = _mm512_castps512_ps256(f_all);
        let skip_val = _mm256_cvtss_f32(f0);

        let zero_f = _mm512_setzero_ps();
        let one_f = _mm512_set1_ps(1.0);
        let c_all = _mm512_min_ps(_mm512_max_ps(f_all, zero_f), one_f);
        let s_all = _mm512_mul_ps(c_all, c_all);

        let mut hl2 = AlignedHl2([0.0f32; L2_DUAL_SIZE]);
        _mm512_store_ps(hl2.0.as_mut_ptr(), c_all);
        _mm512_store_ps(hl2.0.as_mut_ptr().add(16), s_all);

        let nz_mask = _mm512_cmp_ps_mask(c_all, zero_f, _CMP_GT_OQ) as u32;

        // Step 5: Sparse L2 (32 -> 32 float32) in two 512-bit ZMM registers
        let l2b_ptr = net.l2b.get_unchecked(out_bucket).as_ptr();
        let mut o0 = _mm512_load_ps(l2b_ptr);
        let mut o1 = _mm512_load_ps(l2b_ptr.add(16));
        let l2w_b = net.l2w.get_unchecked(out_bucket);

        let mut m = nz_mask;
        while m != 0 {
            let i = m.trailing_zeros() as usize;
            m &= m - 1;
            let v = _mm512_set1_ps(*hl2.0.get_unchecked(i));
            let row = l2w_b.get_unchecked(i).as_ptr();
            o0 = _mm512_add_ps(o0, _mm512_mul_ps(v, _mm512_load_ps(row)));
            o1 = _mm512_add_ps(o1, _mm512_mul_ps(v, _mm512_load_ps(row.add(16))));
        }

        let mut m = nz_mask;
        while m != 0 {
            let i = (m.trailing_zeros() as usize) + L2_SIZE;
            m &= m - 1;
            let v = _mm512_set1_ps(*hl2.0.get_unchecked(i));
            let row = l2w_b.get_unchecked(i).as_ptr();
            o0 = _mm512_add_ps(o0, _mm512_mul_ps(v, _mm512_load_ps(row)));
            o1 = _mm512_add_ps(o1, _mm512_mul_ps(v, _mm512_load_ps(row.add(16))));
        }

        // Step 6: L3 (32 -> 1 float32) + SCReLU + Skip + PSQT
        let l3w_ptr = net.l3w.get_unchecked(out_bucket).as_ptr();
        let cl0 = _mm512_min_ps(_mm512_max_ps(o0, zero_f), one_f);
        let cl1 = _mm512_min_ps(_mm512_max_ps(o1, zero_f), one_f);

        let mut prods = AlignedL3Prods([0.0f32; L3_SIZE]);
        _mm512_store_ps(
            prods.0.as_mut_ptr(),
            _mm512_mul_ps(_mm512_mul_ps(cl0, cl0), _mm512_load_ps(l3w_ptr)),
        );
        _mm512_store_ps(
            prods.0.as_mut_ptr().add(16),
            _mm512_mul_ps(_mm512_mul_ps(cl1, cl1), _mm512_load_ps(l3w_ptr.add(16))),
        );

        let mut l3_out = *net.l3b.get_unchecked(out_bucket);
        for i in 0..L3_SIZE {
            l3_out += *prods.0.get_unchecked(i);
        }

        let psqt_val = ((*psqt_acc.get_unchecked(stm).get_unchecked(out_bucket)
            - *psqt_acc.get_unchecked(nstm).get_unchecked(out_bucket))
            as f32)
            * PSQT_DEQUANT;
        ((l3_out + skip_val + psqt_val) * (EVAL_SCALE as f32)).round() as i32
    }
}

#[cfg(target_arch = "aarch64")]
mod neon {
    use super::*;
    use std::arch::aarch64::*;

    pub unsafe fn ft_copy_add1_sub1(
        src_acc: &[i16; HL_SIZE],
        dst_acc: &mut [i16; HL_SIZE],
        src_psqt: &[i32; OUT_BUCKETS],
        dst_psqt: &mut [i32; OUT_BUCKETS],
        add_idx: usize,
        sub_idx: usize,
        net: &NetworkData,
    ) {
        let src = src_acc.as_ptr();
        let dst = dst_acc.as_mut_ptr();
        let aw = net.l0w.get_unchecked(add_idx).as_ptr();
        let sw = net.l0w.get_unchecked(sub_idx).as_ptr();

        let mut i = 0usize;
        while i < HL_SIZE {
            let r0 = vsubq_s16(
                vaddq_s16(vld1q_s16(src.add(i)), vld1q_s16(aw.add(i))),
                vld1q_s16(sw.add(i)),
            );
            let r1 = vsubq_s16(
                vaddq_s16(vld1q_s16(src.add(i + 8)), vld1q_s16(aw.add(i + 8))),
                vld1q_s16(sw.add(i + 8)),
            );
            let r2 = vsubq_s16(
                vaddq_s16(vld1q_s16(src.add(i + 16)), vld1q_s16(aw.add(i + 16))),
                vld1q_s16(sw.add(i + 16)),
            );
            let r3 = vsubq_s16(
                vaddq_s16(vld1q_s16(src.add(i + 24)), vld1q_s16(aw.add(i + 24))),
                vld1q_s16(sw.add(i + 24)),
            );
            vst1q_s16(dst.add(i), r0);
            vst1q_s16(dst.add(i + 8), r1);
            vst1q_s16(dst.add(i + 16), r2);
            vst1q_s16(dst.add(i + 24), r3);
            i += 32;
        }

        let ap = net.psqt.get_unchecked(add_idx);
        let sp = net.psqt.get_unchecked(sub_idx);
        for b in 0..OUT_BUCKETS {
            dst_psqt[b] = src_psqt[b] + ap[b] as i32 - sp[b] as i32;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub unsafe fn ft_copy_add1_sub2(
        src_acc: &[i16; HL_SIZE],
        dst_acc: &mut [i16; HL_SIZE],
        src_psqt: &[i32; OUT_BUCKETS],
        dst_psqt: &mut [i32; OUT_BUCKETS],
        add_idx: usize,
        sub1_idx: usize,
        sub2_idx: usize,
        net: &NetworkData,
    ) {
        let src = src_acc.as_ptr();
        let dst = dst_acc.as_mut_ptr();
        let aw = net.l0w.get_unchecked(add_idx).as_ptr();
        let s1 = net.l0w.get_unchecked(sub1_idx).as_ptr();
        let s2 = net.l0w.get_unchecked(sub2_idx).as_ptr();

        let mut i = 0usize;
        while i < HL_SIZE {
            let r0 = vsubq_s16(
                vsubq_s16(
                    vaddq_s16(vld1q_s16(src.add(i)), vld1q_s16(aw.add(i))),
                    vld1q_s16(s1.add(i)),
                ),
                vld1q_s16(s2.add(i)),
            );
            let r1 = vsubq_s16(
                vsubq_s16(
                    vaddq_s16(vld1q_s16(src.add(i + 8)), vld1q_s16(aw.add(i + 8))),
                    vld1q_s16(s1.add(i + 8)),
                ),
                vld1q_s16(s2.add(i + 8)),
            );
            vst1q_s16(dst.add(i), r0);
            vst1q_s16(dst.add(i + 8), r1);
            i += 16;
        }

        let ap = net.psqt.get_unchecked(add_idx);
        let sp1 = net.psqt.get_unchecked(sub1_idx);
        let sp2 = net.psqt.get_unchecked(sub2_idx);
        for b in 0..OUT_BUCKETS {
            dst_psqt[b] = src_psqt[b] + ap[b] as i32 - sp1[b] as i32 - sp2[b] as i32;
        }
    }

    pub unsafe fn ft_copy_delta(
        src_acc: &[i16; HL_SIZE],
        dst_acc: &mut [i16; HL_SIZE],
        src_psqt: &[i32; OUT_BUCKETS],
        dst_psqt: &mut [i32; OUT_BUCKETS],
        adds: &[usize],
        subs: &[usize],
        net: &NetworkData,
    ) {
        let src = src_acc.as_ptr();
        let dst = dst_acc.as_mut_ptr();

        let mut i = 0usize;
        while i < HL_SIZE {
            let mut r0 = vld1q_s16(src.add(i));
            let mut r1 = vld1q_s16(src.add(i + 8));
            let mut r2 = vld1q_s16(src.add(i + 16));
            let mut r3 = vld1q_s16(src.add(i + 24));
            for &idx in adds {
                let w = net.l0w.get_unchecked(idx).as_ptr();
                r0 = vaddq_s16(r0, vld1q_s16(w.add(i)));
                r1 = vaddq_s16(r1, vld1q_s16(w.add(i + 8)));
                r2 = vaddq_s16(r2, vld1q_s16(w.add(i + 16)));
                r3 = vaddq_s16(r3, vld1q_s16(w.add(i + 24)));
            }
            for &idx in subs {
                let w = net.l0w.get_unchecked(idx).as_ptr();
                r0 = vsubq_s16(r0, vld1q_s16(w.add(i)));
                r1 = vsubq_s16(r1, vld1q_s16(w.add(i + 8)));
                r2 = vsubq_s16(r2, vld1q_s16(w.add(i + 16)));
                r3 = vsubq_s16(r3, vld1q_s16(w.add(i + 24)));
            }
            vst1q_s16(dst.add(i), r0);
            vst1q_s16(dst.add(i + 8), r1);
            vst1q_s16(dst.add(i + 16), r2);
            vst1q_s16(dst.add(i + 24), r3);
            i += 32;
        }

        *dst_psqt = *src_psqt;
        for &idx in adds {
            let p = net.psqt.get_unchecked(idx);
            for b in 0..OUT_BUCKETS {
                dst_psqt[b] += p[b] as i32;
            }
        }
        for &idx in subs {
            let p = net.psqt.get_unchecked(idx);
            for b in 0..OUT_BUCKETS {
                dst_psqt[b] -= p[b] as i32;
            }
        }
    }

    pub unsafe fn ft_update_finny_and_copy(
        finny_acc: &mut [i16; HL_SIZE],
        dst_acc: &mut [i16; HL_SIZE],
        finny_psqt: &mut [i32; OUT_BUCKETS],
        dst_psqt: &mut [i32; OUT_BUCKETS],
        adds: &[usize],
        subs: &[usize],
        net: &NetworkData,
    ) {
        let fin = finny_acc.as_mut_ptr();
        let dst = dst_acc.as_mut_ptr();

        let mut i = 0usize;
        while i < HL_SIZE {
            let mut r0 = vld1q_s16(fin.add(i));
            let mut r1 = vld1q_s16(fin.add(i + 8));
            let mut r2 = vld1q_s16(fin.add(i + 16));
            let mut r3 = vld1q_s16(fin.add(i + 24));
            for &idx in adds {
                let w = net.l0w.get_unchecked(idx).as_ptr();
                r0 = vaddq_s16(r0, vld1q_s16(w.add(i)));
                r1 = vaddq_s16(r1, vld1q_s16(w.add(i + 8)));
                r2 = vaddq_s16(r2, vld1q_s16(w.add(i + 16)));
                r3 = vaddq_s16(r3, vld1q_s16(w.add(i + 24)));
            }
            for &idx in subs {
                let w = net.l0w.get_unchecked(idx).as_ptr();
                r0 = vsubq_s16(r0, vld1q_s16(w.add(i)));
                r1 = vsubq_s16(r1, vld1q_s16(w.add(i + 8)));
                r2 = vsubq_s16(r2, vld1q_s16(w.add(i + 16)));
                r3 = vsubq_s16(r3, vld1q_s16(w.add(i + 24)));
            }
            vst1q_s16(fin.add(i), r0);
            vst1q_s16(fin.add(i + 8), r1);
            vst1q_s16(fin.add(i + 16), r2);
            vst1q_s16(fin.add(i + 24), r3);
            vst1q_s16(dst.add(i), r0);
            vst1q_s16(dst.add(i + 8), r1);
            vst1q_s16(dst.add(i + 16), r2);
            vst1q_s16(dst.add(i + 24), r3);
            i += 32;
        }

        for &idx in adds {
            let p = net.psqt.get_unchecked(idx);
            for b in 0..OUT_BUCKETS {
                finny_psqt[b] += p[b] as i32;
            }
        }
        for &idx in subs {
            let p = net.psqt.get_unchecked(idx);
            for b in 0..OUT_BUCKETS {
                finny_psqt[b] -= p[b] as i32;
            }
        }
        *dst_psqt = *finny_psqt;
    }

    pub unsafe fn forward_neon(
        acc: &[[i16; HL_SIZE]; 2],
        psqt_acc: &[[i32; OUT_BUCKETS]; 2],
        stm: usize,
        out_bucket: usize,
        net: &NetworkData,
    ) -> i32 {
        let nstm = stm ^ 1;
        let zero_s16 = vdupq_n_s16(0);
        let qa_s16 = vdupq_n_s16(255);

        let mut ft_out = [0u8; L1_INPUTS];
        let persps = [stm, nstm];
        for (slot, &p) in persps.iter().enumerate() {
            let acc_ptr = acc.get_unchecked(p).as_ptr();
            let out_ptr = ft_out.as_mut_ptr().add(slot * HALF_HL);
            let mut i = 0usize;
            while i < HALF_HL {
                let lo = vreinterpretq_u16_s16(vminq_s16(
                    vmaxq_s16(vld1q_s16(acc_ptr.add(i)), zero_s16),
                    qa_s16,
                ));
                let hi = vreinterpretq_u16_s16(vminq_s16(
                    vmaxq_s16(vld1q_s16(acc_ptr.add(i + HALF_HL)), zero_s16),
                    qa_s16,
                ));
                let prod_lo = vshrn_n_u32(vmull_u16(vget_low_u16(lo), vget_low_u16(hi)), 9);
                let prod_hi = vshrn_n_u32(vmull_u16(vget_high_u16(lo), vget_high_u16(hi)), 9);
                let packed = vmovn_u16(vcombine_u16(prod_lo, prod_hi));
                vst1_u8(out_ptr.add(i), packed);
                i += 8;
            }
        }

        // Sparse L1 (1536 -> 16)
        let mut acc1 = [0i32; L2_SIZE];
        let l1w_b = net.l1w.get_unchecked(out_bucket);
        for c in 0..L1_CHUNKS {
            let base = c * 4;
            let f0 = ft_out[base] as i32;
            let f1 = ft_out[base + 1] as i32;
            let f2 = ft_out[base + 2] as i32;
            let f3 = ft_out[base + 3] as i32;
            if (f0 | f1 | f2 | f3) == 0 {
                continue;
            }
            let w_chunk = l1w_b.get_unchecked(c);
            for j in 0..L2_SIZE {
                let w = w_chunk.get_unchecked(j);
                acc1[j] +=
                    f0 * w[0] as i32 + f1 * w[1] as i32 + f2 * w[2] as i32 + f3 * w[3] as i32;
            }
        }

        let mut hl2 = [0.0f32; L2_DUAL_SIZE];
        let mut skip_val = 0.0f32;
        for j in 0..L2_SIZE {
            let v = (acc1[j] as f32) * L1_DEQUANT + net.l1b[out_bucket][j];
            if j == 0 {
                skip_val = v;
            }
            let c = v.clamp(0.0, 1.0);
            hl2[j] = c;
            hl2[L2_SIZE + j] = c * c;
        }

        // Sparse L2 in 4 x float32x4_t NEON vectors
        let l2b_ptr = net.l2b.get_unchecked(out_bucket).as_ptr();
        let mut o = [
            vld1q_f32(l2b_ptr),
            vld1q_f32(l2b_ptr.add(4)),
            vld1q_f32(l2b_ptr.add(8)),
            vld1q_f32(l2b_ptr.add(12)),
            vld1q_f32(l2b_ptr.add(16)),
            vld1q_f32(l2b_ptr.add(20)),
            vld1q_f32(l2b_ptr.add(24)),
            vld1q_f32(l2b_ptr.add(28)),
        ];
        let l2w_b = net.l2w.get_unchecked(out_bucket);
        for (i, &val) in hl2.iter().enumerate() {
            if val == 0.0 {
                continue;
            }
            let v = vdupq_n_f32(val);
            let row = l2w_b.get_unchecked(i).as_ptr();
            for k in 0..8 {
                o[k] = vaddq_f32(o[k], vmulq_f32(v, vld1q_f32(row.add(k * 4))));
            }
        }

        let mut l2_out = [0.0f32; L3_SIZE];
        for k in 0..8 {
            vst1q_f32(l2_out.as_mut_ptr().add(k * 4), o[k]);
        }

        let mut l3_out = net.l3b[out_bucket];
        for i in 0..L3_SIZE {
            let c = l2_out[i].clamp(0.0, 1.0);
            l3_out += (c * c) * net.l3w[out_bucket][i];
        }

        let psqt_val =
            ((psqt_acc[stm][out_bucket] - psqt_acc[nstm][out_bucket]) as f32) * PSQT_DEQUANT;
        ((l3_out + skip_val + psqt_val) * (EVAL_SCALE as f32)).round() as i32
    }
}
