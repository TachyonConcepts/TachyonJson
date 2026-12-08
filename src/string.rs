// Strings. Almost all of them have nothing to escape, so the fast path
// copies them a block at a time and checks each block on the way, in the
// same pass. Only when something turns up does it leave for the slow path.
//
// Short strings (keys, names, "Hello, World!") stay inline with a few
// integer tricks. Long ones go to a separate loop with SIMD, so that the
// short ones do not pay for its registers in every function they end up in.

use crate::Sink;
use crate::raw::{copy_bytes, load_u32, load_u64, store_u16, store_u32, store_u64};

const ONES: u64 = 0x0101_0101_0101_0101;
const HIGHS: u64 = 0x8080_8080_8080_8080;

/// High bit set in the lowest byte of `x` (first in the string) that JSON
/// wants escaped: a control character, `"` or `\`.
///
/// Bits above the lowest one may be wrong, because borrows travel upwards.
/// Only the lowest one is ever used, and that one is exact.
#[inline(always)]
const fn specials(x: u64) -> u64 {
    let quote = x ^ (ONES * b'"' as u64);
    let backslash = x ^ (ONES * b'\\' as u64);
    ((x.wrapping_sub(ONES * 0x20) & !x)
        | (quote.wrapping_sub(ONES) & !quote)
        | (backslash.wrapping_sub(ONES) & !backslash))
        & HIGHS
}

/// The same for four bytes. The upper half is filled with spaces, which
/// need nothing.
#[inline(always)]
const fn specials4(x: u32) -> u64 {
    specials(x as u64 | 0x2020_2020 << 32)
}

#[inline(always)]
const fn is_special(c: u8) -> bool {
    c < 0x20 || c == b'"' || c == b'\\'
}

/// How each special byte is written out: the bytes, little-endian, with
/// the length in the top byte. 128 entries so that `& 127` replaces the
/// bounds check.
const ESCAPES: [u64; 128] = {
    const fn short(c: u8) -> u64 {
        u64::from_le_bytes([b'\\', c, 0, 0, 0, 0, 0, 2])
    }
    let hex = b"0123456789abcdef";
    let mut table = [0u64; 128];
    let mut c = 0;
    while c < 0x20 {
        table[c] = u64::from_le_bytes([b'\\', b'u', b'0', b'0', hex[c >> 4], hex[c & 15], 0, 6]);
        c += 1;
    }
    table[0x08] = short(b'b');
    table[0x09] = short(b't');
    table[0x0a] = short(b'n');
    table[0x0c] = short(b'f');
    table[0x0d] = short(b'r');
    table[b'"' as usize] = short(b'"');
    table[b'\\' as usize] = short(b'\\');
    table
};

/// Writes an entry of `ESCAPES`, `n` bytes long, at `dst`.
#[inline(always)]
unsafe fn write_escape(dst: *mut u8, escape: u64, n: usize) {
    // SAFETY: the caller has room for `n` bytes.
    unsafe {
        if n == 2 {
            store_u16(dst, escape as u16);
        } else {
            store_u32(dst, escape as u32);
            store_u16(dst.add(4), (escape >> 32) as u16);
        }
    }
}

// Sixteen bytes at a time where the CPU always has the instructions for it:
// SSE2 on x86_64, NEON on aarch64. No runtime detection, nothing to check.
#[cfg(target_arch = "x86_64")]
mod wide {
    use core::arch::x86_64::*;

    pub struct Block(__m128i);

    /// Bits per byte in what `bits` returns.
    pub const STRIDE: u32 = 1;

    #[inline(always)]
    pub unsafe fn load(p: *const u8) -> Block {
        Block(unsafe { _mm_loadu_si128(p.cast()) })
    }

    #[inline(always)]
    pub unsafe fn store(p: *mut u8, b: &Block) {
        unsafe { _mm_storeu_si128(p.cast(), b.0) }
    }

