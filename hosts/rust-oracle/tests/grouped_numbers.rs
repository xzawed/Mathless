//! `grouped(x, places)` — the VALUES, measured through a loaded module (`SPEC-grouped-numbers`).
//!
//! The reason lives here: `(n / 1000) as string + "," + (n % 1000) as string` answers `"1,5"`
//! for 1005 and `"-1,-234"` for -1234, both with status 0. Only a call can see that.
//!
//! `grouped` is specified as `fixed` plus separators, so `fixed` in the same module is the
//! reference, and where the separators go is computed here, from the text alone.
#![cfg(windows)]

use ml_oracle::{pe, Module};
use mlc::emit::emit_artifacts;

mod common;

const OUT_OF_RANGE: i32 = -2;
const INSUFFICIENT_BUFFER: i32 = -1;

type AmountFn = extern "C" fn(f64, i32, *mut u8, i32, *mut i32) -> i32;

fn build(tag: &str, src: &str) -> (common::TempOut, Module) {
    let out = common::TempOut::new(&format!("grouped_{tag}"));
    let arts = emit_artifacts(src, "won", &out).expect("emit");
    let m = Module::load(arts.dll.to_str().unwrap()).expect("load won.dll");
    (out, m)
}

fn amount(m: &Module, name: &str) -> AmountFn {
    unsafe { std::mem::transmute(m.symbol(format!("mlx_{name}\0").as_bytes()).unwrap()) }
}

/// One call with `cap` usable bytes of a canary buffer. On success the text; on failure the
/// status, after checking that not one byte was written.
fn call(f: AmountFn, x: f64, places: i32, cap: i32) -> (i32, i32, String) {
    let mut buf = [0xAAu8; 96];
    let mut needed = -7i32;
    let status = f(x, places, buf.as_mut_ptr(), cap, &mut needed);
    let written = if status == 0 { needed as usize } else { 0 };
    assert!(
        buf[written..].iter().all(|&b| b == 0xAA),
        "{x} at {places}, cap {cap}: status {status}, wrote past byte {written}"
    );
    if status != 0 {
        return (status, needed, String::new());
    }
    assert_eq!(buf[written - 1], 0, "{x} at {places}: no NUL at the end");
    let text = std::str::from_utf8(&buf[..written - 1]).unwrap().to_owned();
    assert!(!text.contains('\0'), "{x} at {places}: NUL inside {text:?}");
    (status, needed, text)
}

fn text(f: AmountFn, x: f64, places: i32) -> String {
    let (status, needed, text) = call(f, x, places, 96);
    assert_eq!(status, 0, "{x} at {places} places");
    assert_eq!(
        needed as usize,
        text.len() + 1,
        "{x}: needed counts the NUL"
    );
    text
}

const BOTH: &str = "export fn grp(x: f64, places: i32) -> string! { return grouped(x, places) }\n\
                    export fn fix(x: f64, places: i32) -> string! { return fixed(x, places) }";

/// **Acceptance A** — the table in `SPEC-grouped-numbers` 2.1, and the rows of 0.1 that the
/// obvious hand-written version gets wrong.
#[test]
fn the_table_in_the_spec() {
    let (_out, m) = build("table", BOTH);
    let f = amount(&m, "grp");
    for (x, places, want) in [
        (999.0, 0, "999"),
        (1005.0, 0, "1,005"),
        (1234.0, 0, "1,234"),
        (-1234.0, 0, "-1,234"),
        (1234567.0, 0, "1,234,567"),
        (999.5, 0, "1,000"),
        (-999.995, 2, "-1,000.00"),
        (1234567.891, 2, "1,234,567.89"),
        (1005.05, 2, "1,005.05"),
        (-0.004, 2, "0.00"),
        (0.0, 0, "0"),
        (f64::from(i32::MIN), 0, "-2,147,483,648"),
        (f64::from(i32::MAX), 0, "2,147,483,647"),
    ] {
        assert_eq!(text(f, x, places), want, "{x} at {places} places");
    }
}

