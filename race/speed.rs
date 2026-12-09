// cargo bench
//
// tachyon_json against the crates people use for the same job. Everybody
// serializes the same structs into a reused Vec. same_bytes.rs checks that
// they all write the same JSON.
//
// Think something is faster? Add it to contenders.rs and send a PR.

use std::hint::black_box;
use std::time::Duration;

use criterion::{Criterion, criterion_group, criterion_main};
use lake::Lake;
use tachyon_json::{Encode, TachyonBuffer, json};
use tachyon_json_race::*;

fn group<T: Encode>(c: &mut Criterion, name: &str, data: T, contenders: Vec<Contender<T>>) {
    let mut g = c.benchmark_group(name);
    let mut out = Vec::with_capacity(1 << 16);
    for (who, f) in contenders {
        if who.contains("Brook") {
            // A lake that lives as long as the worker, emptied for every
            // response, the way a server keeps it. Nothing is copied out.
            let mut lake = Lake::new(1 << 16);
            g.bench_function(who, |b| {
                b.iter(|| {
                    lake.reset();
                    let mut out = lake.brook::<u8>();
                    black_box(&data).encode(&mut out).unwrap();
                    black_box(out.finish());
                })
            });
            continue;
        }
        if who.contains("Droplet") {
            let mut lake = Lake::new(1 << 16);
            g.bench_function(who, |b| {
                b.iter(|| {
                    lake.reset();
                    let mut d = lake.droplet();
                    black_box(&data).encode(&mut d).unwrap();
                    black_box(d.finish());
                })
            });
            continue;
        }
        g.bench_function(who, |b| {
            b.iter(|| {
                out.clear();
                f(black_box(&data), &mut out);
                black_box(&out);
            })
        });
    }
    g.finish();
}

fn techempower(c: &mut Criterion) {
    // The two stack buffers live as long as the worker, the way a server
    // keeps them, instead of being made and copied out on every call.
    let mut contenders = message_contenders();
    contenders.retain(|(who, _)| !who.contains("TachyonBuffer") && !who.contains("1.0"));
    contenders.push(("copy of the answer, for scale", copy_of_the_answer));
    group(c, "TechEmpower /json", message(), contenders);
    let mut g = c.benchmark_group("TechEmpower /json");
    let m = message();
    g.bench_function("tachyon_json, TachyonBuffer", |b| {
        let mut buf = TachyonBuffer::<64>::new();
        b.iter(|| {
            buf.clear();
            json!(buf, {"message": black_box(&m).message}).unwrap();
            black_box(&buf);
        })
    });
    g.bench_function("tachyon_json 1.0", |b| {
        let mut buf = v1::TachyonBuffer::<100>::default();
        b.iter(|| {
            buf.reset_pos();
            v1::message(&mut buf);
            black_box(&buf);
        })
    });
    g.finish();
    group(
        c,
        "TechEmpower /queries, 20 rows",
        worlds(),
        worlds_contenders(),
    );
}

fn api(c: &mut Criterion) {
    group(c, "API object", user(), user_contenders());
}

fn strings(c: &mut Criterion) {
    group(
        c,
        "1 KiB string, nothing to escape",
        clean_text(),
        text_contenders(),
    );
    group(
        c,
        "1 KiB string, quotes and newlines",
        escaped_text(),
        text_contenders(),
    );
}

fn numbers(c: &mut Criterion) {
    group(c, "256 integers", integers(), integer_contenders());
    group(c, "256 floats", floats(), float_contenders());
}

criterion_group! {
    name = benches;
    config = Criterion::default()
        .warm_up_time(Duration::from_secs(1))
        .measurement_time(Duration::from_secs(3));
    targets = techempower, api, strings, numbers
}
criterion_main!(benches);
