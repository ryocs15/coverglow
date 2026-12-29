mod common;

use coverglow::draw::image::Mask;
use coverglow::draw::shapes::{curve_line, ellipse, rounded_rectangle};

#[test]
fn shapes_match_pillow() {
    let f = common::fixture("shapes");
    let mut bad = Vec::new();
    for c in &f.cases {
        let size = |k: &str| c["out"][k].as_u64().unwrap() as usize;
        let mut m = Mask::new(size("w"), size("h"), [0]);
        let field = |k: &str| c[k].clone();
        let op = c["op"].as_str().unwrap();
        match op {
            "ellipse" => ellipse(&mut m, serde_json::from_value(field("box")).unwrap()),
            "rounded" => {
                let r = c["r"].as_f64().unwrap();
                rounded_rectangle(&mut m, serde_json::from_value(field("box")).unwrap(), r)
            }
            _ => {
                let points: Vec<(f64, f64)> = serde_json::from_value(field("points")).unwrap();
                curve_line(&mut m, &points, c["width"].as_i64().unwrap() as i32)
            }
        }
        if let Some(diff) = f.diff(&m, &c["out"]) {
            bad.push(format!("{op} {:.120}: {diff}", c.to_string()));
        }
    }
    assert!(bad.is_empty(), "{} of {}:\n{}", bad.len(), f.cases.len(), bad[..bad.len().min(8)].join("\n"));
}

#[test]
fn a_box_turned_inside_out_draws_nothing() {
    let mut m = Mask::new(9, 9, [0]);
    ellipse(&mut m, [5.0, 5.0, 2.0, 8.0]);
    rounded_rectangle(&mut m, [2.0, 7.0, 5.0, 3.0], 1.0);
    curve_line(&mut m, &[], 8);
    assert!(m.data.iter().all(|v| *v == 0));
}