    #[inline(always)]
    fn mask(b: &Block) -> __m128i {
        // SAFETY: SSE2 is part of x86_64.
        unsafe {
            let v = b.0;
            // x ^ 2 keeps 0x00..=0x1f among themselves and turns '"' into
            // 0x20, so one unsigned x ^ 2 <= 0x20 finds both. SSE2 has no
            // unsigned compare, min(x, 0x20) == x is one.
            let x = _mm_xor_si128(v, _mm_set1_epi8(2));
            let control_or_quote = _mm_cmpeq_epi8(_mm_min_epu8(x, _mm_set1_epi8(0x20)), x);
            let backslash = _mm_cmpeq_epi8(v, _mm_set1_epi8(b'\\' as i8));
            _mm_or_si128(control_or_quote, backslash)
        }
    }

    /// One bit per byte that needs escaping, byte 0 lowest.
    #[inline(always)]
    pub fn bits(b: &Block) -> u64 {
        // SAFETY: SSE2 is part of x86_64.
        unsafe { _mm_movemask_epi8(mask(b)) as u32 as u64 }
    }

    /// Whether either block has anything to escape.
    #[inline(always)]
    pub fn any(a: &Block, b: &Block) -> bool {
        // SAFETY: SSE2 is part of x86_64.
        unsafe { _mm_movemask_epi8(_mm_or_si128(mask(a), mask(b))) != 0 }
    }
}

#[cfg(target_arch = "aarch64")]
mod wide {
    use core::arch::aarch64::*;

    pub struct Block(uint8x16_t);

    /// Bits per byte in what `bits` returns.
    pub const STRIDE: u32 = 4;

    #[inline(always)]
    pub unsafe fn load(p: *const u8) -> Block {
        Block(unsafe { vld1q_u8(p) })
    }

    #[inline(always)]
    pub unsafe fn store(p: *mut u8, b: &Block) {
        unsafe { vst1q_u8(p, b.0) }
    }

    #[inline(always)]
    fn mask(b: &Block) -> uint8x16_t {
        // SAFETY: NEON is part of aarch64.
        unsafe {
            let v = b.0;
            // Control characters and '"' in one compare, as on x86.
            vorrq_u8(
                vcleq_u8(veorq_u8(v, vdupq_n_u8(2)), vdupq_n_u8(0x20)),
                vceqq_u8(v, vdupq_n_u8(b'\\')),
            )
        }
    }

    /// One bit per byte that needs escaping, four bits apart, byte 0 lowest.
    #[inline(always)]
    pub fn bits(b: &Block) -> u64 {
        // NEON has no movemask. Narrowing every 16-bit lane by four bits
        // leaves a nibble per byte; keeping one bit of each is enough.
        // SAFETY: NEON is part of aarch64.
        let nibbles = unsafe {
            vget_lane_u64(
                vreinterpret_u64_u8(vshrn_n_u16(vreinterpretq_u16_u8(mask(b)), 4)),
                0,
            )
        };
        nibbles & 0x8888_8888_8888_8888
    }

    /// Whether either block has anything to escape.
    #[inline(always)]
    pub fn any(a: &Block, b: &Block) -> bool {
        // SAFETY: NEON is part of aarch64.
        unsafe { vmaxvq_u8(vorrq_u8(mask(a), mask(b))) != 0 }
    }
}

