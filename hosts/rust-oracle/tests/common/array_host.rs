//! A host for exports that give an array, which asks for each answer in every way Q12 allows.
#![cfg(windows)]

use core::ffi::c_void;

use ml_oracle::Module;
use mlc::abi::ML_ST_INSUFFICIENT_BUFFER as TOO_SMALL;
use mlc::emit::emit_artifacts;

use crate::common::TempOut;

type F<T> = extern "C" fn(*const i32, i32, i32, i32, *mut T, i32, *mut i32) -> i32;

/// A loaded module whose exports take `(xs, xs_len, a, b)` and give an array.
pub struct Host {
    pub m: Module,
    _out: TempOut,
}

impl Host {
    pub fn new(src: &str, tag: &str) -> Host {
        let out = TempOut::new(tag);
        let arts = emit_artifacts(src, tag, &out).unwrap_or_else(|e| panic!("{e}"));
        let m = Module::load(arts.dll.to_str().unwrap()).expect("load the module");
        Host { m, _out: out }
    }

    pub fn f<T>(&self, name: &str) -> F<T> {
        let p = self
            .m
            .symbol(format!("mlx_{name}\0").as_bytes())
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(size_of::<F<T>>(), size_of::<*mut c_void>());
        unsafe { std::mem::transmute_copy(&p) }
    }

    /// The whole of Q12 on every call: the length first, then a buffer one too short, a negative
    /// capacity, and one that fits, with a spare element that nobody may touch.
    pub fn ask<T: Copy + PartialEq + core::fmt::Debug>(
        &self,
        name: &str,
        xs: &[i32],
        a: i32,
        b: i32,
        spare: T,
    ) -> Result<Vec<T>, i32> {
        let f = self.f::<T>(name);
        let before = xs.to_vec();
        let call = |buf: *mut T, cap: i32| {
            let mut needed = -777;
            let status = f(xs.as_ptr(), xs.len() as i32, a, b, buf, cap, &mut needed);
            assert_eq!(xs, before, "{name} changed the host's array");
            (status, needed)
        };
        let (status, needed) = call(core::ptr::null_mut(), 0);
        if status != 0 && status != TOO_SMALL {
            assert_eq!(needed, -777, "{name} failed and wrote a length");
            let mut buf = [spare; 64];
            assert_eq!(call(buf.as_mut_ptr(), 64), (status, -777), "{name}");
            assert_eq!(buf, [spare; 64], "{name} failed and wrote elements");
            return Err(status);
        }
        assert_eq!(status == 0, needed == 0, "{name}: {status}, {needed}");
        let mut buf = vec![spare; needed as usize + 1];
        for cap in [needed - 1, -1, i32::MIN] {
            let want = if needed == 0 { 0 } else { TOO_SMALL };
            assert_eq!(call(buf.as_mut_ptr(), cap), (want, needed), "{name}");
            assert!(buf.iter().all(|v| *v == spare), "{name} wrote at {cap}");
        }
        assert_eq!(call(buf.as_mut_ptr(), needed), (0, needed), "{name}");
        assert_eq!(buf.pop(), Some(spare), "{name} wrote past the end");
        Ok(buf)
    }

    #[track_caller]
    pub fn same(&self, name: &str, xs: &[i32], a: i32, b: i32, want: Result<Vec<i32>, i32>) {
        let got = self.ask::<i32>(name, xs, a, b, -5_555);
        assert_eq!(got, want, "{name}({xs:?}, {a}, {b})");
    }
}
