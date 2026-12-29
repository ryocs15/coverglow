//! Draw some of the test states and time them, for the side-by-side picture:
//!     cargo run --release --example render -- <folder>
//!     python rust/tools/golden_draw.py sheet <folder>

#[path = "../tests/common/mod.rs"]
mod common;
#[path = "../tests/common/states.rs"]
mod states;

use std::path::Path;
use std::time::Instant;

fn main() {
    let dir = std::env::args().nth(1).expect("usage: render <folder>");
    let f = common::fixture("widget");
    let mut times = Vec::new();
    for (i, c) in f.cases.iter().enumerate().filter(|(_, c)| states::on_sheet(c)) {
        let mut w = states::widget();
        states::prepare(&mut w, &f, c);
        let (view, size, strip) = (states::view(c), states::size(c), states::strip(c));
        let mut draw = || {
            let (mut base, _) = w.base(&view, size);
            let strip = w.strip(&base, &strip);
            base.paste(&strip, 0, w.strip_y());
            base
        };
        std::fs::write(Path::new(&dir).join(format!("{i}.rgba")), draw().data).unwrap();
        for _ in 0..200 {
            let start = Instant::now();
            draw();
            times.push(start.elapsed());
        }
    }
    times.sort();
    println!("Rust: {:.2} ms for a full redraw (median)", times[times.len() / 2].as_secs_f64() * 1000.0);
}
