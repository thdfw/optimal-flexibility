//! `pytest.approx` for the ported tests.

#![allow(dead_code)]

/// `actual == pytest.approx(expected, rel=rel, abs=abs)`.
pub fn approx(actual: f64, expected: f64, rel: Option<f64>, abs: Option<f64>) -> bool {
    if actual == expected {
        return true;
    }
    let absolute_tolerance = abs.unwrap_or(1e-12);
    let tolerance = if rel.is_none() && abs.is_some() {
        absolute_tolerance
    } else {
        (rel.unwrap_or(1e-6) * expected.abs()).max(absolute_tolerance)
    };
    (actual - expected).abs() <= tolerance
}
