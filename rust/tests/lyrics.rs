use coverglow::lyrics::parse;
use serde_json::Value;

#[test]
fn lyrics_parse() {
    let got = parse("[00:01.50]a\n[01:00.00][00:30.00]b\nplain line");
    assert_eq!(got, [(1.5, "a".into()), (30.0, "b".into()), (60.0, "b".into())]);
}

#[test]
fn lyrics_match_python() {
    // tag lines, CRLF, lone \r and other line breaks, loose spacing, equal times
    let g: Value = serde_json::from_str(include_str!("golden/lyrics.json")).unwrap();
    for case in g.as_array().unwrap() {
        let want: Vec<(f64, String)> = serde_json::from_value(case[1].clone()).unwrap();
        assert_eq!(parse(case[0].as_str().unwrap()), want, "{}", case[0]);
    }
}
