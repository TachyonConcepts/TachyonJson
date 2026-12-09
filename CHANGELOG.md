# Changelog

## 2.1.0

- `lake` feature: `Sink` for a [lake](https://crates.io/crates/lake)
  `Brook<u8>` and `Droplet`, so `json!` writes straight into a lake, a view
  or a sea. A brook takes room ahead of time like a `Vec` and grows in
  place at the top of the lake, so the headers and the body of a response
  end up in one piece of memory with nothing copied, and the lake's next
  `reset` takes it all back. A response takes about a fifth longer than
  one written into a reused `Vec`. A value that does not fit returns
  `Err(lake::Full)` and leaves the brook as it was, the same as a
  `TachyonBuffer`.

## 2.0.0

Rewritten from scratch; the API is different.

- `json!` writes JSON of a shape known at compile time. Keys, braces,
  commas and colons are glued together at compile time, so at run time only
  the values are left to write. Nested objects and arrays, any expression as
  a value, trailing commas.
- `Encode` for strings, every integer type, floats, `bool`, `Option`,
  slices, arrays, `Vec`, maps with string keys and smart pointers. Your own
  types implement it with one `json!`.
- Output goes into a `Vec<u8>` or a `TachyonBuffer<N>` on the stack. Both go
  through the same code.
- About 2x faster than 1.0 on TechEmpower's `/json`, and 4x faster than
  serde_json. Strings are checked with SSE2, AVX2 or NEON while they are
  copied, integers are written straight into place, floats go through zmij.
- The output is byte for byte what serde_json writes, and the tests check
  that on millions of values.
- Nothing in the public API is `unsafe`. The `unsafe` inside is the kind
  that buys speed, and Miri checks it in CI.
- MSRV is 1.85.

Fixed, from 1.0:

- A value that did not fit wrote past the end of the `TachyonBuffer`. Some
  writes checked the room left, some did not. Now a write that does not fit
  returns `Err(Full)` and leaves the buffer as it was.
- After the first overflow the buffer stayed broken until it was dropped,
  and nothing said so.
- Object keys were not escaped.
- NaN and infinity came out as `NaN` and `inf`, which is not JSON. They are
  `null` now, like in serde_json.
- All numbers were `f64`, so integers above 2^53 lost digits.
- `tachyon_object_noescape!` was built on a `static mut` and took literals
  only.
- `FastStr::as_str` was a safe function that read any length it was asked
  to. It is gone.
- `.cargo/config.toml` built with `target-cpu=native`, so the speed in the
  old README was the speed on my CPU. The library now picks SIMD at run time,
  and the benchmarks are built the way you would build them.

Moving from 1.0:

| 1.0 | 2.0 |
|---|---|
| `tachyon_object!`, `tachyon_object_noescape!` + `unsafe { v.encode(&mut buf, no_escape) }` | `json!(buf, {...})?` |
| `no_escape: true` for the whole value | `NoEscape(s)` for one string, `RawJson(s)` for ready JSON |
| `TachyonValue::Number(f64)` | `Int(i64)`, `UInt(u64)`, `Float(f64)` |
| `TachyonValue::True`, `False` | `TachyonValue::Bool(bool)` |
| `TachyonValue::Object(TachyonObject { ptr, len })` | `TachyonValue::Object(&[TachyonPair])` |
| `buf.reset_pos()` | `buf.clear()` |
| `unsafe { buf.as_slice() }`, `unsafe { buf.as_str() }` | `buf.as_bytes()`, `buf.as_str()` |
| `unsafe { buf.write_str(s) }` | `buf.push_str(s)?` |
| `FastStr` | gone |

## 1.0.1

`TachyonBuffer` is `Clone`, `Copy` and `Debug`.

## 1.0.0

First release.
