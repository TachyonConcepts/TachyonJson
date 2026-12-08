// Loads, stores, copies and numbers, all through raw pointers into room
// that was reserved before. This is where the speed is, and where the
// unsafe is.

use crate::Sink;

// Unaligned, and little-endian on every target, so that byte 0 of the text
// is always the lowest byte of the word.

#[inline(always)]
pub(crate) unsafe fn load_u64(p: *const u8) -> u64 {
    u64::from_le(unsafe { p.cast::<u64>().read_unaligned() })
}

#[inline(always)]
pub(crate) unsafe fn load_u32(p: *const u8) -> u32 {
    u32::from_le(unsafe { p.cast::<u32>().read_unaligned() })
}

#[inline(always)]
pub(crate) unsafe fn store_u64(p: *mut u8, x: u64) {
    unsafe { p.cast::<u64>().write_unaligned(x.to_le()) }
}

#[inline(always)]
pub(crate) unsafe fn store_u32(p: *mut u8, x: u32) {
    unsafe { p.cast::<u32>().write_unaligned(x.to_le()) }
}

#[inline(always)]
pub(crate) unsafe fn store_u16(p: *mut u8, x: u16) {
    unsafe { p.cast::<u16>().write_unaligned(x.to_le()) }
}

/// `memcpy`, minus the call for short lengths: two overlapping loads and
/// stores cover any length between a size and twice that size.
#[inline(always)]
pub(crate) unsafe fn copy_bytes(dst: *mut u8, src: *const u8, len: usize) {
    // SAFETY: the caller vouches for `len` bytes on both sides, and every
    // access below stays within them.
    unsafe {
        if len > 16 {
            core::ptr::copy_nonoverlapping(src, dst, len);
        } else if len >= 8 {
            let a = load_u64(src);
            let b = load_u64(src.add(len - 8));
            store_u64(dst, a);
            store_u64(dst.add(len - 8), b);
        } else if len >= 4 {
            let a = load_u32(src);
            let b = load_u32(src.add(len - 4));
            store_u32(dst, a);
            store_u32(dst.add(len - 4), b);
        } else if len > 0 {
            // 1 to 3 bytes: first, middle and last cover all of them.
            let a = *src;
            let b = *src.add(len / 2);
            let c = *src.add(len - 1);
            *dst = a;
            *dst.add(len / 2) = b;
            *dst.add(len - 1) = c;
        }
    }
}

/// Reserves `max` bytes and lets `write` fill them through a pointer.
///
/// When `max` does not fit but the actual value might, the value is written
/// to the side first and measured. Only a nearly full `TachyonBuffer` ever
/// gets there; a `Vec` always has room.
///
/// # Safety
///
/// `write` must write at most `max` (and at most 40) bytes of valid UTF-8
/// from the pointer it gets, and return the end of what it wrote.
#[inline(always)]
pub(crate) unsafe fn write_with<S: Sink>(
    out: &mut S,
    max: usize,
    write: impl FnOnce(*mut u8) -> *mut u8,
) -> Result<(), S::Error> {
    if out.reserve(max).is_err() {
        // SAFETY: passed on.
        return unsafe { write_measured(out, write) };
    }
    let start = out.cursor();
    let end = write(start);
    // SAFETY: the caller's promise.
    unsafe { out.set_cursor(end) };
    Ok(())
}

#[cold]
#[inline(never)]
unsafe fn write_measured<S: Sink>(
    out: &mut S,
    write: impl FnOnce(*mut u8) -> *mut u8,
) -> Result<(), S::Error> {
    let mut tmp = [core::mem::MaybeUninit::<u8>::uninit(); 40];
    let start = tmp.as_mut_ptr().cast::<u8>();
    // SAFETY: `write` stays within 40 bytes, and then exactly what it wrote
    // is copied, into exactly as much reserved room.
    unsafe {
        let len = write(start).offset_from(start) as usize;
        out.reserve(len)?;
        let at = out.cursor();
        core::ptr::copy_nonoverlapping(start, at, len);
        out.set_cursor(at.add(len));
    }
    Ok(())
}

// Integers. Same idea as the date in NanoClock: a table of two-digit pairs,
// because table loads are cheaper than the divisions they replace, and
// digits are assembled in a register and stored in one go. Unlike itoa,
// the digits are counted first and written straight to their place, so
// there is no temporary buffer to copy from.

const DIGITS: [u16; 128] = {
    let mut table = [0u16; 128];
    let mut i = 0;
    while i < 100 {
        table[i] = (b'0' + (i / 10) as u8) as u16 | ((b'0' + (i % 10) as u8) as u16) << 8;
        i += 1;
    }
    table
};

#[inline(always)]
fn pair(x: u32) -> u32 {
    DIGITS[(x & 127) as usize] as u32
}

/// 1 to 4 digits of `v < 10_000`.
#[inline(always)]
unsafe fn up_to_4(p: *mut u8, v: u32) -> *mut u8 {
    // SAFETY: at most four bytes, which the caller has room for.
    unsafe {
        if v < 100 {
            if v < 10 {
                *p = b'0' + v as u8;
                p.add(1)
            } else {
                store_u16(p, pair(v) as u16);
                p.add(2)
            }
        } else {
            let (hi, lo) = (v / 100, v % 100);
            if hi < 10 {
                *p = b'0' + hi as u8;
                store_u16(p.add(1), pair(lo) as u16);
                p.add(3)
            } else {
                store_u32(p, pair(hi) | pair(lo) << 16);
                p.add(4)
            }
        }
    }
}

