// A benchmark is only a proof if everybody writes the same thing. This
// checks every contender in contenders.rs against tachyon_json.

use tachyon_json_race::*;

fn same_bytes<T: tachyon_json::Encode>(data: &T, contenders: Vec<Contender<T>>) {
    let mut expected = Vec::new();
    tachyon(data, &mut expected);
    for (who, f) in contenders {
        let mut out = Vec::new();
        f(data, &mut out);
        assert_eq!(
            String::from_utf8_lossy(&out),
            String::from_utf8_lossy(&expected),
            "{who}"
        );
    }
}

#[test]
fn techempower() {
    same_bytes(&message(), message_contenders());
    same_bytes(&worlds(), worlds_contenders());
}

#[test]
fn api_object() {
    same_bytes(&user(), user_contenders());
}

#[test]
fn strings() {
    same_bytes(&clean_text(), text_contenders());
    same_bytes(&escaped_text(), text_contenders());
}

#[test]
fn integers_and_floats() {
    same_bytes(&integers(), integer_contenders());
    // Shortest round trip is not unique in how it is spelled (1e21 or
    // 1e+21), so floats only have to read back as the very same numbers.
    // Read back with str::parse, which is exact; serde_json's default
    // parser is not, and would blame the writer for its own rounding.
    let expected = floats();
    for (who, f) in float_contenders() {
        let mut out = Vec::new();
        f(&expected, &mut out);
        let text = std::str::from_utf8(&out).unwrap();
        let back: Vec<f64> = text
            .trim_matches(['[', ']'])
            .split(',')
            .map(|x| x.parse().unwrap())
            .collect();
        assert_eq!(back, expected, "{who}");
    }
}
