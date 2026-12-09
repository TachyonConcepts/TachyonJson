# Tachyon JSON

[![crates.io](https://img.shields.io/crates/v/tachyon_json.svg)](https://crates.io/crates/tachyon_json)
[![docs.rs](https://img.shields.io/docsrs/tachyon_json)](https://docs.rs/tachyon_json)
[![CI](https://github.com/TachyonConcepts/TachyonJson/actions/workflows/ci.yml/badge.svg)](https://github.com/TachyonConcepts/TachyonJson/actions/workflows/ci.yml)
[![Benchmarks](https://github.com/TachyonConcepts/TachyonJson/actions/workflows/bench.yml/badge.svg)](https://github.com/TachyonConcepts/TachyonJson/actions/workflows/bench.yml)
[![speed](https://img.shields.io/badge/speed-fastest_until_proven_otherwise-brightgreen)](#speed)
[![downloads](https://img.shields.io/crates/d/tachyon_json.svg)](https://crates.io/crates/tachyon_json)
[![MSRV](https://img.shields.io/badge/MSRV-1.85-blue)](#minimum-rust-version)
[![license](https://img.shields.io/badge/license-MIT_OR_Apache--2.0-blue)](#license)
[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/TachyonConcepts/TachyonJson/badge)](https://scorecard.dev/viewer/?uri=github.com/TachyonConcepts/TachyonJson)

**Tachyon JSON** writes JSON. Only writes, and as fast as I could make it.
It's not just fast — it *doesn't apologize for hurting nanoseconds*.

- Allocates nothing
- Copies nothing extra
- Escapes only what JSON says must be escaped
- Doesn't slow down
- Doesn't say sorry

```toml
[dependencies]
tachyon_json = "2"
```

```rust
use tachyon_json::{TachyonBuffer, json};

let mut buf = TachyonBuffer::<64>::new();
json!(buf, {"message": "Hello, World!"})?;
assert_eq!(buf.as_str(), r#"{"message":"Hello, World!"}"#);
```

## What's in it

**`json!`** writes JSON of a shape known at compile time, with any
expression as a value. The keys, braces, commas and colons are glued
together at compile time, so at run time only the values are left to write.

```rust
let mut out = Vec::new();
json!(out, {
    "id": user.id,
    "name": user.name,               // escaped
    "tags": ["admin", user.team],
    "manager": user.manager_id,      // Option: null when None
    "score": user.score * 100.0,
})?;
```

**`Encode`** is what values implement: `str` and `String`, every integer
type, `f32` and `f64` (NaN and infinity become `null`, like in serde_json),
`bool`, `Option`, slices, arrays, `Vec`, `HashMap` and `BTreeMap` with string
keys, and the usual pointers. Your own types implement it with one `json!`,
and then they go anywhere a value goes:

```rust
use tachyon_json::{Encode, Sink, json};

struct World {
    id: i32,
    random_number: i32,
}

impl Encode for World {
    fn encode<S: Sink>(&self, out: &mut S) -> Result<(), S::Error> {
        json!(out, {"id": self.id, "randomNumber": self.random_number})
    }
}

json!(out, rows)?; // [{"id":1,"randomNumber":4174},...]
```

**Where it goes.** A `Vec<u8>`, which grows as needed, or a
`TachyonBuffer<N>`: N bytes on the stack, nothing on the heap. A value that
does not fit in a `TachyonBuffer` returns `Err(Full)` and leaves the buffer
exactly as it was, so you can send what is there and go on. `to_vec` and
`to_string` are there for when you just want the JSON.

**Straight into a lake.** With the `lake` feature, JSON also goes into a
[lake](https://crates.io/crates/lake) `Brook<u8>`: bytes growing at the
top of a bump arena, with room taken ahead of time like a `Vec` and grown
in place, so nothing is ever copied. The HTTP headers and the JSON body
end up in one piece of memory, and the lake's next `reset` takes it all
back in one store. In a `Sea` it never runs out; in a lake or a view a
value that does not fit returns `Err(Full)` and leaves the brook as it
was.

```rust
let mut out = lake.brook::<u8>();
out.extend_from_slice(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n");
json!(out, {"message": "Hello, World!"})?;
socket.write_all(out.finish())?;
```

A lake `Droplet` takes JSON too, for when the rest of the response is
written with its `push_str` and `write_u64`. It keeps the lake's position
up to date after every write, so it is a little slower than a brook.

**Shapes only known at run time** go through `TachyonValue`: `Null`, `Bool`,
`Int`, `UInt`, `Float`, `String`, `Array`, `Object`, and `Undefined`, which
leaves its key out of an object.

**Skipping the escaping.** `NoEscape("text")` writes a string in quotes
without looking at it, `RawJson("{...}")` writes JSON you already have.
Both are for text you produced yourself. Never for user input.

## Speed

As far as I know, this is the fastest way in Rust to write JSON. It stays
the fastest until proven otherwise ;) Found something quicker? Add it to
[`race/contenders.rs`](race/contenders.rs) and send a PR.
It goes into the table, and I go looking for the next trick.

The proof is in the repository:

```sh
cargo test --test contenders   # everyone writes the same bytes
cargo bench                    # and here is how fast
```

Every crate serializes the same structs into a reused `Vec<u8>`, the
fastest way its API allows, and the test checks that they all write exactly
the same JSON, so nobody wins by doing less. The structs are the ones from
the [TechEmpower benchmarks](https://www.techempower.com/benchmarks/) and a
typical API object; the rest are strings and numbers on their own.

Measured with criterion on an i9-10900KF under Windows 10. Nanoseconds per
call, lower is better.

One machine proves little, so GitHub runs the same benchmark on its Linux
(x86_64 and ARM), macOS and Windows machines after every change to the code.
The tables are on the summary page of each
[Benchmarks run](https://github.com/TachyonConcepts/TachyonJson/actions/workflows/bench.yml).
Shared runners are noisy, so trust the order more than the digits.

**TechEmpower `/json`**: `{"message":"Hello, World!"}`

| | Windows |
|---|---:|
| **tachyon_json, NoEscape** | **4.2** |
| **tachyon_json, TachyonBuffer** | **4.2** |
| **tachyon_json** | **4.9** |
| **tachyon_json, lake Brook** | **5.8** |
| **tachyon_json, lake Droplet** | **6.0** |
| tachyon_json 1.0 | 9.0 |
| serde_json | 21.0 |
| sonic-rs | 30.0 |
| simd-json | 31.1 |
| nanoserde | 38.6 |
| json | 90.2 |
| miniserde | 322 |
| copy of the answer, for scale | 1.7 |

**TechEmpower `/queries`**: 20 rows of `{"id":…,"randomNumber":…}`

| | Windows |
|---|---:|
| **tachyon_json** | **112** |
| **tachyon_json, lake Brook** | **135** |
| **tachyon_json, lake Droplet** | **201** |
| serde_json | 632 |
| simd-json | 637 |
| sonic-rs | 916 |
| nanoserde | 2,206 |
| json | 2,416 |
| miniserde | 2,865 |

**An API object**: a user with a nested address, a list of tags, an `Option`, a float and a bool

| | Windows |
|---|---:|
| **tachyon_json** | **62.4** |
| serde_json | 188 |
| simd-json | 253 |
| sonic-rs | 285 |
| nanoserde | 473 |
| json | 590 |
| miniserde | 925 |

**A 1 KiB string with nothing to escape**

| | Windows |
|---|---:|
| **tachyon_json** | **24.1** |
| simd-json | 39.9 |
| sonic-rs | 51.0 |
| serde_json | 409 |
| json | 469 |
| miniserde | 681 |
| nanoserde | 1,585 |

**A 1 KiB string with quotes and newlines**, six escapes in every 36 bytes

| | Windows |
|---|---:|
| **tachyon_json** | **408** |
| serde_json | 738 |
| sonic-rs | 810 |
| simd-json | 833 |
| json | 1,102 |
| nanoserde | 1,453 |
| miniserde | 1,670 |

**256 integers**, `u64`, every length from 1 to 20 digits

| | Windows |
|---|---:|
| **tachyon_json** | **1,036** |
| serde_json | 1,626 |
| simd-json | 1,639 |
| sonic-rs | 1,688 |
| json | 3,035 |
| miniserde | 5,618 |
| nanoserde | 16,367 |

**256 floats** like `-123.456`

| | Windows |
|---|---:|
| **tachyon_json** | **4,248** |
| sonic-rs | 4,777 |
| serde_json | 5,121 |
| simd-json | 7,439 |
| miniserde | 9,853 |
| json | 12,892 |
| nanoserde | 47,997 |

In the first table, `NoEscape` is for when you know the message needs no
escaping, and `TachyonBuffer` writes into a stack buffer the worker keeps
instead of a `Vec`. The floor is copying the 27 finished bytes into the
`Vec`. tachyon_json is about three nanoseconds above it: that is what
checking the one string and putting it between the two constant pieces
costs.

The lake rows write into a lake the worker keeps and empties for every
response, which is what a server with a lake does: the round includes the
`reset` and the `finish`. A brook writes the way a `Vec` does, with one
comparison per piece, and comes out about a fifth slower than the reused
`Vec`, which keeps its room between responses and has no lake to share
it with. A droplet keeps the lake's position up to date after every
piece, so it falls behind on bigger answers.

sonic-rs and simd-json are SIMD parsers first. For writing they go through
serde like serde_json does, and on small objects they come out slower than
serde_json itself. On long strings their SIMD shows, and simd-json picks
AVX2 at run time too, so that table is the honest fight.

## How

**Compile-time templates.** `json!` is a macro that walks the JSON shape
and turns every run of constant text into one `const` byte array: for
`{"id": a, "randomNumber": b}` that is `{"id":` and `,"randomNumber":`, keys
already escaped. At run time each piece is one fixed-size copy, which the
compiler turns into one or two stores.

**Strings.** One reservation for the whole string up front, then the bytes
are copied 16 to 64 at a time and checked on the way: SSE2 on every x86_64,
AVX2 where the CPU has it (asked once, cached), NEON on ARM, and eight bytes
at a time in a `u64` everywhere else. A string with nothing to escape, which
is nearly all of them, is a copy and a comparison per block. Short strings
never reach the loop: up to 16 bytes are two overlapping loads and stores.
One trick saves a comparison per block: control characters and `"` are
exactly the bytes for which `(b ^ 2) <= 0x20`, so together with `\` that is
two comparisons instead of three.

When there is something to escape, the escapes come from a table of 128
`u64`s, each holding the escape sequence and its length, written with one
store. Blocks with several escapes walk the bits of the comparison mask
instead of going byte by byte.

**Integers.** Two digits at a time from a table of pairs, the same one as
in NanoClock, because a table load is cheaper than the division it
replaces. The digits are counted first, put together in a register and
stored in one go, straight into place. Unlike itoa there is no temporary
buffer and no copy afterwards.

**Floats.** [zmij](https://crates.io/crates/zmij), the same as in
serde_json, so the digits are the same too. It is the fastest shortest
round-trip formatter I know of.

**One code path for every buffer.** `Vec`, `TachyonBuffer` and the lake's
brooks and droplets implement the same sealed `Sink` trait: reserve room,
write through a raw pointer, move the cursor. The macro and every `Encode`
are generic over it, so they all get the same machine code, minus the
growing.

### About `unsafe`

Speed comes first in the Tachyon projects, so the `unsafe` stays wherever
it buys some: writes into room reserved in advance without checking it
again, unaligned loads and stores, SIMD intrinsics. Where safe code compiles
to the same thing, it is safe code. Every `unsafe` block says why it holds,
and CI runs the tests under Miri on the SSE2 and AVX2 paths and on a
big-endian machine.

None of it leaks out: there is no `unsafe` in the public API.

### What was wrong with 1.0

1.0 was written in a hurry and it showed. Some writes into the
`TachyonBuffer` checked the room left and some did not, so a value that did
not fit went past the end of the buffer. Keys were never escaped. NaN came
out as `NaN`, which is not JSON. Every number was an `f64`. And it was built
with `target-cpu=native`, so the speed in its README was the speed on my CPU
and nobody else's.

2.0 is twice as fast anyway. The whole list, and how to move over, is in
the [changelog](CHANGELOG.md).

## Features

- `lake`: `Sink` for a [lake](https://crates.io/crates/lake) `Brook<u8>`
  and `Droplet`. Off by default; without it the crate depends on nothing
  but zmij.

## Minimum Rust version

1.85 (edition 2024). CI builds and tests the library with it. The race in
`race/` brings along the other crates, and some of them want newer Rust.

## License

MIT or Apache-2.0, at your option.
