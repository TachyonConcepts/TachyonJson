// serde_json is the reference: whatever it writes, we write, byte for byte.

use tachyon_json::{Encode, TachyonPair, TachyonValue as V, json, to_string};

fn serde<T: serde::Serialize + ?Sized>(v: &T) -> String {
    serde_json::to_string(v).unwrap()
}

// xorshift, so the tests need no extra crate and run the same every time.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

// Miri runs these too, a thousand times slower, so it gets a sample.
fn times(n: usize) -> usize {
    if cfg!(miri) { (n / 2000).max(50) } else { n }
}

// Characters from every class that matters: plain, escaped with a short
// form, escaped as \u00XX, the last ASCII, multi-byte UTF-8.
const ALPHABET: &[char] = &[
    'a', 'Z', ' ', '~', '"', '\\', '/', '\n', '\r', '\t', '\u{8}', '\u{c}', '\0', '\u{1}',
    '\u{1f}', '\u{7f}', 'é', 'ж', '€', '😀',
];

#[test]
fn every_byte_alone() {
    for c in 0..=0x7fu8 {
        let s = (c as char).to_string();
        assert_eq!(to_string(&s), serde(&s), "byte {c:#x}");
    }
}

#[test]
fn one_special_at_every_position() {
    // Lengths across the 4-, 8-, 16-, 32- and 64-byte paths, the special
    // byte at every index, so every chunk boundary and the overlapping tail
    // get hit.
    let lens: Vec<usize> = if cfg!(miri) {
        vec![1, 3, 4, 5, 8, 9, 16, 17, 31, 32, 33, 63, 64, 65, 97, 129]
    } else {
        (1..140).collect()
    };
    let specials: &[char] = if cfg!(miri) {
        &['"', '\u{1}']
    } else {
        &['"', '\\', '\n', '\u{1}', '\u{1f}']
    };
    for len in lens {
        for at in 0..len {
            for &special in specials {
                let s: String = (0..len)
                    .map(|i| if i == at { special } else { 'x' })
                    .collect();
                assert_eq!(to_string(&s), serde(&s), "{s:?}");
            }
        }
    }
}

#[test]
fn random_strings() {
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    for _ in 0..times(200_000) {
        let len = (rng.next() % 70) as usize;
        let dense = rng.next() % 4 == 0;
        let s: String = (0..len)
            .map(|_| {
                let r = rng.next() as usize;
                if dense || r % 8 == 0 {
                    ALPHABET[r / 8 % ALPHABET.len()]
                } else {
                    (b'a' + (r / 8 % 26) as u8) as char
                }
            })
            .collect();
        assert_eq!(to_string(&s), serde(&s), "{s:?}");
    }
}

#[test]
fn long_strings() {
    let mut rng = Rng(7);
    let lens: &[usize] = if cfg!(miri) {
        &[100, 1000]
    } else {
        &[100, 1000, 10_000]
    };
    for &len in lens {
        for density in [0, 1, 10, 100] {
            let s: String = (0..len)
                .map(|_| {
                    let r = rng.next() as usize;
                    if density > 0 && r % 100 < density {
                        ALPHABET[r / 100 % ALPHABET.len()]
                    } else {
                        'q'
                    }
                })
                .collect();
            assert_eq!(to_string(&s), serde(&s));
        }
    }
}

fn integer_edges() -> Vec<u128> {
    let mut v = vec![0, 1];
    let mut p: u128 = 1;
    for _ in 0..39 {
        v.extend([p.saturating_sub(1), p, p + 1]);
        p = p.saturating_mul(10);
    }
    v.extend([
        u8::MAX as u128,
        u16::MAX as u128,
        u32::MAX as u128,
        u64::MAX as u128,
        u128::MAX,
    ]);
    v
}

#[test]
fn integers() {
    for e in integer_edges() {
        macro_rules! check {
            ($($t:ty),*) => {$(
                let v = e as $t;
                assert_eq!(to_string(&v), serde(&v), "{} {}", stringify!($t), v);
                let v = (e as $t).wrapping_neg();
                assert_eq!(to_string(&v), serde(&v), "{} {}", stringify!($t), v);
            )*};
        }
        check!(
            u8, u16, u32, u64, usize, u128, i8, i16, i32, i64, isize, i128
        );
    }
    let mut rng = Rng(99);
    for _ in 0..times(1_000_000) {
        // Random magnitudes, not just random bits, which are almost always huge.
        let v = rng.next() >> (rng.next() % 64);
        assert_eq!(to_string(&v), serde(&v));
        let v = v as i64;
        assert_eq!(to_string(&v), serde(&v));
    }
}

#[test]
fn floats() {
    let mut rng = Rng(42);
    for _ in 0..times(1_000_000) {
        let v = f64::from_bits(rng.next());
        assert_eq!(to_string(&v), serde(&v), "{v:e}");
        let v = f32::from_bits(rng.next() as u32);
        assert_eq!(to_string(&v), serde(&v), "{v:e}");
    }
    for v in [
        0.0,
        -0.0,
        1.0,
        0.1,
        1e21,
        1e-7,
        f64::MIN_POSITIVE,
        f64::MAX,
        f64::EPSILON,
    ] {
        assert_eq!(to_string(&v), serde(&v));
    }
}