/// `text` with a separator before every third digit counted from the units, sign and fraction
/// left alone.
fn separated(text: &str) -> String {
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text),
    };
    let whole = rest.split('.').next().unwrap();
    let mut out = String::from(sign);
    for (i, c) in rest.chars().enumerate() {
        if i > 0 && i < whole.len() && (whole.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// **Acceptance B** — every power of ten and its neighbours, both signs, and 20,000 seeded
/// values across the magnitudes: `grouped` is `fixed` with the separators this test places.
#[test]
fn grouped_is_fixed_with_separators() {
    let (_out, m) = build("fixed", BOTH);
    let (grp, fix) = (amount(&m, "grp"), amount(&m, "fix"));

    let mut inputs: Vec<(f64, i32)> = Vec::new();
    for places in [0, 2, 9] {
        let top = 18 - places;
        for k in 0..=top {
            let p = 10f64.powi(k);
            for x in [p - 1.0, p - 0.5, p - 0.004, p, p + 1.0, p * 5.0] {
                inputs.extend([(x, places), (-x, places)]);
            }
        }
    }
    let mut state: u64 = 0x4D41_5448_4C45_5353;
    for _ in 0..20_000 {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let places = ((state >> 60) % 10) as i32;
        let magnitude = 10f64.powi(((state >> 50) % 18) as i32 - places);
        let unit = ((state >> 11) & 0xFFFF_FFFF) as f64 / 4_294_967_296.0;
        inputs.push(((unit * 2.0 - 1.0) * magnitude, places));
    }

    let (mut answered, mut with_separator) = (0, 0);
    for &(x, places) in &inputs {
        let (status, _, plain) = call(fix, x, places, 96);
        let (grouped_status, needed, grouped) = call(grp, x, places, 96);
        assert_eq!(grouped_status, status, "{x} at {places} places");
        if status != 0 {
            continue;
        }
        assert_eq!(grouped, separated(&plain), "{x} at {places} places");
        assert_eq!(needed as usize, grouped.len() + 1, "{x}: needed");
        answered += 1;
        with_separator += usize::from(grouped.contains(','));
    }
    // The comparison is worth something only if most of it compared text with separators.
    assert!(
        answered > 20_000 && with_separator > 8_000,
        "{answered} answers, {with_separator} with a separator, of {}",
        inputs.len()
    );
}

/// **Acceptance C** — the size is exact, including the separator that only rounding creates.
#[test]
fn a_buffer_one_byte_short_is_refused_with_the_exact_size() {
    let (_out, m) = build("size", BOTH);
    let f = amount(&m, "grp");
    for (x, places, want) in [
        (999.5, 0, "1,000"),
        (999.4, 0, "999"),
        (-999_999.995, 2, "-1,000,000.00"),
        (1234567.0, 0, "1,234,567"),
    ] {
        let size = want.len() as i32 + 1;
        let mut needed = -7i32;
        let status = f(x, places, core::ptr::null_mut(), 0, &mut needed);
        assert_eq!((status, needed), (INSUFFICIENT_BUFFER, size), "probe {x}");
        for cap in 1..size {
            let (status, needed, _) = call(f, x, places, cap);
            assert_eq!((status, needed), (INSUFFICIENT_BUFFER, size), "{x}, {cap}");
        }
        let (status, _, text) = call(f, x, places, size);
        assert_eq!((status, text.as_str()), (0, want), "exactly enough for {x}");
    }
}

/// **Acceptance D** — a value with no such text is `-2` and leaves everything alone (D17).
#[test]
fn a_value_that_cannot_be_written_is_a_status() {
    let (out, m) = build("status", BOTH);
    let f = amount(&m, "grp");
    for (x, places) in [
        (f64::NAN, 0),
        (f64::INFINITY, 0),
        (f64::NEG_INFINITY, 2),
        (9_223_372_036_854_775_808.0, 0),
        (-9_223_372_036_854_775_808.0, 0),
        (1e300, 2),
        (1.0, -1),
        (1.0, 10),
        (1.0, i32::MAX),
    ] {
        let (status, needed, _) = call(f, x, places, 96);
        assert_eq!((status, needed), (OUT_OF_RANGE, -7), "{x} at {places}");
    }
    // The largest value that still fits: 19 digits, six separators, in both signs.
    assert_eq!(
        text(f, 9_223_372_036_854_774_784.0, 0),
        "9,223,372,036,854,774,784"
    );
    assert_eq!(
        text(f, -9_223_372_036_854_774_784.0, 0),
        "-9,223,372,036,854,774,784"
    );

    // The bindings give the status its name when grouping is the only thing that can fail.
    let arts = emit_artifacts(
        "export fn grp(x: f64) -> string! { return grouped(x, 0) }",
        "alone",
        &out,
    )
    .expect("emit");
    let dir = arts.dll.parent().unwrap();
    for file in ["alone.h", "alone.pas"] {
        let binding = std::fs::read_to_string(dir.join(file)).expect(file);
        assert!(binding.contains("ML_ST_INDEX_OUT_OF_RANGE"), "{file}");
    }
}

/// **Acceptance E** — in one sentence with `fixed` and other pieces, every width is its own.
#[test]
fn grouped_and_fixed_share_a_sentence() {
    let (_out, m) = build(
        "mix",
        "export fn line(x: f64, n: i32) -> string! {\n\
         return \"net \" + grouped(x, 2) + \" of \" + fixed(x, 2) + \", \" + grouped(n as f64, 0)\n\
         + \" (\" + n as string + \")\" }",
    );
    let f = amount(&m, "line");
    for (x, n, want) in [
        (1234.5, 1005, "net 1,234.50 of 1234.50, 1,005 (1005)"),
        (-999.995, -1, "net -1,000.00 of -1000.00, -1 (-1)"),
        (0.0, 1_000_000, "net 0.00 of 0.00, 1,000,000 (1000000)"),
    ] {
        assert_eq!(text(f, x, n), want);
    }
}

/// **Acceptance G** — nothing is imported that a module using `fixed` does not import.
#[test]
fn grouping_adds_no_import() {
    let out = common::TempOut::new("grouped_imports");
    let imports = |name: &str, body: &str| {
        let src = format!("export fn f(x: f64) -> string! {{ return {body} }}");
        let arts = emit_artifacts(&src, name, &out).expect("emit");
        pe::read_imports(&arts.dll).expect("imports")
    };
    assert_eq!(
        imports("won_grouped", "grouped(x, 2)"),
        imports("won_fixed", "fixed(x, 2)")
    );
}

/// The shipped example's grouped export, loaded and called (acceptance I, the oracle half).
#[test]
fn the_shipped_example_groups() {
    let (_out, m) = build("example", include_str!("../../../examples/money.mls"));
    let total: extern "C" fn(i32, f64, *mut u8, i32, *mut i32) -> i32 =
        unsafe { std::mem::transmute(m.symbol(b"mlx_total_line\0").unwrap()) };
    let mut buf = [0u8; 96];
    let mut needed = 0;
    let status = total(1005, 1234567.5, buf.as_mut_ptr(), 96, &mut needed);
    assert_eq!(status, 0);
    assert_eq!(&buf[..needed as usize], b"1,005 items, KRW 1,234,567.50\0");
}
