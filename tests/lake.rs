// JSON straight into a lake: droplets and brooks have to take the whole
// value or nothing of it, the same as a TachyonBuffer, wherever they are in
// the lake.

#![cfg(feature = "lake")]

use core::mem::MaybeUninit;

use lake::{Brook, Droplet, Full, Lake, LakeView, Sea};
use tachyon_json::{Encode, NoEscape, RawJson, Sink, json};

fn serde<T: serde::Serialize + ?Sized>(v: &T) -> Vec<u8> {
    serde_json::to_vec(v).unwrap()
}

/// Runs the same write into a droplet and into a brook.
macro_rules! check {
    ($expected:expr, |$d:ident| $write:expr) => {{
        let expected: &str = $expected;
        check_droplet(expected, |$d| $write);
        check_brook(expected, |$d| $write);
    }};
}

/// Writes with every amount of room from none to plenty, into a view of
/// 256 bytes with the rest filled with dots. Too little must give `Full`
/// and leave the dots alone; enough must give `expected`.
fn check_brook(expected: &str, write: impl Fn(&mut Brook<'_, u8>) -> Result<(), Full>) {
    for room in 0..=expected.len() + 8 {
        let mut buf = [MaybeUninit::uninit(); 256];
        let view = LakeView::new(&mut buf);
        let mut out = view.brook::<u8>();
        out.extend_from_slice(".".repeat(256 - room).as_bytes());
        let before = out.len();
        match write(&mut out) {
            Ok(()) => {
                assert!(
                    room >= expected.len(),
                    "{room} bytes are too few for {expected:?}"
                );
                assert_eq!(&out[before..], expected.as_bytes());
            }
            Err(Full) => {
                assert!(room < expected.len(), "{expected:?} fits in {room} bytes");
                assert_eq!(out.len(), before, "a failed write left something behind");
                assert!(out.iter().all(|&b| b == b'.'));
                out.shrink_to_fit();
                assert_eq!(view.used(), before);
            }
        }
    }
}

fn check_droplet(expected: &str, write: impl Fn(&mut Droplet<'_>) -> Result<(), Full>) {
    for room in 0..=expected.len() + 8 {
        let mut buf = [MaybeUninit::uninit(); 256];
        let view = LakeView::new(&mut buf);
        let mut out = view.droplet();
        out.push_str(&".".repeat(256 - room));
        let before = out.len();
        match write(&mut out) {
            Ok(()) => {
                assert!(
                    room >= expected.len(),
                    "{room} bytes are too few for {expected:?}"
                );
                assert_eq!(&out.as_bytes()[before..], expected.as_bytes());
            }
            Err(Full) => {
                assert!(room < expected.len(), "{expected:?} fits in {room} bytes");
                assert_eq!(out.len(), before, "a failed write left something behind");
                assert!(out.as_bytes().iter().all(|&b| b == b'.'));
                assert_eq!(view.used(), before);
            }
        }
    }
}

#[test]
fn every_size() {
    check!(
        r#"{"message":"Hello, World!"}"#,
        |d| json!(d, {"message": "Hello, World!"})
    );
    let escaped = "a\"b\\c\nd\u{1}é😀".repeat(3);
    let expected = String::from_utf8(serde(&escaped)).unwrap();
    check!(&expected, |d| json!(d, escaped));
    let tags = ["x", "y\"z"];
    check!(
        r#"{"id":-12345678901,"half":2.5,"tags":["x","y\"z"],"ok":true,"raw":{"a":1},"id2":"ab"}"#,
        |d| json!(d, {
            "id": -12_345_678_901i64,
            "half": 2.5,
            "tags": tags,
            "ok": true,
            "raw": RawJson(r#"{"a":1}"#),
            "id2": NoEscape("ab"),
        })
    );
    for v in [0u128, 9, 12_345, u64::MAX as u128, u128::MAX] {
        check!(&v.to_string(), |d| json!(d, v));
    }
}

#[test]
fn a_brook_grows_in_place_and_gives_the_rest_back() {
    let worlds: Vec<World> = (1..=20)
        .map(|i| World {
            id: i,
            random_number: i * 37 % 10_000,
        })
        .collect();
    let mut lake = Lake::new(1 << 16);
    for _ in 0..3 {
        let mut out = lake.brook::<u8>();
        out.extend_from_slice(b"HTTP/1.1 200 OK\r\n\r\n");
        let first = out.as_ptr();
        json!(out, worlds).unwrap();
        // On top all the way: never moved.
        assert_eq!(out.as_ptr(), first);
        let response = out.finish();
        assert!(response.ends_with(br#"{"id":20,"randomNumber":740}]"#));
        let len = response.len();
        assert_eq!(lake.used(), len);
        lake.reset();
    }
}

#[test]
fn a_brook_in_a_sea_never_runs_out() {
    let n = if cfg!(miri) { 50 } else { 2000usize };
    let rows: Vec<String> = (0..n).map(|i| "\"q\"\n".repeat(i % 40)).collect();
    let mut sea = Sea::new();
    for _ in 0..2 {
        let mut out = sea.brook::<u8>();
        let marker = sea.alloc(1u8);
        json!(out, rows).unwrap();
        assert_eq!(&*out, serde(&rows));
        assert_eq!(*marker, 1);
        drop(out);
        sea.reset();
    }
}

#[test]
fn headers_and_body_in_one_droplet() {
    let mut lake = Lake::new(4096);
    for id in 0..3u32 {
        let mut out = lake.droplet();
        out.push_str("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n");
        json!(out, {"id": id, "message": "Hello, World!"}).unwrap();
        let response = out.finish();
        let body = format!(r#"{{"id":{id},"message":"Hello, World!"}}"#);
        assert!(response.ends_with(body.as_bytes()));
        assert!(response.starts_with(b"HTTP/1.1 200 OK"));
        lake.reset();
    }
}

#[test]
fn a_droplet_that_is_not_on_top_moves_up() {
    let lake = Lake::new(4096);
    let mut out = lake.droplet();
    json!(out, [1, 2]).unwrap();
    let marker = lake.alloc(0xA5u8);
    out.push(b',');
    json!(out, {"after": "the marker"}).unwrap();
    assert_eq!(out.as_bytes(), br#"[1,2],{"after":"the marker"}"#);
    assert_eq!(*marker, 0xA5);
}

#[test]
fn a_sea_never_runs_out() {
    // Far more than the sea's first chunk: the droplet moves on to new
    // ones on the way, in the middle of strings too.
    let n = if cfg!(miri) { 50 } else { 2000usize };
    let rows: Vec<String> = (0..n).map(|i| "\"q\"\n".repeat(i % 40)).collect();
    let mut sea = Sea::new();
    for _ in 0..2 {
        let mut out = sea.droplet();
        json!(out, rows).unwrap();
        assert_eq!(out.as_bytes(), serde(&rows));
        drop(out);
        sea.reset();
    }
}

struct World {
    id: i32,
    random_number: i32,
}

impl Encode for World {
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        json!(out, {"id": self.id, "randomNumber": self.random_number})
    }
}

#[test]
fn own_types_go_into_a_droplet_too() {
    let worlds: Vec<World> = (1..=20)
        .map(|i| World {
            id: i,
            random_number: i * 37 % 10_000,
        })
        .collect();
    let lake = Lake::new(4096);
    let mut out = lake.droplet();
    json!(out, worlds).unwrap();
    let text = core::str::from_utf8(out.as_bytes()).unwrap();
    assert!(text.starts_with(r#"[{"id":1,"randomNumber":37},{"id":2,"#));
    assert!(text.ends_with(r#"{"id":20,"randomNumber":740}]"#));
}

#[test]
fn a_full_lake_keeps_what_was_there() {
    let lake = Lake::new(64);
    let mut out = lake.droplet();
    json!(out, {"a": 1}).unwrap();
    let long = "x".repeat(100);
    assert_eq!(json!(out, {"b": long}), Err(Full));
    assert_eq!(out.as_bytes(), br#"{"a":1}"#);
    assert_eq!(lake.used(), 7);
}
