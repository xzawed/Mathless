//! What the checks of a fallible body cost at run time (STATUS §5-9).
//!
//! Every row is one body compiled twice, once as `-> T` (i32 arithmetic wraps) and once as
//! `-> T!` (checked, with wide intermediates and checked helper copies). Both come out of a real
//! `mlc` build and are called through the C ABI. The inputs never overflow, so both return the
//! same values — asserted, because a comparison of different work means nothing.
//!
//! ```text
//! cargo run --release -p ml_oracle --example bang_cost --locked
//! ```
//!
//! Close other work first and run it more than once: the difference between two runs is the
//! error bar. The numbers belong to one machine; docs/history/9-79.md holds the recorded ones.

#[cfg(not(windows))]
fn main() {
    println!("bang_cost loads a .dll and runs on Windows only");
}

#[cfg(windows)]
fn main() {
    windows::run();
}

#[cfg(windows)]
mod windows {
    use std::hint::black_box;
    use std::time::Instant;

    use ml_oracle::Module;

    /// Samples per body, taken alternately so that a slow moment of the machine hits both.
    const SAMPLES: usize = 101;
    /// Target length of one sample. Long against the timer, short against a scheduler tick.
    const SAMPLE_NS: f64 = 400_000.0;

    /// (name, helpers, parameters, return type, body, loop count passed as the first argument)
    const ROWS: &[(&str, &str, &str, &str, &str, i32)] = &[
        ("no arithmetic", "", "a: i32, b: i32", "i32", "return b", 7),
        ("a + b", "", "a: i32, b: i32", "i32", "return a + b", 7),
        (
            "a * b / 7 + a",
            "",
            "a: i32, b: i32",
            "i32",
            "return a * b / 7 + a",
            7,
        ),
        (
            "loop x1000: s + i",
            "",
            "a: i32, b: i32",
            "i32",
            "let mut s = b  let mut i = 0  while i < a { s = s + i  i = i + 1 }  return s",
            1000,
        ),
        (
            "loop x1000: s * 31 % 1009 + i",
            "",
            "a: i32, b: i32",
            "i32",
            "let mut s = b  let mut i = 0  \
             while i < a { s = s * 31 % 1009 + i  i = i + 1 }  return s",
            1000,
        ),
        (
            "loop x1000: helper with a branch",
            "fn step(s: i32, i: i32) -> i32 { if s > 5000 { return s - 4999 } return s + i }\n",
            "a: i32, b: i32",
            "i32",
            "let mut s = b  let mut i = 0  while i < a { s = step(s, i)  i = i + 1 }  return s",
            1000,
        ),
    ];

    type Plain = unsafe extern "C" fn(i32, i32) -> i32;
    type Bang = unsafe extern "C" fn(i32, i32, *mut i32) -> i32;

    /// The build directory, removed when it goes out of scope — a panic included. It is created
    /// before any module is loaded, so every DLL is unloaded before this drops.
    struct Scratch(std::path::PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            if let Err(e) = std::fs::remove_dir_all(&self.0) {
                eprintln!("could not remove {}: {e}", self.0.display());
            }
        }
    }

    pub fn run() {
        let scratch =
            Scratch(std::env::temp_dir().join(format!("mlc_bang_cost_{}", std::process::id())));
        let dir = &scratch.0;
        std::fs::create_dir_all(dir).expect("temp dir");
        println!(
            "{:<34} {:>10} {:>10} {:>8} {:>7}",
            "body", "-> T ns", "-> T! ns", "diff ns", "ratio"
        );
        for (i, (name, helpers, params, ret, body, n)) in ROWS.iter().enumerate() {
            let build = |stem: String, bang: &str| {
                let src = format!("{helpers}export fn f({params}) -> {ret}{bang} {{ {body} }}\n");
                let dll = mlc::emit::emit_artifacts(&src, &stem, dir)
                    .unwrap_or_else(|e| panic!("{name}: {e}"))
                    .dll;
                Module::load(dll.to_str().expect("utf-8 path")).expect("load")
            };
            let (pm, bm) = (build(format!("p{i}"), ""), build(format!("b{i}"), "!"));
            // SAFETY: the signatures are the ones `mlc` just generated for these sources.
            let p: Plain = unsafe { std::mem::transmute(pm.symbol(b"mlx_f\0").expect("f")) };
            let b: Bang = unsafe { std::mem::transmute(bm.symbol(b"mlx_f\0").expect("f!")) };
            let plain = |x: i32| unsafe { p(black_box(*n), black_box(x)) };
            let bang = |x: i32| {
                let mut out = 0;
                let status = unsafe { b(black_box(*n), black_box(x), &mut out) };
                assert_eq!(status, 0, "{name}: the inputs must not overflow");
                out
            };
            for x in 0..1024 {
                assert_eq!(plain(x), bang(x), "{name}: the two bodies disagree at {x}");
            }

            // One count per body. Sharing the smaller one left the fast body of a 1000:1 row with
            // samples a few timer ticks long.
            let (pc, bc) = (calibrate(&plain), calibrate(&bang));
            let (mut ps, mut bs) = (Vec::new(), Vec::new());
            for s in 0..SAMPLES {
                // Swap the order every time, so neither body is always the one that goes second.
                if s % 2 == 0 {
                    ps.push(sample(&plain, pc));
                    bs.push(sample(&bang, bc));
                } else {
                    bs.push(sample(&bang, bc));
                    ps.push(sample(&plain, pc));
                }
            }
            let (pn, bn) = (median(ps), median(bs));
            println!(
                "{name:<34} {pn:>10.2} {bn:>10.2} {:>8.2} {:>7.2}",
                bn - pn,
                bn / pn
            );
        }
    }

    fn sample(f: &impl Fn(i32) -> i32, calls: u32) -> f64 {
        let t = Instant::now();
        let mut acc = 0i32;
        for k in 0..calls {
            acc = acc.wrapping_add(f((k & 1023) as i32));
        }
        black_box(acc);
        t.elapsed().as_nanos() as f64 / f64::from(calls)
    }

    fn calibrate(f: &impl Fn(i32) -> i32) -> u32 {
        let _warm = sample(f, 2_000);
        // At least a few calls: the slowest row runs microseconds per call, not milliseconds.
        (SAMPLE_NS / sample(f, 2_000)).clamp(20.0, 1e7) as u32
    }

    fn median(mut v: Vec<f64>) -> f64 {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    }
}
