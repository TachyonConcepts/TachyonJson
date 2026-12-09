use core::convert::Infallible;
use core::fmt;
use core::mem::MaybeUninit;

/// A [`TachyonBuffer`] ran out of room.
///
/// Whatever [`json!`](crate::json) was writing when it happened is taken
/// back out, so the buffer never holds half a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Full;

impl fmt::Display for Full {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TachyonBuffer is full")
    }
}

impl std::error::Error for Full {}

mod sealed {
    pub trait Sealed {}
    impl Sealed for Vec<u8> {}
    impl<const N: usize> Sealed for super::TachyonBuffer<N> {}
    #[cfg(feature = "lake")]
    impl Sealed for lake::Droplet<'_> {}
    #[cfg(feature = "lake")]
    impl Sealed for lake::Brook<'_, u8> {}
}

/// Where JSON goes: a `Vec<u8>`, which grows, or a [`TachyonBuffer`], which
/// does not. With the `lake` feature, also a
/// [`Brook<u8>`](https://docs.rs/lake/latest/lake/struct.Brook.html) or a
/// [`Droplet`](https://docs.rs/lake/latest/lake/struct.Droplet.html) of a
/// lake, a view or a sea.
///
/// The methods are internal. Everything else in the crate writes through raw
/// pointers into room these methods promise is there, so the trait is sealed.
pub trait Sink: sealed::Sealed {
    /// `Infallible` for a `Vec<u8>`, [`Full`] for a `TachyonBuffer`,
    /// `lake::Full` for a brook or a droplet.
    type Error;

    /// Makes sure `additional` more bytes fit after the cursor.
    #[doc(hidden)]
    fn reserve(&mut self, additional: usize) -> Result<(), Self::Error>;

    /// The first free byte.
    #[doc(hidden)]
    fn cursor(&mut self) -> *mut u8;

    /// Marks everything up to `cursor` as written.
    ///
    /// # Safety
    ///
    /// `cursor` must lie within the room reserved last, and every byte before
    /// it must be initialized. Valid UTF-8, too: `as_str` relies on it.
    #[doc(hidden)]
    unsafe fn set_cursor(&mut self, cursor: *mut u8);

    /// How much is written so far.
    #[doc(hidden)]
    fn mark(&self) -> usize;

    /// Forgets everything written after `mark`.
    #[doc(hidden)]
    fn rewind(&mut self, mark: usize);

    // json! calls this as a method, so that `buf`, `&mut buf` and an
    // `out: &mut S` all work as the first argument.
    #[doc(hidden)]
    #[inline(always)]
    fn __tachyon_sink(&mut self) -> &mut Self {
        self
    }
}

impl Sink for Vec<u8> {
    type Error = Infallible;

    #[inline(always)]
    fn reserve(&mut self, additional: usize) -> Result<(), Infallible> {
        Vec::reserve(self, additional);
        Ok(())
    }

    #[inline(always)]
    fn cursor(&mut self) -> *mut u8 {
        self.spare_capacity_mut().as_mut_ptr().cast()
    }

    #[inline(always)]
    unsafe fn set_cursor(&mut self, cursor: *mut u8) {
        // SAFETY: the caller wrote everything up to `cursor`, inside the capacity.
        unsafe { self.set_len(cursor.offset_from(self.as_ptr()) as usize) }
    }

    #[inline(always)]
    fn mark(&self) -> usize {
        self.len()
    }

    #[inline(always)]
    fn rewind(&mut self, mark: usize) {
        self.truncate(mark);
    }
}

/// Bytes growing at the top of a lake: an HTTP response with its headers
/// and its JSON body in one place, gone with the lake's next `reset`.
///
/// A droplet on top of a lake grows in place, so nothing is copied and
/// there is no capacity to guess. In a [sea] it never runs out; in a lake
/// or a view a value that does not fit returns `Err(lake::Full)` and leaves
/// the droplet as it was.
///
/// [sea]: https://docs.rs/lake/latest/lake/struct.Sea.html
///
/// ```
/// use tachyon_json::json;
///
/// let mut lake = lake::Lake::new(4096);
/// let mut out = lake.droplet();
/// out.push_str("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n");
/// json!(out, {"message": "Hello, World!"}).unwrap();
/// assert!(out.finish().ends_with(br#"{"message":"Hello, World!"}"#));
/// lake.reset();
/// ```
#[cfg(feature = "lake")]
impl Sink for lake::Droplet<'_> {
    type Error = lake::Full;

    #[inline(always)]
    fn reserve(&mut self, additional: usize) -> Result<(), lake::Full> {
        self.try_reserve(additional)
    }

    #[inline(always)]
    fn cursor(&mut self) -> *mut u8 {
        self.spare_capacity_mut().as_mut_ptr().cast()
    }

    #[inline(always)]
    unsafe fn set_cursor(&mut self, cursor: *mut u8) {
        // SAFETY: the caller wrote everything up to `cursor`, inside the
        // room reserved last, which is right after the bytes.
        unsafe {
            let len = cursor.offset_from(self.as_bytes().as_ptr()) as usize;
            self.set_len(len);
        }
    }

    #[inline(always)]
    fn mark(&self) -> usize {
        self.len()
    }

    #[inline(always)]
    fn rewind(&mut self, mark: usize) {
        self.truncate(mark);
    }
}

