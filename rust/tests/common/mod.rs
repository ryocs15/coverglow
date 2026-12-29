//! Pixels drawn by the Python app (tools/golden_draw.py).

use serde_json::Value;
use std::fs;
use std::path::Path;

pub struct Fixture {
    pub cases: Vec<Value>,
    bin: Vec<u8>,
}

pub fn fixture(part: &str) -> Fixture {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/draw");
    let read = |ext: &str| {
        fs::read(dir.join(format!("{part}.{ext}"))).expect("run rust/tools/golden_draw.py first")
    };
    Fixture { cases: serde_json::from_slice(&read("json")).unwrap(), bin: read("bin") }
}

impl Fixture {
    /// Size and pixels a case points to.
    pub fn pixels(&self, v: &Value) -> (usize, usize, &[u8]) {
        let [at, w, h, n] = ["at", "w", "h", "n"].map(|k| v[k].as_u64().unwrap() as usize);
        (w, h, &self.bin[at..at + w * h * n])
    }
}
