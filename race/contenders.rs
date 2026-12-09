// Everybody serializing the same data. Every function writes into `out`,
// which the caller empties and reuses, so nobody pays for allocating the
// output except the crates that cannot help it (miniserde, json).
//
// The data types derive serde, miniserde and nanoserde at once, so every
// crate serializes the very same struct. same_bytes.rs checks that the
// output is the same everywhere.

use tachyon_json::{Encode, NoEscape, Sink, TachyonBuffer, json};

pub type Contender<T> = (&'static str, fn(&T, &mut Vec<u8>));

#[derive(serde::Serialize, miniserde::Serialize, nanoserde::SerJson)]
pub struct Message {
    pub message: String,
}

#[derive(serde::Serialize, miniserde::Serialize, nanoserde::SerJson)]
pub struct World {
    pub id: i32,
    #[serde(rename = "randomNumber")]
    #[nserde(rename = "randomNumber")]
    pub random_number: i32,
}

#[derive(serde::Serialize, miniserde::Serialize, nanoserde::SerJson)]
pub struct Address {
    pub street: String,
    pub city: String,
    pub zip: String,
}

#[derive(serde::Serialize, miniserde::Serialize, nanoserde::SerJson)]
pub struct User {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub active: bool,
    pub score: f64,
    pub tags: Vec<String>,
    pub address: Address,
    #[serde(rename = "managerId")]
    #[nserde(rename = "managerId")]
    pub manager_id: Option<u64>,
}

// tachyon_json: a json! per type, the shape done at compile time.

impl Encode for Message {
    #[inline]
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        json!(out, {"message": self.message})
    }
}

impl Encode for World {
    #[inline]
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        json!(out, {"id": self.id, "randomNumber": self.random_number})
    }
}

impl Encode for Address {
    #[inline]
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        json!(out, {"street": self.street, "city": self.city, "zip": self.zip})
    }
}

impl Encode for User {
    #[inline]
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        json!(out, {
            "id": self.id,
            "name": self.name,
            "email": self.email,
            "active": self.active,
            "score": self.score,
            "tags": self.tags,
            "address": self.address,
            "managerId": self.manager_id,
        })
    }
}

// The same for every workload: one function per crate, generic over the
// data, so each group below only lists who takes part.

pub fn tachyon<T: Encode + ?Sized>(v: &T, out: &mut Vec<u8>) {
    let Ok(()) = v.encode(out);
}

/// tachyon_json into a lake brook, copied out here only so that the check
/// can see it. The race keeps a lake for as long as the worker and copies
/// nothing.
pub fn tachyon_brook<T: Encode + ?Sized>(v: &T, out: &mut Vec<u8>) {
    let lake = lake::Lake::new(1 << 16);
    let mut b = lake.brook::<u8>();
    v.encode(&mut b).unwrap();
    out.extend_from_slice(&b);
}

/// The same into a droplet.
pub fn tachyon_droplet<T: Encode + ?Sized>(v: &T, out: &mut Vec<u8>) {
    let lake = lake::Lake::new(1 << 16);
    let mut d = lake.droplet();
    v.encode(&mut d).unwrap();
    out.extend_from_slice(d.as_bytes());
}

pub fn serde_json<T: serde::Serialize + ?Sized>(v: &T, out: &mut Vec<u8>) {
    serde_json::to_writer(out, v).unwrap();
}

pub fn sonic_rs<T: serde::Serialize + ?Sized>(v: &T, out: &mut Vec<u8>) {
    sonic_rs::to_writer(out, v).unwrap();
}

pub fn simd_json<T: serde::Serialize + ?Sized>(v: &T, out: &mut Vec<u8>) {
    simd_json::serde::to_writer(out, v).unwrap();
}

pub fn nanoserde<T: nanoserde::SerJson + ?Sized>(v: &T, out: &mut Vec<u8>) {
    // Writes into a String; this one reuses the Vec's allocation for it.
    let mut state = nanoserde::SerJsonState::new(String::from_utf8(std::mem::take(out)).unwrap());
    v.ser_json(0, &mut state);
    *out = state.out.into_bytes();
}

pub fn miniserde<T: miniserde::Serialize + ?Sized>(v: &T, out: &mut Vec<u8>) {
    // Only knows how to return a new String.
    out.extend_from_slice(miniserde::json::to_string(v).as_bytes());
}

// The json crate builds its own tree first, so it gets a converter per type.

pub trait ToJsonCrate {
    fn to_json(&self) -> json::JsonValue;
}