/// Copies `src` to `dst` until the first byte that needs escaping.
/// Returns its index, or `src.len()` if there is none.
///
/// Bytes after that index may get copied too; they are overwritten later.
/// Nothing is ever read or written outside `src` and `dst[..src.len()]`.
///
/// # Safety
///
/// `dst` must have room for `src.len()` bytes.
#[inline(always)]
unsafe fn copy_until_special(src: &[u8], dst: *mut u8) -> usize {
    let len = src.len();
    let p = src.as_ptr();
    // SAFETY: every load is inside `src`, every store inside
    // `dst[..len]`, both checked against `len` first. The second of two
    // overlapping words only overlaps bytes that are clean, so its lowest
    // hit is a new one.
    unsafe {
        if len > 16 {
            return copy_long(src, dst);
        }
        if len >= 8 {
            let word = load_u64(p);
            store_u64(dst, word);
            let found = specials(word);
            if found != 0 {
                return (found.trailing_zeros() / 8) as usize;
            }
            let last = len - 8;
            let word = load_u64(p.add(last));
            store_u64(dst.add(last), word);
            let found = specials(word);
            if found != 0 {
                return last + (found.trailing_zeros() / 8) as usize;
            }
            return len;
        }
        if len >= 4 {
            let word = load_u32(p);
            store_u32(dst, word);
            let found = specials4(word);
            if found != 0 {
                return (found.trailing_zeros() / 8) as usize;
            }
            let last = len - 4;
            let word = load_u32(p.add(last));
            store_u32(dst.add(last), word);
            let found = specials4(word);
            if found != 0 {
                return last + (found.trailing_zeros() / 8) as usize;
            }
            return len;
        }
        let mut i = 0;
        while i < len {
            let c = *p.add(i);
            *dst.add(i) = c;
            if is_special(c) {
                return i;
            }
            i += 1;
        }
        len
    }
}

/// `copy_until_special` for more than 16 bytes.
#[inline(never)]
unsafe fn copy_long(src: &[u8], dst: *mut u8) -> usize {
    let len = src.len();
    let p = src.as_ptr();
    // Twice as wide where the CPU has it. Asking costs one load of a cached
    // answer, and nothing at all when built with AVX2 switched on.
    #[cfg(target_arch = "x86_64")]
    if len >= 64 && (cfg!(target_feature = "avx2") || std::is_x86_feature_detected!("avx2")) {
        // SAFETY: AVX2 is there, the rest is as in `copy_until_special`.
        return unsafe { avx2::copy_long(src, dst) };
    }
    // SAFETY: as in `copy_until_special`.
    unsafe {
        #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
        {
            let mut i = 0;
            // 32 bytes per round, one branch for both halves.
            while i + 32 <= len {
                let a = wide::load(p.add(i));
                let b = wide::load(p.add(i + 16));
                wide::store(dst.add(i), &a);
                wide::store(dst.add(i + 16), &b);
                if wide::any(&a, &b) {
                    let found = wide::bits(&a);
                    if found != 0 {
                        return i + (found.trailing_zeros() / wide::STRIDE) as usize;
                    }
                    return i + 16 + (wide::bits(&b).trailing_zeros() / wide::STRIDE) as usize;
                }
                i += 32;
            }
            if i + 16 < len {
                let a = wide::load(p.add(i));
                wide::store(dst.add(i), &a);
                let found = wide::bits(&a);
                if found != 0 {
                    return i + (found.trailing_zeros() / wide::STRIDE) as usize;
                }
                i += 16;
            }
            if i < len {
                let last = len - 16;
                let a = wide::load(p.add(last));
                wide::store(dst.add(last), &a);
                let found = wide::bits(&a);
                if found != 0 {
                    return last + (found.trailing_zeros() / wide::STRIDE) as usize;
                }
            }
            len
        }
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        {
            let mut i = 0;
            while i + 8 < len {
                let word = load_u64(p.add(i));
                store_u64(dst.add(i), word);
                let found = specials(word);
                if found != 0 {
                    return i + (found.trailing_zeros() / 8) as usize;
                }
                i += 8;
            }
            let last = len - 8;
            let word = load_u64(p.add(last));
            store_u64(dst.add(last), word);
            let found = specials(word);
            if found != 0 {
                return last + (found.trailing_zeros() / 8) as usize;
            }
            len
        }
    }
}

#[cfg(target_arch = "x86_64")]
mod avx2 {
    use core::arch::x86_64::*;

    /// The same as the SSE2 one, 32 bytes wide.
    #[inline(always)]
    unsafe fn mask(v: __m256i) -> __m256i {
        unsafe {
            let x = _mm256_xor_si256(v, _mm256_set1_epi8(2));
            let control_or_quote = _mm256_cmpeq_epi8(_mm256_min_epu8(x, _mm256_set1_epi8(0x20)), x);
            let backslash = _mm256_cmpeq_epi8(v, _mm256_set1_epi8(b'\\' as i8));
            _mm256_or_si256(control_or_quote, backslash)
        }
    }

