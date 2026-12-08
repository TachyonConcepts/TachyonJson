// A TachyonBuffer has to either take the whole value or nothing of it, at
// every size. Version 1 wrote past its end here.

use tachyon_json::{Full, NoEscape, RawJson, TachyonBuffer, json};

const CAP: usize = 256;

/// A buffer with exactly `room` bytes left: the rest is filled with dots.
fn with_room(room: usize) -> TachyonBuffer<CAP> {
    let mut buf = TachyonBuffer::new();
    buf.push_str(&".".repeat(CAP - room)).unwrap();
    buf
}

/// Writes with every amount of room from none to plenty. Too little must
/// give `Full` and leave the dots untouched; enough must give `expected`.
fn check(expected: &str, write: impl Fn(&mut TachyonBuffer<CAP>) -> Result<(), Full>) {
    for room in 0..=expected.len() + 8 {
        let mut buf = with_room(room);
        let before = buf.as_str().to_owned();
        match write(&mut buf) {
            Ok(()) => {
                assert!(
                    room >= expected.len(),
                    "{room} bytes are too few for {expected:?}"
                );
                assert_eq!(&buf.as_str()[before.len()..], expected);
            }
            Err(Full) => {
                assert!(room < expected.len(), "{expected:?} fits in {room} bytes");
                assert_eq!(buf.as_str(), before, "a failed write left something behind");
            }
        }
    }
}

#[test]
fn every_size_plain() {
    check(
        r#"{"message":"Hello, World!"}"#,
        |b| json!(b, {"message": "Hello, World!"}),
    );
}

#[test]
fn every_size_escapes() {
    // Escapes grow the string as it is written, so this is the tricky one.
    let s = "a\"b\\c\nd\u{1}e\u{1f}fghijklmnopqrstuvwxyz\"\"\"";
    let expected = serde_json::to_string(&s).unwrap();
    check(&expected, |b| json!(b, s));
}

#[test]
fn every_size_dense_escapes() {
    // Long enough for whole 16-byte blocks with several escapes in each,
    // and a control character for the six-byte form.
    let s = "say \"hi\"\n\tto \\ everyone\u{1} in \"the\" room\r\n".repeat(3);
    let expected = serde_json::to_string(&s).unwrap();
    assert!(expected.len() < CAP);
    check(&expected, |b| json!(b, s));
}

#[test]
fn every_size_mixed() {
    let tags = ["x", "y\"z"];
    let expected =
        r#"{"id":-12345678901,"half":2.5,"tags":["x","y\"z"],"ok":true,"raw":{"a":1},"id2":"ab"}"#;
    check(expected, |b| {
        json!(b, {
            "id": -12_345_678_901i64,
            "half": 2.5,
            "tags": tags,
            "ok": true,
            "raw": RawJson(r#"{"a":1}"#),
            "id2": NoEscape("ab"),
        })
    });
}

#[test]
fn every_size_numbers() {
    for v in [0u128, 9, 10, 12_345, u64::MAX as u128, u128::MAX] {
        check(&v.to_string(), |b| json!(b, v));
        let v = -(v.min(i128::MAX as u128) as i128);
        check(&v.to_string(), |b| json!(b, v));
    }
}

#[test]
fn full_and_back() {
    let mut buf = TachyonBuffer::<8>::new();
    assert_eq!(json!(buf, "1234567"), Err(Full));
    assert!(buf.is_empty());
    json!(buf, "123456").unwrap();
    assert_eq!(buf.as_str(), "\"123456\"");
    assert_eq!(buf.remaining(), 0);
    buf.clear();
    json!(buf, [1, 2, 3]).unwrap();
    assert_eq!(buf.as_bytes(), b"[1,2,3]");
}

#[test]
fn vec_grows_in_the_middle_of_a_string() {
    // An empty Vec, so every escape on the way has to reallocate.
    for len in [1, 7, 8, 9, 100, 5000] {
        let s = "\"".repeat(len);
        let mut out = Vec::new();
        json!(out, s).unwrap();
        assert_eq!(out, serde_json::to_vec(&s).unwrap());
    }
}

#[test]
fn display_and_debug() {
    let mut buf = TachyonBuffer::<16>::default();
    json!(buf, {"a": 1}).unwrap();
    assert_eq!(buf.to_string(), r#"{"a":1}"#);
    assert_eq!(format!("{buf:?}"), r#"TachyonBuffer<16>("{\"a\":1}")"#);
}