pub fn json_crate<T: ToJsonCrate + ?Sized>(v: &T, out: &mut Vec<u8>) {
    v.to_json().write(out).unwrap();
}

impl ToJsonCrate for Message {
    fn to_json(&self) -> json::JsonValue {
        json::object! { "message" => self.message.as_str() }
    }
}

impl ToJsonCrate for World {
    fn to_json(&self) -> json::JsonValue {
        json::object! { "id" => self.id, "randomNumber" => self.random_number }
    }
}

impl ToJsonCrate for User {
    fn to_json(&self) -> json::JsonValue {
        let tags: Vec<&str> = self.tags.iter().map(String::as_str).collect();
        json::object! {
            "id" => self.id,
            "name" => self.name.as_str(),
            "email" => self.email.as_str(),
            "active" => self.active,
            "score" => self.score,
            "tags" => tags,
            "address" => json::object! {
                "street" => self.address.street.as_str(),
                "city" => self.address.city.as_str(),
                "zip" => self.address.zip.as_str(),
            },
            "managerId" => self.manager_id,
        }
    }
}

impl<T: ToJsonCrate> ToJsonCrate for Vec<T> {
    fn to_json(&self) -> json::JsonValue {
        json::JsonValue::Array(self.iter().map(T::to_json).collect())
    }
}

impl ToJsonCrate for String {
    fn to_json(&self) -> json::JsonValue {
        self.as_str().into()
    }
}

impl ToJsonCrate for u64 {
    fn to_json(&self) -> json::JsonValue {
        (*self).into()
    }
}

impl ToJsonCrate for f64 {
    fn to_json(&self) -> json::JsonValue {
        (*self).into()
    }
}

// The data. The same for the benchmark and for the test that checks
// everybody writes the same thing.

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

pub fn message() -> Message {
    Message {
        message: "Hello, World!".into(),
    }
}

pub fn worlds() -> Vec<World> {
    let mut rng = Rng(1);
    (0..20)
        .map(|_| World {
            id: (rng.next() % 10_000) as i32 + 1,
            random_number: (rng.next() % 10_000) as i32 + 1,
        })
        .collect()
}

pub fn user() -> User {
    User {
        id: 1906,
        name: "Grace Hopper".into(),
        email: "grace.hopper@navy.example".into(),
        active: true,
        score: 98.6,
        tags: vec!["admin".into(), "navy".into(), "cobol".into()],
        address: Address {
            street: "221B Baker Street".into(),
            city: "Arlington".into(),
            zip: "22201".into(),
        },
        manager_id: Some(42),
    }
}

/// About 1 KiB of plain prose.
pub fn clean_text() -> String {
    "The quick brown fox jumps over the lazy dog, again and again. ".repeat(16)
}

/// About 1 KiB with a quote or a line break every 30 bytes or so.
pub fn escaped_text() -> String {
    "He said \"fine\".\nShe said \"fine\" too.\n".repeat(26)
}

/// Integers of every size, not just huge ones.
pub fn integers() -> Vec<u64> {
    let mut rng = Rng(2);
    (0..256).map(|_| rng.next() >> (rng.next() % 64)).collect()
}

/// Floats like the ones in real data: a few digits, either side of the point.
pub fn floats() -> Vec<f64> {
    let mut rng = Rng(3);
    (0..256)
        .map(|_| (rng.next() % 2_000_000) as f64 / 1000.0 - 1000.0)
        .collect()
}

// Who takes part where.

macro_rules! everybody {
    ($t:ty) => {
        vec![
            ("tachyon_json", tachyon::<$t> as fn(&$t, &mut Vec<u8>)),
            ("serde_json", serde_json::<$t>),
            ("sonic-rs", sonic_rs::<$t>),
            ("simd-json", simd_json::<$t>),
            ("nanoserde", nanoserde::<$t>),
            ("miniserde", miniserde::<$t>),
            ("json", json_crate::<$t>),
        ]
    };
}

pub fn message_contenders() -> Vec<Contender<Message>> {
    let mut all = everybody!(Message);
    all.extend([
        (
            "tachyon_json, TachyonBuffer",
            tachyon_buffer as fn(&Message, &mut Vec<u8>),
        ),
        ("tachyon_json, NoEscape", tachyon_no_escape),
        ("tachyon_json, lake Brook", tachyon_brook::<Message>),
        ("tachyon_json, lake Droplet", tachyon_droplet::<Message>),
        ("tachyon_json 1.0", tachyon_v1),
    ]);
    all
}