    /// `copy_until_special` for 64 bytes and more.
    ///
    /// # Safety
    ///
    /// AVX2 must be there, `src.len() >= 64`, and `dst` must have room for
    /// `src.len()` bytes.
    #[target_feature(enable = "avx2")]
    pub unsafe fn copy_long(src: &[u8], dst: *mut u8) -> usize {
        let len = src.len();
        let p = src.as_ptr();
        // SAFETY: every access is inside `src` and `dst[..len]`; the last
        // block overlaps clean bytes only.
        unsafe {
            let mut i = 0;
            while i + 64 <= len {
                let a = _mm256_loadu_si256(p.add(i).cast());
                let b = _mm256_loadu_si256(p.add(i + 32).cast());
                _mm256_storeu_si256(dst.add(i).cast(), a);
                _mm256_storeu_si256(dst.add(i + 32).cast(), b);
                let (ma, mb) = (mask(a), mask(b));
                let both = _mm256_or_si256(ma, mb);
                if _mm256_testz_si256(both, both) == 0 {
                    let found = _mm256_movemask_epi8(ma) as u32;
                    if found != 0 {
                        return i + found.trailing_zeros() as usize;
                    }
                    return i + 32 + (_mm256_movemask_epi8(mb) as u32).trailing_zeros() as usize;
                }
                i += 64;
            }
            while i < len {
                let at = if i + 32 <= len { i } else { len - 32 };
                let a = _mm256_loadu_si256(p.add(at).cast());
                _mm256_storeu_si256(dst.add(at).cast(), a);
                let found = _mm256_movemask_epi8(mask(a)) as u32;
                if found != 0 {
                    return at + found.trailing_zeros() as usize;
                }
                i = at + 32;
            }
            len
        }
    }
}

/// Writes `s` in quotes, escaped.
#[inline(always)]
pub(crate) fn write_str<S: Sink>(out: &mut S, s: &str) -> Result<(), S::Error> {
    let src = s.as_bytes();
    out.reserve(src.len() + 2)?;
    // SAFETY: `len + 2` bytes are reserved: a quote, the string, a quote.
    unsafe {
        let start = out.cursor();
        *start = b'"';
        let dst = start.add(1);
        let clean = copy_until_special(src, dst);
        if clean == src.len() {
            *dst.add(clean) = b'"';
            out.set_cursor(dst.add(clean + 1));
            Ok(())
        } else {
            escape_from(out, src, clean, dst.add(clean))
        }
    }
}

