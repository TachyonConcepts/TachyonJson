# Contributing

Short version: make it faster without making it wrong.

## Making it faster

1. Run `cargo bench --bench speed` on main and keep the numbers.
2. Change things.
3. Run `cargo test`. The tests hold every string, number and shape up
   against serde_json byte for byte, put a special character at every
   position of strings up to 140 bytes long, and squeeze every write into a
   `TachyonBuffer` with every possible amount of room left. An escape that is
   one byte off will not go unnoticed.
4. Run `cargo bench --bench speed` again. Put both sets of numbers in the PR,
   with your CPU.

Criterion is noisy on laptops and in VMs. Anything under about 3% is weather.

## About `unsafe`

Speed comes first here, so `unsafe` is welcome where it buys some: unchecked
writes into room reserved in advance, unaligned loads, SIMD. It is not
welcome where safe code compiles to the same thing. Every `unsafe` block
says in a `SAFETY:` comment why it holds, and CI runs the tests under Miri
on the SSE2 and AVX2 paths and on a big-endian target.

## Adding a contender

Found a crate that writes JSON faster? The race lives in `race/`, a crate
of its own. Add a function for the newcomer to `race/contenders.rs` and put
it in the lists there. `cargo test` then checks that it writes the same
bytes as everybody else, and `cargo bench` races it. If it wins, it goes
into the README table and I have homework.

## Before sending a PR

```sh
cargo fmt
cargo clippy --workspace --all-targets -- -D warnings
cargo test
```

CI runs these on Linux (x86_64 and ARM), macOS and Windows, runs the
library's tests on 32-bit Linux, under Miri and with Rust 1.85, builds for
wasm, and checks the public API against the last release for breaking
changes.

## License

Unless you say otherwise, anything you contribute is licensed as
MIT OR Apache-2.0, like the rest of the crate.
