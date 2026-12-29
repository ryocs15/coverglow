//! Pixels drawn by the Python app (tools/golden_draw.py).
#![allow(dead_code)] // each test file uses its own part of this

use coverglow::draw::image::Image;
use serde_json::Value;
use std::fs;
use std::path::Path;

pub struct Fixture {
    pub cases: Vec<Value>,
    /// The JSON of a part that is not a list of cases.
    pub all: Value,
    bin: Vec<u8>,
}

pub fn fixture(part: &str) -> Fixture {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/draw");
    let read = |ext: &str| {
        fs::read(dir.join(format!("{part}.{ext}"))).expect("run rust/tools/golden_draw.py first")
    };
    let json = serde_json::from_slice(&read("json")).unwrap();
    let (cases, all) = match json {
        Value::Array(cases) => (cases, Value::Null),
        other => (Vec::new(), other),
    };
    Fixture { cases, all, bin: read("bin") }
}

impl Fixture {
    /// Size and pixels a case points to.
    pub fn pixels(&self, v: &Value) -> (usize, usize, &[u8]) {
        let [at, w, h, n] = ["at", "w", "h", "n"].map(|k| v[k].as_u64().unwrap() as usize);
        (w, h, &self.bin[at..at + w * h * n])
    }

    pub fn image<const N: usize>(&self, v: &Value) -> Image<N> {
        assert_eq!(v["n"], N);
        let (w, h, data) = self.pixels(v);
        Image { w, h, data: data.to_vec() }
    }

    /// How a drawn image differs from the one a case points to; None if they are equal.
    pub fn diff<const N: usize>(&self, got: &Image<N>, want: &Value) -> Option<String> {
        self.diff_images(got, &self.image(want))
    }

    pub fn diff_images<const N: usize>(&self, got: &Image<N>, want: &Image<N>) -> Option<String> {
        if (got.w, got.h) != (want.w, want.h) {
            return Some(format!("size {}x{} instead of {}x{}", got.w, got.h, want.w, want.h));
        }
        let pixels = || got.data.chunks(N).zip(want.data.chunks(N)).enumerate();
        let (i, (g, w)) = pixels().find(|(_, (g, w))| g != w)?;
        let count = pixels().filter(|(_, (g, w))| g != w).count();
        let max = got.data.iter().zip(&want.data).map(|(g, w)| g.abs_diff(*w)).max();
        let (x, y) = (i % got.w, i / got.w);
        Some(format!("{count} pixels, by up to {}; first at {x},{y}: {g:?} instead of {w:?}", max?))
    }
}
