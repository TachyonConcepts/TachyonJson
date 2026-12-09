//! JSON output, as fast as I could make it.
//!
//! ```
//! use tachyon_json::{TachyonBuffer, json};
//!
//! let mut buf = TachyonBuffer::<64>::new();
//! json!(buf, {"message": "Hello, World!"}).unwrap();
//! assert_eq!(buf.as_str(), r#"{"message":"Hello, World!"}"#);
//! ```
//!
//! - [`json!`] writes JSON of a shape known at compile time. The shape is
//!   put together at compile time, so at run time only the values are left.
//! - [`Encode`] is what values implement: strings, numbers, `bool`, `Option`,
//!   slices, maps, and your own types through `json!`.
//! - [`TachyonValue`] is for shapes only known at run time.
//! - Output goes into a `Vec<u8>` or a [`TachyonBuffer`] on the stack, and
//!   with the `lake` feature into a [lake](https://docs.rs/lake) `Brook<u8>`
//!   or `Droplet`.
//!
//! Strings are checked eight bytes at a time while they are copied.
//! Integers are written straight into place, floats go through zmij, the same
//! as in serde_json. The output is byte for byte what serde_json writes.
//!
//! The `unsafe` in here is the kind that makes it faster: unchecked writes
//! into room reserved in advance, unaligned loads and stores. The API on top
//! of it is safe.

#![warn(missing_docs)]

mod encode;
mod macros;
mod raw;
mod sink;
mod string;
mod value;

pub use encode::{Encode, NoEscape, RawJson, to_string, to_vec};
pub use sink::{Full, Sink, TachyonBuffer};
pub use value::{TachyonPair, TachyonValue};

#[doc(hidden)]
pub mod __private {
    use crate::Sink;
    use crate::string::{escape_into, escaped_len};

    /// A constant piece of JSON, as the macros see it.
    pub enum Part {
        /// Punctuation and literals, written as they are.
        Raw(&'static str),
        /// A key, written in quotes and escaped.
        Key(&'static str),
    }

    pub const fn piece_len(parts: &[Part]) -> usize {
        let mut len = 0;
        let mut i = 0;
        while i < parts.len() {
            len += match parts[i] {
                Part::Raw(s) => s.len(),
                Part::Key(k) => escaped_len(k.as_bytes()) + 2,
            };
            i += 1;
        }
        len
    }

    pub const fn piece<const N: usize>(parts: &[Part]) -> [u8; N] {
        let mut out = [0u8; N];
        let mut at = 0;
        let mut i = 0;
        while i < parts.len() {
            match parts[i] {
                Part::Raw(s) => {
                    let s = s.as_bytes();
                    let mut k = 0;
                    while k < s.len() {
                        out[at] = s[k];
                        at += 1;
                        k += 1;
                    }
                }
                Part::Key(k) => {
                    out[at] = b'"';
                    at = escape_into(k.as_bytes(), &mut out, at + 1);
                    out[at] = b'"';
                    at += 1;
                }
            }
            i += 1;
        }
        assert!(at == N);
        out
    }

    #[inline(always)]
    pub fn put<S: Sink, const N: usize>(out: &mut S, bytes: &[u8; N]) -> Result<(), S::Error> {
        out.reserve(N)?;
        // SAFETY: `N` bytes are reserved; the pieces are ASCII and keys that
        // came from `&str`s.
        unsafe {
            let at = out.cursor();
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), at, N);
            out.set_cursor(at.add(N));
        }
        Ok(())
    }
}