/// Bytes growing at the top of a lake, with room taken ahead of time like a
/// `Vec`: the fastest place for JSON in a lake.
///
/// A write only moves the brook's own length, the way it does in a `Vec`,
/// and the room grows in place while the brook is on top, so nothing is
/// copied. `finish` gives back the room that was not used.
///
/// ```
/// use tachyon_json::json;
///
/// let mut lake = lake::Lake::new(4096);
/// let mut out = lake.brook::<u8>();
/// out.extend_from_slice(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n");
/// json!(out, {"message": "Hello, World!"}).unwrap();
/// assert!(out.finish().ends_with(br#"{"message":"Hello, World!"}"#));
/// lake.reset();
/// ```
#[cfg(feature = "lake")]
impl Sink for lake::Brook<'_, u8> {
    type Error = lake::Full;

    #[inline(always)]
    fn reserve(&mut self, additional: usize) -> Result<(), lake::Full> {
        self.try_reserve(additional)
    }

    #[inline(always)]
    fn cursor(&mut self) -> *mut u8 {
        self.spare_capacity_mut().as_mut_ptr().cast()
    }

    #[inline(always)]
    unsafe fn set_cursor(&mut self, cursor: *mut u8) {
        // SAFETY: the caller wrote everything up to `cursor`, inside the
        // room reserved last, which is right after the bytes.
        unsafe {
            let len = cursor.offset_from(self.as_ptr()) as usize;
            self.set_len(len);
        }
    }

    #[inline(always)]
    fn mark(&self) -> usize {
        self.len()
    }

    #[inline(always)]
    fn rewind(&mut self, mark: usize) {
        self.truncate(mark);
    }
}

/// A fixed-size buffer, for when the size of the output is known and a
/// `Vec` would be one allocation too many.
///
/// Writing more than fits returns [`Full`]. It never reallocates, never
/// panics and, unlike version 1, never writes past its end.
///
/// ```
/// use tachyon_json::{TachyonBuffer, json};
///
/// let mut buf = TachyonBuffer::<64>::new();
/// json!(buf, {"message": "Hello, World!"}).unwrap();
/// assert_eq!(buf.as_str(), r#"{"message":"Hello, World!"}"#);
/// ```
#[derive(Clone, Copy)]
pub struct TachyonBuffer<const N: usize> {
    len: usize,
    // Never zeroed: a buffer that is cleared on every request should not
    // also be memset on every request.
    buf: [MaybeUninit<u8>; N],
}

impl<const N: usize> TachyonBuffer<N> {
    /// An empty buffer.
    #[inline(always)]
    pub const fn new() -> Self {
        TachyonBuffer {
            len: 0,
            buf: [MaybeUninit::uninit(); N],
        }
    }

    /// Empties the buffer. Nothing is overwritten, only forgotten.
    #[inline(always)]
    pub fn clear(&mut self) {
        self.len = 0;
    }

    /// Bytes written so far.
    #[inline(always)]
    pub fn len(&self) -> usize {
        self.len
    }

    /// `true` if nothing is written.
    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// `N`.
    #[inline(always)]
    pub const fn capacity(&self) -> usize {
        N
    }

    /// Bytes still free.
    #[inline(always)]
    pub fn remaining(&self) -> usize {
        N - self.len
    }

    /// What has been written.
    #[inline(always)]
    pub fn as_bytes(&self) -> &[u8] {
        // SAFETY: the first `len` bytes are initialized, `len <= N`.
        unsafe { core::slice::from_raw_parts(self.buf.as_ptr().cast(), self.len) }
    }

    /// What has been written, as text.
    #[inline(always)]
    pub fn as_str(&self) -> &str {
        // SAFETY: only `&str`s and ASCII ever get in, and values are only cut
        // off at the start of an ASCII byte. Skipping the UTF-8 check is the
        // whole reason this is not `str::from_utf8`.
        unsafe { core::str::from_utf8_unchecked(self.as_bytes()) }
    }

    /// Appends text as it is, for example HTTP headers before the body.
    #[inline]
    pub fn push_str(&mut self, s: &str) -> Result<(), Full> {
        Sink::reserve(self, s.len())?;
        // SAFETY: `s.len()` bytes are reserved.
        unsafe {
            let at = self.cursor();
            core::ptr::copy_nonoverlapping(s.as_ptr(), at, s.len());
            self.set_cursor(at.add(s.len()));
        }
        Ok(())
    }
}

impl<const N: usize> Sink for TachyonBuffer<N> {
    type Error = Full;

    #[inline(always)]
    fn reserve(&mut self, additional: usize) -> Result<(), Full> {
        if additional <= N - self.len {
            Ok(())
        } else {
            Err(Full)
        }
    }

    #[inline(always)]
    fn cursor(&mut self) -> *mut u8 {
        // SAFETY: `len <= N`, so this is at most one past the end.
        unsafe { self.buf.as_mut_ptr().add(self.len).cast() }
    }

    #[inline(always)]
    unsafe fn set_cursor(&mut self, cursor: *mut u8) {
        // SAFETY: the caller keeps `cursor` inside the buffer.
        self.len = unsafe { cursor.offset_from(self.buf.as_ptr().cast()) } as usize;
    }

    #[inline(always)]
    fn mark(&self) -> usize {
        self.len
    }

    #[inline(always)]
    fn rewind(&mut self, mark: usize) {
        if mark < self.len {
            self.len = mark;
        }
    }
}

impl<const N: usize> Default for TachyonBuffer<N> {
    #[inline(always)]
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> AsRef<[u8]> for TachyonBuffer<N> {
    #[inline(always)]
    fn as_ref(&self) -> &[u8] {
        self.as_bytes()
    }
}

impl<const N: usize> AsRef<str> for TachyonBuffer<N> {
    #[inline(always)]
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl<const N: usize> fmt::Display for TachyonBuffer<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl<const N: usize> fmt::Debug for TachyonBuffer<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TachyonBuffer<{N}>({:?})", self.as_str())
    }
}
