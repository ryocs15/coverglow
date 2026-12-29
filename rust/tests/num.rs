use coverglow::num::{py_round, py_round_to, py_round_u8};
use serde_json::Value;

#[test]
fn py_round_halves_go_to_even() {
    assert_eq!(py_round(0.5), 0.0);
    assert_eq!(py_round(1.5), 2.0);
    assert_eq!(py_round(2.5), 2.0);
    assert!(py_round(-0.5) == 0.0 && py_round(-0.5).is_sign_negative());
    assert_eq!(py_round_u8(127.5), 128);
    assert_eq!(py_round_u8(300.0), 255);
    assert_eq!(py_round_u8(-3.0), 0);
}

#[test]
fn py_round_matches_python() {
    let g: Value = serde_json::from_str(include_str!("golden/round.json")).unwrap();
    for pair in g["round"].as_array().unwrap() {
        let (x, want) = (pair[0].as_f64().unwrap(), pair[1].as_f64().unwrap());
        assert_eq!(py_round(x), want, "round({x})");
    }
    for pair in g["round1"].as_array().unwrap() {
        let (x, want) = (pair[0].as_f64().unwrap(), pair[1].as_f64().unwrap());
        assert_eq!(py_round_to(x, 1), want, "round({x}, 1)");
    }
}