/// The slow path. `src[at]` needs escaping, everything before it is
/// written and `dst` points right after it.
///
/// # Safety
///
/// The room reserved by `write_str` must still cover `dst` and the rest of
/// the string plus the closing quote.
#[cold]
#[inline(never)]
unsafe fn escape_from<S: Sink>(
    out: &mut S,
    src: &[u8],
    mut at: usize,
    mut dst: *mut u8,
) -> Result<(), S::Error> {
    // Room is kept for the rest of the string unescaped and the closing
    // quote, plus `spare`. An escape eats up to five bytes of spare; when it
    // runs out, room for sixteen more escapes is asked for at once.
    const BATCH: usize = 16 * 5;
    let len = src.len();
    let p = src.as_ptr();
    let mut spare = 0;

    // SAFETY: up to `dst` is always written. The room kept covers a 16-byte
    // store at `dst` whenever 16 bytes of the string are left from where it
    // reads, and an escape whenever `spare` was topped up before it.
    unsafe {
        macro_rules! escape {
            ($at:expr) => {
                let escape = ESCAPES[(*p.add($at) & 127) as usize];
                let n = (escape >> 56) as usize;
                if spare < n - 1 {
                    out.set_cursor(dst);
                    // This escape, the rest unescaped, the quote.
                    let need = n + (len - $at - 1) + 1;
                    spare = if out.reserve(need + BATCH).is_ok() {
                        BATCH + n - 1
                    } else {
                        out.reserve(need)?;
                        n - 1
                    };
                    dst = out.cursor();
                }
                write_escape(dst, escape, n);
                dst = dst.add(n);
                spare -= n - 1;
            };
        }

        // Writes src[from..from + n], n < 16, with one 16-byte copy when
        // there are 16 bytes to read from there, and as it is otherwise.
        #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
        macro_rules! gap {
            ($from:expr, $n:expr) => {
                if $from + 16 <= len {
                    wide::store(dst, &wide::load(p.add($from)));
                } else {
                    copy_bytes(dst, p.add($from), $n);
                }
                dst = dst.add($n);
            };
        }

        loop {
            escape!(at);
            at += 1;

            // Whole blocks: every special in a block is handled straight
            // from its mask, without reading the block again after each one.
            #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
            while at + 16 <= len {
                let block = wide::load(p.add(at));
                let mut bits = wide::bits(&block);
                if bits == 0 {
                    wide::store(dst, &block);
                    dst = dst.add(16);
                    at += 16;
                    continue;
                }
                let mut from = 0;
                while bits != 0 {
                    let k = (bits.trailing_zeros() / wide::STRIDE) as usize;
                    gap!(at + from, k - from);
                    escape!(at + k);
                    from = k + 1;
                    bits &= bits - 1;
                }
                gap!(at + from, 16 - from);
                at += 16;
            }

            // What is left after the blocks, or all of it without SIMD.
            let clean = copy_until_special(&src[at..], dst);
            if at + clean == len {
                *dst.add(clean) = b'"';
                out.set_cursor(dst.add(clean + 1));
                return Ok(());
            }
            dst = dst.add(clean);
            at += clean;
        }
    }
}

/// Writes `s` in quotes as it is, for strings known to need no escaping.
#[inline(always)]
pub(crate) fn write_str_unescaped<S: Sink>(out: &mut S, s: &str) -> Result<(), S::Error> {
    let len = s.len();
    out.reserve(len + 2)?;
    // SAFETY: `len + 2` bytes are reserved.
    unsafe {
        let start = out.cursor();
        *start = b'"';
        copy_bytes(start.add(1), s.as_ptr(), len);
        *start.add(len + 1) = b'"';
        out.set_cursor(start.add(len + 2));
    }
    Ok(())
}

/// Writes `s` without quotes or escaping: a piece of JSON that is ready.
#[inline(always)]
pub(crate) fn write_raw<S: Sink>(out: &mut S, s: &str) -> Result<(), S::Error> {
    let len = s.len();
    out.reserve(len)?;
    // SAFETY: `len` bytes are reserved.
    unsafe {
        let start = out.cursor();
        copy_bytes(start, s.as_ptr(), len);
        out.set_cursor(start.add(len));
    }
    Ok(())
}

// For the macros: keys are escaped while compiling, by the same rules.

pub(crate) const fn escaped_len(s: &[u8]) -> usize {
    let mut len = 0;
    let mut i = 0;
    while i < s.len() {
        len += if is_special(s[i]) {
            (ESCAPES[(s[i] & 127) as usize] >> 56) as usize
        } else {
            1
        };
        i += 1;
    }
    len
}

/// Writes `s` escaped into `out` at `at`, returns where it ended.
pub(crate) const fn escape_into(s: &[u8], out: &mut [u8], mut at: usize) -> usize {
    let mut i = 0;
    while i < s.len() {
        if is_special(s[i]) {
            let escape = ESCAPES[(s[i] & 127) as usize].to_le_bytes();
            let mut k = 0;
            while k < escape[7] as usize {
                out[at] = escape[k];
                at += 1;
                k += 1;
            }
        } else {
            out[at] = s[i];
            at += 1;
        }
        i += 1;
    }
    at
}
