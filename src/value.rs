use crate::encode::Encode;
use crate::{Sink, raw, string};

/// A JSON value whose shape is only known at run time, borrowed all the way
/// down, so building one allocates nothing either.
///
/// When the shape is known while compiling, [`json!`](crate::json) is
/// faster: it does the shape at compile time and only the values at run time.
///
/// ```
/// use tachyon_json::{TachyonPair, TachyonValue as V, to_string};
///
/// let tags = [V::String("admin"), V::String("navy")];
/// let user = [
///     TachyonPair { key: "name", value: V::String("Grace") },
///     TachyonPair { key: "phone", value: V::Undefined },
///     TachyonPair { key: "tags", value: V::Array(&tags) },
/// ];
/// assert_eq!(to_string(&V::Object(&user)), r#"{"name":"Grace","tags":["admin","navy"]}"#);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TachyonValue<'a> {
    /// `null`.
    Null,
    /// Left out of objects altogether, like in JavaScript; `null` anywhere else.
    Undefined,
    /// `true` or `false`.
    Bool(bool),
    /// A signed integer.
    Int(i64),
    /// An unsigned integer.
    UInt(u64),
    /// A float. NaN and infinities become `null`.
    Float(f64),
    /// A string, escaped as needed.
    String(&'a str),
    /// An array.
    Array(&'a [TachyonValue<'a>]),
    /// An object, members in the given order.
    Object(&'a [TachyonPair<'a>]),
}

/// One member of a [`TachyonValue::Object`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TachyonPair<'a> {
    /// The key, escaped as needed.
    pub key: &'a str,
    /// The value.
    pub value: TachyonValue<'a>,
}

#[inline(always)]
fn byte<S: Sink>(out: &mut S, b: u8) -> Result<(), S::Error> {
    // SAFETY: one ASCII byte into one reserved.
    unsafe {
        raw::write_with(out, 1, |p| {
            *p = b;
            p.add(1)
        })
    }
}

impl Encode for TachyonValue<'_> {
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        match *self {
            TachyonValue::Null | TachyonValue::Undefined => raw::write_null(out),
            TachyonValue::Bool(v) => raw::write_bool(out, v),
            TachyonValue::Int(v) => v.encode(out),
            TachyonValue::UInt(v) => v.encode(out),
            TachyonValue::Float(v) => raw::write_f64(out, v),
            TachyonValue::String(v) => string::write_str(out, v),
            TachyonValue::Array(items) => items.encode(out),
            TachyonValue::Object(pairs) => {
                byte(out, b'{')?;
                let mut first = true;
                for pair in pairs {
                    if let TachyonValue::Undefined = pair.value {
                        continue;
                    }
                    if !first {
                        byte(out, b',')?;
                    }
                    first = false;
                    string::write_str(out, pair.key)?;
                    byte(out, b':')?;
                    pair.value.encode(out)?;
                }
                byte(out, b'}')
            }
        }
    }
}

impl<'a> From<&'a str> for TachyonValue<'a> {
    fn from(v: &'a str) -> Self {
        TachyonValue::String(v)
    }
}

impl From<bool> for TachyonValue<'_> {
    fn from(v: bool) -> Self {
        TachyonValue::Bool(v)
    }
}

impl From<i64> for TachyonValue<'_> {
    fn from(v: i64) -> Self {
        TachyonValue::Int(v)
    }
}

impl From<u64> for TachyonValue<'_> {
    fn from(v: u64) -> Self {
        TachyonValue::UInt(v)
    }
}

impl From<f64> for TachyonValue<'_> {
    fn from(v: f64) -> Self {
        TachyonValue::Float(v)
    }
}

impl<'a, T: Into<TachyonValue<'a>>> From<Option<T>> for TachyonValue<'a> {
    fn from(v: Option<T>) -> Self {
        v.map_or(TachyonValue::Null, Into::into)
    }
}
