//! Timed lyrics (LRC text from lrclib.net).

/// The line breaks of Python's str.splitlines.
const BREAKS: [char; 10] = [
    '\n', '\r', '\u{0b}', '\u{0c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2028}', '\u{2029}',
];

/// "[mm:ss.xx]text" lines to (seconds, text), sorted by time. A line may have several stamps;
/// lines without one ("[ar:Name]", plain text) are skipped.
pub fn parse(text: &str) -> Vec<(f64, String)> {
    let mut out = Vec::new();
    for mut rest in text.split(BREAKS) {
        let mut stamps = Vec::new();
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            rest = after;
            let Some(t) = seconds(tag) else { break };
            stamps.push(t);
        }
        out.extend(stamps.into_iter().map(|t| (t, rest.trim().to_string())));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

fn seconds(tag: &str) -> Option<f64> {
    let (min, sec) = tag.split_once(':')?;
    let sec: f64 = sec.trim().parse().ok()?;
    Some(min.trim().parse::<i64>().ok()? as f64 * 60.0 + sec)
}