pub fn worlds_contenders() -> Vec<Contender<Vec<World>>> {
    let mut all = everybody!(Vec<World>);
    all.push(("tachyon_json, lake Brook", tachyon_brook::<Vec<World>>));
    all.push(("tachyon_json, lake Droplet", tachyon_droplet::<Vec<World>>));
    all
}

pub fn user_contenders() -> Vec<Contender<User>> {
    everybody!(User)
}

pub fn text_contenders() -> Vec<Contender<String>> {
    everybody!(String)
}

pub fn integer_contenders() -> Vec<Contender<Vec<u64>>> {
    everybody!(Vec<u64>)
}

pub fn float_contenders() -> Vec<Contender<Vec<f64>>> {
    everybody!(Vec<f64>)
}

// The TechEmpower case gets a few more: tachyon_json into its stack
// buffer, into a lake, with NoEscape, and version 1.

pub fn tachyon_buffer(m: &Message, out: &mut Vec<u8>) {
    let mut buf = TachyonBuffer::<64>::new();
    json!(buf, {"message": m.message}).unwrap();
    out.extend_from_slice(buf.as_bytes());
}

pub fn tachyon_no_escape(m: &Message, out: &mut Vec<u8>) {
    let Ok(()) = json!(out, {"message": NoEscape(&m.message)});
}

pub fn tachyon_v1(_: &Message, out: &mut Vec<u8>) {
    let mut buf = v1::TachyonBuffer::<100>::default();
    v1::message(&mut buf);
    out.extend_from_slice(unsafe { buf.as_slice() });
}

