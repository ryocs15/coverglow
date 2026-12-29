//! Python-compatible rounding: Python's round() sends halves to the even number, Rust's
//! f64::round sends them away from zero, which would shift colours and stats by one step.

/// Python `round(x)`.
pub fn py_round(x: f64) -> f64 {
    x.round_ties_even()
}

/// Python `round(x, digits)`: rounds the exact binary value, ties to even. Rust's formatter does
/// the same, so `(x * 10).round() / 10` (which rounds a different number) is not used.
pub fn py_round_to(x: f64, digits: usize) -> f64 {
    format!("{x:.digits$}").parse().unwrap_or(x)
}

/// `int(round(x))` for a colour channel, kept in 0..=255.
pub fn py_round_u8(x: f64) -> u8 {
    py_round(x).clamp(0.0, 255.0) as u8
}
