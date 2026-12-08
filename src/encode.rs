use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::Arc;

use crate::Sink;
use crate::raw::{self, write_with};
use crate::string;

/// A value that can be written as JSON.
///
/// Implemented for strings, numbers, `bool`, `Option`, slices, `Vec`,
/// arrays, maps with string keys and the usual pointers. For your own types,
/// call [`json!`](crate::json) inside:
///
/// ```
/// use tachyon_json::{Encode, Sink, json};
///
/// struct World {
///     id: i32,
///     random_number: i32,
/// }
///
/// impl Encode for World {
///     fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
///         json!(out, {"id": self.id, "randomNumber": self.random_number})
///     }
/// }
///
/// let rows = [World { id: 1, random_number: 2 }, World { id: 3, random_number: 4 }];
/// let mut out = Vec::new();
/// rows.encode(&mut out).unwrap();
/// assert_eq!(out, br#"[{"id":1,"randomNumber":2},{"id":3,"randomNumber":4}]"#);
/// ```
pub trait Encode {
    /// Writes `self` to `out`.
    ///
    /// On error, part of the value may already be in `out`. [`json!`](crate::json)
    /// cleans that up; a direct call does not.
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error>;
}

impl Encode for str {
    #[inline(always)]
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        string::write_str(out, self)
    }
}

impl Encode for String {
    #[inline(always)]
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        string::write_str(out, self)
    }
}

impl Encode for Cow<'_, str> {
    #[inline(always)]
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        string::write_str(out, self)
    }
}

impl Encode for char {
    #[inline(always)]
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        string::write_str(out, self.encode_utf8(&mut [0; 4]))
    }
}

/// A string written as it is, without looking for anything to escape.
///
/// For strings you know are clean: identifiers, enum names, hex. A string
/// with a `"`, `\` or control character in it gives you broken JSON. Broken
/// JSON only, never broken memory, which is why this is not `unsafe`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NoEscape<'a>(pub &'a str);

impl Encode for NoEscape<'_> {
    #[inline(always)]
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        string::write_str_unescaped(out, self.0)
    }
}

/// JSON that is ready, written as it is: no quotes, no escaping, no checks.
///
/// For pieces that are cached or come from somewhere else already encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RawJson<'a>(pub &'a str);

impl Encode for RawJson<'_> {
    #[inline(always)]
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        string::write_raw(out, self.0)
    }
}

macro_rules! integers {
    ($($t:ty => $at:ident as $wide:ty, $max:expr;)*) => {$(
        impl Encode for $t {
            #[inline(always)]
            fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
                let v = *self as $wide;
                // SAFETY: `$max` is the longest this type can get, all ASCII.
                unsafe { write_with(out, $max, |p| raw::$at(p, v)) }
            }
        }
    )*};
}

integers! {
    u8 => u64_at as u64, 3;
    u16 => u64_at as u64, 5;
    u32 => u64_at as u64, 10;
    u64 => u64_at as u64, 20;
    usize => u64_at as u64, 20;
    i8 => i64_at as i64, 4;
    i16 => i64_at as i64, 6;
    i32 => i64_at as i64, 11;
    i64 => i64_at as i64, 20;
    isize => i64_at as i64, 20;
    u128 => u128_at as u128, 39;
    i128 => i128_at as i128, 40;
}

impl Encode for f64 {
    #[inline(always)]
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        raw::write_f64(out, *self)
    }
}

impl Encode for f32 {
    #[inline(always)]
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        raw::write_f32(out, *self)
    }
}

impl Encode for bool {
    #[inline(always)]
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        raw::write_bool(out, *self)
    }
}

impl Encode for () {
    #[inline(always)]
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        raw::write_null(out)
    }
}

impl<T: Encode> Encode for Option<T> {
    #[inline(always)]
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        match self {
            Some(v) => v.encode(out),
            None => raw::write_null(out),
        }
    }
}

#[inline(always)]
fn byte<S: Sink>(out: &mut S, b: u8) -> Result<(), S::Error> {
    // SAFETY: one ASCII byte into one reserved.
    unsafe {
        write_with(out, 1, |p| {
            *p = b;
            p.add(1)
        })
    }
}

#[inline]
fn write_seq<'a, S: Sink, T: Encode + 'a>(
    out: &mut S,
    items: impl IntoIterator<Item = &'a T>,
) -> Result<(), S::Error> {
    byte(out, b'[')?;
    let mut first = true;
    for item in items {
        if !first {
            byte(out, b',')?;
        }
        first = false;
        item.encode(out)?;
    }
    byte(out, b']')
}

impl<T: Encode> Encode for [T] {
    #[inline]
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        write_seq(out, self)
    }
}

impl<T: Encode, const N: usize> Encode for [T; N] {
    #[inline]
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        write_seq(out, self)
    }
}

impl<T: Encode> Encode for Vec<T> {
    #[inline]
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        write_seq(out, self)
    }
}

#[inline]
fn write_map<'a, S: Sink, K: AsRef<str> + 'a, V: Encode + 'a>(
    out: &mut S,
    entries: impl IntoIterator<Item = (&'a K, &'a V)>,
) -> Result<(), S::Error> {
    byte(out, b'{')?;
    let mut first = true;
    for (key, value) in entries {
        if !first {
            byte(out, b',')?;
        }
        first = false;
        string::write_str(out, key.as_ref())?;
        byte(out, b':')?;
        value.encode(out)?;
    }
    byte(out, b'}')
}

impl<K: AsRef<str>, V: Encode, H> Encode for HashMap<K, V, H> {
    #[inline]
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        write_map(out, self)
    }
}

impl<K: AsRef<str>, V: Encode> Encode for BTreeMap<K, V> {
    #[inline]
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        write_map(out, self)
    }
}

macro_rules! pointers {
    ($($p:ty),*) => {$(
        impl<T: Encode + ?Sized> Encode for $p {
            #[inline(always)]
            fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
                (**self).encode(out)
            }
        }
    )*};
}

pointers!(&T, &mut T, Box<T>, Rc<T>, Arc<T>);

/// Encodes `value` into a new `Vec`.
#[inline]
pub fn to_vec<T: Encode + ?Sized>(value: &T) -> Vec<u8> {
    let mut out = Vec::new();
    let Ok(()) = value.encode(&mut out);
    out
}

/// Encodes `value` into a new `String`.
#[inline]
pub fn to_string<T: Encode + ?Sized>(value: &T) -> String {
    // SAFETY: everything written is valid UTF-8, see `Sink::set_cursor`.
    unsafe { String::from_utf8_unchecked(to_vec(value)) }
}