/// The finished answer copied in, which is no serializing at all. Not a
/// contender, just the floor for scale.
pub fn copy_of_the_answer(_: &Message, out: &mut Vec<u8>) {
    out.extend_from_slice(br#"{"message":"Hello, World!"}"#);
}

/// tachyon_json 1.0, kept as it was, for the record. It only did the
/// TechEmpower message, from literals, so that is all it gets to run.
#[allow(unsafe_op_in_unsafe_fn, unused_unsafe, static_mut_refs, clippy::all)]
pub mod v1 {
    #[derive(Clone, Copy, Debug)]
    pub struct TachyonBuffer<const N: usize> {
        pub(super) buf: [u8; N],
        pub(super) pos: usize,
        pub(super) error: bool,
    }
    impl<const N: usize> Default for TachyonBuffer<N> {
        #[inline(always)]
        fn default() -> Self {
            Self {
                buf: [0u8; N],
                pos: 0,
                error: false,
            }
        }
    }

    impl<const N: usize> TachyonBuffer<N> {
        #[inline(always)]
        pub fn reset_pos(&mut self) {
            self.pos = 0;
            return;
        }
        #[inline(always)]
        pub unsafe fn write(&mut self, s: &[u8]) {
            if self.error || self.pos + s.len() > N {
                self.error = true;
                return;
            }
            std::ptr::copy_nonoverlapping(s.as_ptr(), self.buf.as_mut_ptr().add(self.pos), s.len());
            self.pos += s.len();
        }

        #[inline(always)]
        pub unsafe fn write_str(&mut self, s: &str) {
            self.write(s.as_bytes());
        }

        #[inline(always)]
        pub unsafe fn as_slice(&self) -> &[u8] {
            &self.buf[..self.pos]
        }

        #[inline(always)]
        pub unsafe fn write_char_fast(&mut self, c: u8) {
            *self.buf.as_mut_ptr().add(self.pos) = c;
            self.pos += 1;
        }
    }

    macro_rules! tcopy {
        ($len:expr, $this:expr, $dst:expr, $src:expr) => {{
            match $len {
                7 => {
                    use core::ptr;
                    let val = ptr::read_unaligned($src as *const u64);
                    ptr::write_unaligned($dst as *mut u64, val);
                    $this.pos += 7;
                }
                13 => {
                    use core::ptr;
                    let val1 = ptr::read_unaligned($src as *const u64);
                    ptr::write_unaligned($dst as *mut u64, val1);
                    let val2 = ptr::read_unaligned($src.add(8) as *const u32);
                    ptr::write_unaligned($dst.add(8) as *mut u32, val2);
                    *$dst.add(12) = *$src.add(12);
                    $this.pos += 13;
                }
                _ => {
                    std::ptr::copy_nonoverlapping($src, $dst, $len);
                    $this.pos += $len;
                }
            }
        }};
    }

    const CONTROL_ESCAPES: [&[u8]; 32] = [
        br"\u0000", br"\u0001", br"\u0002", br"\u0003", br"\u0004", br"\u0005", br"\u0006",
        br"\u0007", br"\b", br"\t", br"\n", br"\u000B", br"\f", br"\r", br"\u000E", br"\u000F",
        br"\u0010", br"\u0011", br"\u0012", br"\u0013", br"\u0014", br"\u0015", br"\u0016",
        br"\u0017", br"\u0018", br"\u0019", br"\u001A", br"\u001B", br"\u001C", br"\u001D",
        br"\u001E", br"\u001F",
    ];

    #[repr(u8)]
    pub enum TachyonValue<'a> {
        String(&'a str) = 0,
        Number(f64) = 1,
        Object(TachyonObject<'a>) = 2,
        Array(&'a [TachyonValue<'a>]) = 3,
        True = 4,
        False = 5,
        Null = 6,
        Undefined = 7,
    }

    pub struct TachyonObject<'a> {
        pub ptr: *const TachyonPair<'a>,
        pub len: usize,
    }

    pub struct TachyonPair<'a> {
        pub key: &'a str,
        pub value: TachyonValue<'a>,
    }

    impl<'a> TachyonValue<'a> {
        #[inline(always)]
        pub unsafe fn encode<const N: usize>(&self, b: &mut TachyonBuffer<N>, no_escape: bool) {
            match self {
                TachyonValue::String(s) => {
                    if no_escape {
                        b.write_char_fast(b'"');
                        let src = s.as_ptr();
                        let len = s.len();
                        let dst = b.buf.as_mut_ptr().add(b.pos);
                        tcopy!(len, b, dst, src);
                        b.write_char_fast(b'"');
                    } else {
                        b.write_char_fast(b'"');
                        let bytes = s.as_bytes();
                        let mut i = 0;
                        while i < bytes.len() {
                            let c = bytes[i];
                            match c {
                                b'"' => b.write(b"\\\""),
                                b'\\' => b.write(b"\\\\"),
                                0x00..=0x1F => b.write(CONTROL_ESCAPES[c as usize]),
                                _ => b.write_char_fast(c),
                            }
                            i += 1;
                        }
                        b.write_char_fast(b'"');
                    }
                }
                TachyonValue::Number(n) => {
                    let mut buf = ryu::Buffer::new();
                    b.write_str(buf.format(*n));
                }
                TachyonValue::Object(obj) => {
                    b.write_char_fast(b'{');
                    let mut first = true;
                    let mut i = 0;
                    while i < obj.len {
                        let pair = unsafe { &*obj.ptr.add(i) };
                        i += 1;
                        if let TachyonValue::Undefined = pair.value {
                            continue;
                        }
                        if !first {
                            b.write_char_fast(b',');
                        }
                        first = false;
                        let key = pair.key.as_bytes();
                        b.write_char_fast(b'"');
                        let src = key.as_ptr();
                        let len = key.len();
                        let dst = b.buf.as_mut_ptr().add(b.pos);
                        tcopy!(len, b, dst, src);
                        b.write_char_fast(b'"');
                        b.write_char_fast(b':');
                        pair.value.encode::<N>(b, no_escape);
                    }
                    b.write_char_fast(b'}');
                }
                TachyonValue::Array(items) => {
                    b.write_char_fast(b'[');
                    let mut first = true;
                    for item in items.iter() {
                        if matches!(item, TachyonValue::Undefined) {
                            continue;
                        }
                        if !first {
                            b.write_char_fast(b',');
                        }
                        first = false;
                        item.encode::<N>(b, no_escape);
                    }
                    b.write_char_fast(b']');
                }
                TachyonValue::True => b.write_str("true"),
                TachyonValue::False => b.write_str("false"),
                TachyonValue::Null => b.write_str("null"),
                TachyonValue::Undefined => b.error = true,
            }
        }
    }

    macro_rules! tachyon_object_noescape {
        ($($key:literal => $val:literal),* $(,)?) => {{
            const COUNT: usize = <[()]>::len(&[$(tachyon_object_noescape!(@count $key)),*]);
            static mut STORAGE: [TachyonPair; COUNT] = [
                $(
                    TachyonPair {
                        key: $key,
                        value: TachyonValue::String($val),
                    }
                ),*
            ];
            TachyonValue::Object(TachyonObject {
                ptr: unsafe { STORAGE.as_ptr() },
                len: COUNT,
            })
        }};
        (@count $x:expr) => { () };
    }

    /// The way TachyonConcept called it.
    #[inline(always)]
    pub fn message(json_buf: &mut TachyonBuffer<100>) {
        unsafe { tachyon_object_noescape! {"message" => "Hello, World!"}.encode(json_buf, true) };
    }
}
