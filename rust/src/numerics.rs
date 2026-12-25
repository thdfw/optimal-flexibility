//! Numeric primitives that match CPython 3.12+ and NumPy 2.5 on the values
//! where a simpler fold picks the other tank.
//!
//! Copy this file into the new crate. It is not a design for the graph,
//! the asset, or the search. `python_sum` is what `state_distance` must call.
//! `numpy_sum` is what `_closest_state_index` must call on the layer axis.
//! `energy_kwh` is `HeatPumpWaterTankState` energy. `py_round` is Python 3
//! `round` of watts, of `shortest_path_elec`, and of the thermocline layer.

pub fn kelvin(temp_f: f64) -> f64 {
    (temp_f - 32.0) * 5.0 / 9.0 + 273.15
}

pub fn energy_kwh(top: f64, middle: f64, bottom: f64, th1: i32, th2: i32, layers: i32, gallons: f64) -> f64 {
    let kg = gallons * 3.785 / layers as f64;
    let band = |count: f64, temp: f64| count * kg * 4.187 / 3600.0 * kelvin(temp);
    band(th1 as f64, top) + band((th2 - th1) as f64, middle) + band(layers as f64 - th2 as f64, bottom)
}

/// CPython `sum` of floats since 3.12: Neumaier's compensated addition.
pub fn python_sum(values: impl IntoIterator<Item = f64>) -> f64 {
    let mut hi = 0.0;
    let mut lo = 0.0;
    for x in values {
        let t = hi + x;
        if hi.abs() >= x.abs() {
            lo += (hi - t) + x;
        } else {
            lo += (x - t) + hi;
        }
        hi = t;
    }
    if lo != 0.0 && lo.is_finite() {
        hi + lo
    } else {
        hi
    }
}

/// NumPy's sum of a contiguous float64 row: eight running totals, then a tree,
/// and a pairwise split once the row is longer than 128.
pub fn numpy_sum(values: &[f64]) -> f64 {
    let n = values.len();
    if n < 8 {
        let mut sum = 0.0;
        for &value in values {
            sum += value;
        }
        return sum;
    }
    if n <= 128 {
        let mut lane = [0.0; 8];
        lane.copy_from_slice(&values[..8]);
        let mut i = 8;
        let limit = n - (n % 8);
        while i < limit {
            for k in 0..8 {
                lane[k] += values[i + k];
            }
            i += 8;
        }
        let mut sum = ((lane[0] + lane[1]) + (lane[2] + lane[3])) + ((lane[4] + lane[5]) + (lane[6] + lane[7]));
        while i < n {
            sum += values[i];
            i += 1;
        }
        return sum;
    }
    let mut half = n / 2;
    half -= half % 8;
    numpy_sum(&values[..half]) + numpy_sum(&values[half..])
}

/// Python 3 round-half-to-even.
pub fn py_round(x: f64) -> i64 {
    if (x - x.trunc()).abs() == 0.5 {
        let down = x.floor() as i64;
        let up = down + 1;
        if down.rem_euclid(2) == 0 {
            down
        } else {
            up
        }
    } else {
        x.round() as i64
    }
}

pub fn py_round_places(x: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    py_round(x * scale) as f64 / scale
}

/// `thermocline_layer` in `service.py`: `max(1, round(sensor * layers / sensors))`.
pub fn thermocline_layer(sensor: i64, sensors: i64, layers: i64) -> i32 {
    py_round(sensor as f64 * layers as f64 / sensors as f64).max(1) as i32
}