#[test]
fn not_a_number_is_null() {
    for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(to_string(&v), "null");
        assert_eq!(to_string(&v), serde(&v));
    }
    assert_eq!(to_string(&f32::NAN), "null");
}

#[test]
fn containers() {
    let v: Vec<Option<&str>> = vec![Some("a\"b"), None, Some("")];
    assert_eq!(to_string(&v), serde(&v));
    let nested = vec![vec![1u8, 2], vec![], vec![3]];
    assert_eq!(to_string(&nested), serde(&nested));
    let empty: [i32; 0] = [];
    assert_eq!(to_string(&empty), serde(&empty));
    let mut map = std::collections::BTreeMap::new();
    map.insert("k\"ey", 1.5);
    map.insert("\u{1}", -2.0);
    assert_eq!(to_string(&map), serde(&map));
    assert_eq!(to_string(&'"'), serde(&'"'));
    assert_eq!(to_string(&true), serde(&true));
    assert_eq!(to_string(&()), serde(&()));
}

#[test]
fn macro_shapes() {
    let mut out = Vec::new();
    let name = "Grace \"Amazing\"\nHopper";
    let tags = ["navy", "cobol"];
    let none: Option<u8> = None;
    json!(out, {
        "say \"hi\"\t": 1,
        "name": name,
        "nested": {"a": [1, {"b": null}, []], "c": {}},
        "flags": [true, false, null],
        "tags": tags,
        "none": none,
        "expr": 2 + 3,
        "neg": -7i64,
    })
    .unwrap();
    let expected = serde_json::json!({
        "say \"hi\"\t": 1,
        "name": name,
        "nested": {"a": [1, {"b": null}, []], "c": {}},
        "flags": [true, false, null],
        "tags": tags,
        "none": none,
        "expr": 5,
        "neg": -7,
    });
    // serde_json's json! sorts the keys, so compare as values, then check
    // that ours kept the order it was given.
    let ours: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(ours, expected);
    assert!(out.starts_with(br#"{"say \"hi\"\t":1,"name":"Grace \"Amazing\"\nHopper","nested""#));
}

#[test]
fn macro_top_level_values() {
    let mut out = Vec::new();
    json!(out, [1, "two", [3]]).unwrap();
    assert_eq!(out, br#"[1,"two",[3]]"#);
    out.clear();
    json!(out, "just a string").unwrap();
    assert_eq!(out, br#""just a string""#);
    out.clear();
    json!(out, null).unwrap();
    json!(out, {}).unwrap();
    json!(out, []).unwrap();
    assert_eq!(out, b"null{}[]");
}

#[test]
fn macro_with_trailing_commas() {
    let mut out = Vec::new();
    json!(out, {"a": [1, 2,], "b": {"c": 3,},}).unwrap();
    assert_eq!(out, br#"{"a":[1,2],"b":{"c":3}}"#);
}

#[test]
fn values() {
    let items = [
        V::Int(-1),
        V::UInt(u64::MAX),
        V::Float(0.5),
        V::Null,
        V::Undefined,
    ];
    let pairs = [
        TachyonPair {
            key: "a\"",
            value: V::Array(&items),
        },
        TachyonPair {
            key: "gone",
            value: V::Undefined,
        },
        TachyonPair {
            key: "s",
            value: V::String("x\ny"),
        },
        TachyonPair {
            key: "b",
            value: V::Bool(false),
        },
        TachyonPair {
            key: "nan",
            value: V::Float(f64::NAN),
        },
    ];
    let expected =
        r#"{"a\"":[-1,18446744073709551615,0.5,null,null],"s":"x\ny","b":false,"nan":null}"#;
    assert_eq!(to_string(&V::Object(&pairs)), expected);
    assert_eq!(to_string(&V::Undefined), "null");
}

struct World {
    id: i32,
    random_number: i32,
}

impl Encode for World {
    fn encode<S: tachyon_json::Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        json!(out, {"id": self.id, "randomNumber": self.random_number})
    }
}

#[derive(serde::Serialize)]
struct SerdeWorld {
    id: i32,
    #[serde(rename = "randomNumber")]
    random_number: i32,
}

#[test]
fn own_types() {
    let mut rng = Rng(3);
    let rows: Vec<(i32, i32)> = (0..20)
        .map(|_| (rng.next() as i32, rng.next() as i32 % 10_001))
        .collect();
    let ours: Vec<World> = rows
        .iter()
        .map(|&(id, random_number)| World { id, random_number })
        .collect();
    let theirs: Vec<SerdeWorld> = rows
        .iter()
        .map(|&(id, random_number)| SerdeWorld { id, random_number })
        .collect();
    assert_eq!(to_string(&ours), serde(&theirs));
}