/// 1 to 8 digits of `v < 100_000_000`.
#[inline(always)]
unsafe fn up_to_8(p: *mut u8, v: u32) -> *mut u8 {
    // SAFETY: at most eight bytes.
    unsafe {
        if v < 10_000 {
            up_to_4(p, v)
        } else {
            let (hi, lo) = (v / 10_000, v % 10_000);
            let p = up_to_4(p, hi);
            store_u32(p, pair(lo / 100) | pair(lo % 100) << 16);
            p.add(4)
        }
    }
}

/// Exactly 8 digits of `v < 100_000_000`, leading zeros included.
#[inline(always)]
unsafe fn exactly_8(p: *mut u8, v: u32) {
    let (hi, lo) = (v / 10_000, v % 10_000);
    let word = pair(hi / 100) as u64
        | (pair(hi % 100) as u64) << 16
        | (pair(lo / 100) as u64) << 32
        | (pair(lo % 100) as u64) << 48;
    // SAFETY: eight bytes.
    unsafe { store_u64(p, word) }
}

/// Up to 20 digits. Returns the end.
#[inline(always)]
pub(crate) unsafe fn u64_at(p: *mut u8, v: u64) -> *mut u8 {
    const E8: u64 = 100_000_000;
    const E16: u64 = E8 * E8;
    // SAFETY: at most 20 bytes.
    unsafe {
        if v < E8 {
            up_to_8(p, v as u32)
        } else if v < E16 {
            let p = up_to_8(p, (v / E8) as u32);
            exactly_8(p, (v % E8) as u32);
            p.add(8)
        } else {
            let rest = v % E16;
            let p = up_to_4(p, (v / E16) as u32);
            exactly_8(p, (rest / E8) as u32);
            exactly_8(p.add(8), (rest % E8) as u32);
            p.add(16)
        }
    }
}

/// Up to 20 bytes: a sign and 19 digits.
#[inline(always)]
pub(crate) unsafe fn i64_at(p: *mut u8, v: i64) -> *mut u8 {
    // SAFETY: at most 20 bytes.
    unsafe {
        if v < 0 {
            *p = b'-';
            u64_at(p.add(1), v.unsigned_abs())
        } else {
            u64_at(p, v as u64)
        }
    }
}

/// Up to 39 digits. Rare enough to not deserve anything clever.
#[inline(never)]
pub(crate) unsafe fn u128_at(p: *mut u8, mut v: u128) -> *mut u8 {
    if v <= u64::MAX as u128 {
        // SAFETY: room for 39 covers 20.
        return unsafe { u64_at(p, v as u64) };
    }
    let mut chunks = [0u32; 5];
    let mut n = 0;
    while v >= 100_000_000 {
        chunks[n] = (v % 100_000_000) as u32;
        v /= 100_000_000;
        n += 1;
    }
    // SAFETY: at most 39 bytes: up to 7 leading digits and 4 chunks of 8.
    unsafe {
        let mut p = up_to_8(p, v as u32);
        while n > 0 {
            n -= 1;
            exactly_8(p, chunks[n]);
            p = p.add(8);
        }
        p
    }
}

/// Up to 40 bytes.
#[inline(never)]
pub(crate) unsafe fn i128_at(p: *mut u8, v: i128) -> *mut u8 {
    // SAFETY: at most 40 bytes.
    unsafe {
        if v < 0 {
            *p = b'-';
            u128_at(p.add(1), v.unsigned_abs())
        } else {
            u128_at(p, v as u128)
        }
    }
}

// Floats go to zmij, the same as in serde_json, so the digits match theirs
// to the byte. NaN and infinities are not JSON and become null, also as in
// serde_json.

#[inline(always)]
pub(crate) fn write_f64<S: Sink>(out: &mut S, v: f64) -> Result<(), S::Error> {
    if !v.is_finite() {
        return write_null(out);
    }
    let mut buf = zmij::Buffer::new();
    crate::string::write_raw(out, buf.format_finite(v))
}

#[inline(always)]
pub(crate) fn write_f32<S: Sink>(out: &mut S, v: f32) -> Result<(), S::Error> {
    if !v.is_finite() {
        return write_null(out);
    }
    let mut buf = zmij::Buffer::new();
    crate::string::write_raw(out, buf.format_finite(v))
}

#[inline(always)]
pub(crate) fn write_null<S: Sink>(out: &mut S) -> Result<(), S::Error> {
    // SAFETY: four ASCII bytes into four reserved.
    unsafe {
        write_with(out, 4, |p| {
            store_u32(p, u32::from_le_bytes(*b"null"));
            p.add(4)
        })
    }
}

#[inline(always)]
pub(crate) fn write_bool<S: Sink>(out: &mut S, v: bool) -> Result<(), S::Error> {
    // SAFETY: four or five ASCII bytes, as many reserved.
    unsafe {
        write_with(out, 4 + !v as usize, |p| {
            if v {
                store_u32(p, u32::from_le_bytes(*b"true"));
                p.add(4)
            } else {
                store_u32(p, u32::from_le_bytes(*b"fals"));
                *p.add(4) = b'e';
                p.add(5)
            }
        })
    }
}
