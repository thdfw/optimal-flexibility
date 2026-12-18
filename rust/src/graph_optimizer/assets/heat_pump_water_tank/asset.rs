//! The heat pump and its stratified tank as a graph asset: the grid of tank states, the
//! actions each hour offers, where they land, and what each edge costs.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::action::HeatPumpWaterTankAction;
use super::model::HeatPumpWaterTankModel;
use super::params::{HeatPumpWaterTankParams, NET_HEAT_TO_STORE_MIN_DISCHARGE_KWH};
use super::state::HeatPumpWaterTankState;
use super::transition_matrix_params::HeatPumpWaterTankTransitionMatrixParams;
use crate::graph_optimizer::assets::base::{Asset, EdgeTerms, Model};
use crate::graph_optimizer::assets::utils::kelvin_to_fahrenheit;
use crate::graph_optimizer::settings::{get_logger, Logger};
use crate::numerics::{numpy_sum, python_sum};
use crate::py;

type St = HeatPumpWaterTankState;
type Act = HeatPumpWaterTankAction;

pub const OTHER_SIDE_MAX_WINDOW_KWH: f64 = 2.0;
/// A pass through the storage that supplies less than this ends the draw. Recirculated water
/// approaches the return temperature geometrically, so without this cutoff an undeliverable
/// draw keeps going for dozens of passes until floating-point rounding stops it.
pub const MIN_DRAW_PASS_KWH: f64 = 1e-3;
pub const COLDEST_TANK_TEMP_F: f64 = 70.0;

/// The parts of an edge's cost that depend on the state and action but not on the successor.
#[derive(Clone, Debug)]
pub struct HeatPumpWaterTankEdgeTerms {
    pub elec_used_kwh: f64,
    pub energy_cost: f64,
    pub stability_penalty: f64,
    pub short_cycle_penalty: f64,
    pub rswt_layers: Vec<(f64, f64)>,
    pub deliverable_kwh: f64,
}

impl EdgeTerms for HeatPumpWaterTankEdgeTerms {
    fn elec_used_kwh(&self) -> f64 {
        self.elec_used_kwh
    }
}

/// The actions a (state, mode) offers in one hour, with the mode each leads to.
type OfferedActions = Arc<Vec<(Act, i32)>>;
type HourActions = Arc<HashMap<(i64, i32), OfferedActions>>;

/// `min_short` in `_build_available_actions_cache`: per-state thermal kWh, or a scalar 0.
enum MinShort {
    Zero,
    PerState(Vec<f64>),
}

/// `(dt, load, oat, forced on, forced off, collapsed turn-on minutes)`: hours equal on all of
/// these offer the same actions.
type HourKey = (f64, f64, f64, bool, bool, Option<f64>);

/// `(state index, action index, transition variant)`, which set an edge's SWT.
type SwtKey = (i64, usize, usize);

pub struct HeatPumpWaterTankAsset {
    pub params: HeatPumpWaterTankParams,
    pub state_space: Vec<St>,
    pub action_space: Vec<Act>,
    pub model: HeatPumpWaterTankModel,
    logger: Logger,
    pub max_state_energy: f64,
    pub min_state_energy: f64,
    pub lowest_state_energy: f64,
    heat_to_store_discretized: Vec<f64>,
    state_energies: Vec<f64>,
    energy_order: Vec<usize>,
    sorted_state_energies: Vec<f64>,
    /// Row-major `[state, layer]` temperatures.
    layer_temp_matrix: Vec<f64>,
    horizon_median_elec_price_kwh: f64,
    pub max_heat_price_kwh: f64,
    storage_difference_with_plan_kwh: Option<f64>,
    first_hour_price_difference_mwh: Option<f64>,
    available_actions_cache: Vec<HourActions>,
    fill_to_full_action_by_state: Mutex<HashMap<i64, Option<usize>>>,
    deficit_levels_kwh: Vec<f64>,
    swt_cache: Mutex<HashMap<SwtKey, f64>>,
}

fn median_kwh(prices_kwh: &[f64]) -> f64 {
    if prices_kwh.is_empty() {
        return 0.0;
    }
    let mut sorted_prices = prices_kwh.to_vec();
    sorted_prices.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = sorted_prices.len();
    let mid = n / 2;
    if n % 2 == 1 {
        return sorted_prices[mid];
    }
    (sorted_prices[mid - 1] + sorted_prices[mid]) / 2.0
}

/// `np.searchsorted(sorted, value, side="left")`.
fn searchsorted_left(sorted: &[f64], value: f64) -> usize {
    sorted.partition_point(|&x| x < value)
}

/// `np.searchsorted(sorted, value, side="right")`.
fn searchsorted_right(sorted: &[f64], value: f64) -> usize {
    sorted.partition_point(|&x| x <= value)
}

impl HeatPumpWaterTankAsset {
    pub fn new(params: HeatPumpWaterTankParams) -> Self {
        let logger = get_logger("assets.heat_pump_water_tank");
        let model = HeatPumpWaterTankModel::new(params.clone());
        let mut asset = Self {
            params,
            state_space: Vec::new(),
            action_space: Vec::new(),
            model,
            logger,
            max_state_energy: 0.0,
            min_state_energy: 0.0,
            lowest_state_energy: 0.0,
            heat_to_store_discretized: Vec::new(),
            state_energies: Vec::new(),
            energy_order: Vec::new(),
            sorted_state_energies: Vec::new(),
            layer_temp_matrix: Vec::new(),
            horizon_median_elec_price_kwh: 0.0,
            max_heat_price_kwh: 0.0,
            storage_difference_with_plan_kwh: None,
            first_hour_price_difference_mwh: None,
            available_actions_cache: Vec::new(),
            fill_to_full_action_by_state: Mutex::new(HashMap::new()),
            deficit_levels_kwh: Vec::new(),
            swt_cache: Mutex::new(HashMap::new()),
        };
        asset.state_space = asset.get_state_space();
        asset.action_space = asset.get_action_space();
        asset.refresh_horizon_median_elec_price_kwh();
        asset.refresh_max_heat_price_kwh();
        asset.compute_difference_with_plans();
        asset.ensure_states_by_energy();
        asset.available_actions_cache = asset.build_available_actions_cache();
        asset.deficit_levels_kwh = asset.get_deficit_levels_kwh();
        asset
    }

    fn on_params_updated(&mut self) {
        self.logger.info(&serde_json::to_string(&self.params).unwrap());
        self.refresh_horizon_median_elec_price_kwh();
        self.refresh_max_heat_price_kwh();
        self.compute_difference_with_plans();
        self.available_actions_cache = self.build_available_actions_cache();
        self.deficit_levels_kwh = self.get_deficit_levels_kwh();
        self.swt_cache.lock().unwrap().clear();
    }

    /// Median step electricity price over the horizon ($/kWh).
    fn refresh_horizon_median_elec_price_kwh(&mut self) {
        let prices_kwh: Vec<f64> = self.params.elec_price_mwh.iter().map(|p| p / 1000.0).collect();
        self.horizon_median_elec_price_kwh = median_kwh(&prices_kwh);
    }

    /// Penalty price of heat ($/kWh thermal): the dearest hour's electricity over the COP at
    /// `max_tank_temp_f` as the leaving-water temperature.
    fn refresh_max_heat_price_kwh(&mut self) {
        let prices = self
            .params
            .elec_price_mwh
            .iter()
            .zip(&self.params.oat_f)
            .map(|(p, oat)| p / 1000.0 / self.params.COP(*oat, self.params.max_tank_temp_f));
        let dearest = py::max_by_key(prices, |x| *x).unwrap_or(0.0);
        self.max_heat_price_kwh = py::max(0.0, dearest);
    }

    fn get_state_space(&mut self) -> Vec<St> {
        let mut top_temps: Vec<i64> = (90..180).step_by(10).collect();
        top_temps.reverse();
        let middle_temps: Vec<i64> = top_temps[..top_temps.len() - 1].iter().map(|x| x - 10).collect();
        let bottom_temps: [i64; 10] = [150, 140, 130, 125, 120, 115, 110, 100, 90, 80];

        let mut temperature_combinations: Vec<(i64, i64, i64)> = Vec::new();
        for &t in &top_temps {
            for &m in &middle_temps {
                for &b in &bottom_temps {
                    if b <= m - 10 && m <= t - 10 {
                        if (t >= 160 && b < 125)
                            || (t == 150 && b < 120)
                            || (t == 140 && b < 115)
                            || (t == 130 && b < 100)
                            || (t == 120 && b < 90)
                        {
                            continue;
                        }
                        temperature_combinations.push((t, m, b));
                    }
                }
            }
        }
        let additional_temperature_combinations = [
            (165, 155, 150),
            (165, 155, 145),
            (155, 145, 135),
            (155, 135, 120),
            (150, 145, 135),
            (145, 135, 120),
            (145, 130, 115),
            (140, 135, 125),
            (140, 130, 125),
            (135, 120, 115),
            (135, 125, 115),
            (90, 80, 70),
        ];
        for combination in additional_temperature_combinations {
            if !temperature_combinations.contains(&combination) {
                temperature_combinations.push(combination);
            } else {
                self.logger
                    .debug(&format!("Temperature combination {combination:?} already exists"));
            }
        }

        let n = self.params.num_layers;
        let mut thermocline_combinations = Vec::new();
        for t1 in 1..=n {
            for t2 in 1..=n {
                if t2 >= t1 {
                    thermocline_combinations.push((t1, t2));
                }
            }
        }

        let mut states: Vec<St> = Vec::new();
        for &(t, m, b) in &temperature_combinations {
            for &(th1, th2) in &thermocline_combinations {
                if m == b && th1 != th2 {
                    continue;
                }
                let index = states.len() as i64;
                states.push(St::build(t as f64, m as f64, b as f64, th1, th2, &self.params, index));
            }
        }

        let max_temp = self.params.max_tank_temp_f;
        self.max_state_energy = St::build(max_temp, max_temp, max_temp, n, n, &self.params, -1).energy;
        self.min_state_energy = St::build(
            COLDEST_TANK_TEMP_F,
            COLDEST_TANK_TEMP_F,
            COLDEST_TANK_TEMP_F,
            n,
            n,
            &self.params,
            -1,
        )
        .energy;
        self.lowest_state_energy = py::min_by_key(states.iter().map(|s| s.energy), |e| *e).unwrap();
        states
    }

    fn get_action_space(&mut self) -> Vec<Act> {
        let max_dt = self
            .params
            .timestep_duration_hours
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, py::max);
        let max_load_kwh = self.params.max_load_kw_th * max_dt;
        let max_hp_kwh = self.params.hp_max_kw_th * max_dt;
        let lo = -((max_load_kwh * 10.0) as i64);
        let hi = ((max_hp_kwh + 1.0) * 10.0) as i64 + 1;
        self.heat_to_store_discretized = (lo..hi).map(|x| x as f64 / 10.0).collect();
        self.heat_to_store_discretized
            .iter()
            .enumerate()
            .map(|(index, &heat)| Act {
                index,
                heat_to_store_kwh: heat,
                house_heat_kwh: None,
            })
            .collect()
    }

    fn ensure_states_by_energy(&mut self) {
        let energies: Vec<f64> = self.state_space.iter().map(|s| s.energy).collect();
        let mut order: Vec<usize> = (0..energies.len()).collect();
        order.sort_by(|&a, &b| energies[a].partial_cmp(&energies[b]).unwrap());
        self.sorted_state_energies = order.iter().map(|&i| energies[i]).collect();
        self.energy_order = order;
        self.state_energies = energies;
        let n_layers = self.params.num_layers as usize;
        let mut layers = Vec::with_capacity(self.state_space.len() * n_layers);
        for state in &self.state_space {
            layers.extend(self.temps_by_layer(state));
        }
        self.layer_temp_matrix = layers;
    }

    fn layer_row(&self, index: usize) -> &[f64] {
        let n = self.params.num_layers as usize;
        &self.layer_temp_matrix[index * n..(index + 1) * n]
    }

    /// Indices of states whose energy is within `window` of `target`, in state-space order.
    fn state_indices_within_energy(&self, target: f64, window: f64) -> Vec<usize> {
        let sorted_energy = &self.sorted_state_energies;
        let lo = searchsorted_left(sorted_energy, target - window);
        let hi = searchsorted_right(sorted_energy, target + window);
        let lo = lo.saturating_sub(1);
        let hi = (hi + 1).min(sorted_energy.len());
        let mut kept: Vec<usize> = self.energy_order[lo..hi]
            .iter()
            .copied()
            .filter(|&i| (self.state_energies[i] - target).abs() <= window)
            .collect();
        kept.sort_unstable();
        kept
    }

    fn losses_for_energies(&self, energies: &[f64], dt: f64) -> Vec<f64> {
        energies
            .iter()
            .map(|e| self.params.storage_losses_percent / 100.0 * (e - self.min_state_energy) * dt)
            .collect()
    }

    fn capacity_kwh_per_k(&self) -> f64 {
        self.params.storage_volume_gallons * 3.785 * 4.187 / 3600.0
    }

    /// `_expected_lwt_for_energies` for one energy: the array form, whose Fahrenheit
    /// conversion multiplies by `9 / 5` rather than `kelvin_to_fahrenheit`'s `* 9 / 5`.
    fn expected_lwt_for_energy(&self, energy: f64, heat_to_store: f64) -> f64 {
        let capacity_kwh_per_k = self.capacity_kwh_per_k();
        let end_energy = (energy + heat_to_store)
            .max(self.min_state_energy)
            .min(self.max_state_energy);
        let start_f = (energy / capacity_kwh_per_k - 273.15) * (9.0 / 5.0) + 32.0;
        let end_f = (end_energy / capacity_kwh_per_k - 273.15) * (9.0 / 5.0) + 32.0;
        (start_f + end_f) / 2.0 + self.params.hp_constant_lift_f / 2.0
    }

    fn cop_at(&self, oat: f64, lwt: f64) -> f64 {
        self.params.cop_intercept + self.params.cop_lwt_minus_oat_coeff * (lwt - oat).max(0.0)
    }

    fn thermal_for_energies(&self, energies: &[f64], time_step: usize, elec_in_kwh: f64, losses: &[f64]) -> Vec<f64> {
        if elec_in_kwh <= 0.0 {
            return vec![0.0; energies.len()];
        }
        let load = self.params.load_kwh[time_step];
        let oat = self.params.oat_f[time_step];
        let capacity_kwh_per_k = self.capacity_kwh_per_k();
        let feedback = elec_in_kwh * self.params.cop_lwt_minus_oat_coeff * 0.5 * (1.8 / capacity_kwh_per_k);
        energies
            .iter()
            .zip(losses)
            .map(|(&energy, &loss)| {
                let load_losses = load + loss;
                let cop_at_start = self.cop_at(oat, self.expected_lwt_for_energy(energy, 0.0));
                let heat_to_store = if feedback >= 1.0 {
                    0.0
                } else {
                    (elec_in_kwh * cop_at_start - load_losses) / (1.0 - feedback)
                };
                let heat_to_store = heat_to_store
                    .max(self.min_state_energy - energy)
                    .min(self.max_state_energy - energy);
                elec_in_kwh * self.cop_at(oat, self.expected_lwt_for_energy(energy, heat_to_store))
            })
            .collect()
    }

    /// Minutes of the step spent coming online before full power.
    ///
    /// Mode 1 is already on, so it pays nothing. Mode 0 pays `hp_turn_on_minutes`. With
    /// tracking off, hour 0 still follows `hp_currently_on`. Every later hour pays half of
    /// `hp_turn_on_minutes`, because the previous step's mode is unknown.
    pub fn turn_on_minutes(&self, time_step: usize, mode: i32) -> f64 {
        let full = self.params.hp_turn_on_minutes as f64;
        if !self.params.heat_pump_mode_tracking_enabled {
            if time_step == 0 {
                return if self.params.hp_currently_on { 0.0 } else { full };
            }
            return full / 2.0;
        }
        if mode != 0 {
            0.0
        } else {
            full
        }
    }

    pub fn max_hp_elec_in_kwh(&self, time_step: usize, turn_on_minutes: f64) -> f64 {
        let dt = self.params.timestep_duration_hours[time_step];
        let running = 1.0 - py::min(turn_on_minutes, dt * 60.0) / (dt * 60.0);
        running * self.params.hp_max_kw_elec * dt
    }

    fn max_hp_for_energies(&self, energies: &[f64], time_step: usize, mode: i32, losses: &[f64]) -> Vec<f64> {
        let max_hp_elec_in = self.max_hp_elec_in_kwh(time_step, self.turn_on_minutes(time_step, mode));
        self.thermal_for_energies(energies, time_step, max_hp_elec_in, losses)
    }

    /// Floor discharge below -0.25 kWh; otherwise take the nearest 0.1 kWh grid point.
    fn discrete_heat_to_store_index(&self, desired: &[f64]) -> Vec<usize> {
        let grid = &self.heat_to_store_discretized;
        desired
            .iter()
            .map(|&d| {
                if d < -NET_HEAT_TO_STORE_MIN_DISCHARGE_KWH {
                    searchsorted_right(grid, d).saturating_sub(1)
                } else {
                    self.nearest_grid_index(d)
                }
            })
            .collect()
    }

    /// `np.abs(grid - value).argmin()`: the first grid point nearest `value`. The grid ascends, so
    /// only the points on either side of `value` can be nearest. With the house deficit on this
    /// runs for every edge, where a scan of the whole grid took most of `create_edges`.
    fn nearest_grid_index(&self, value: f64) -> usize {
        let grid = &self.heat_to_store_discretized;
        let above = searchsorted_left(grid, value).min(grid.len() - 1);
        py::min_by_key(above.saturating_sub(1)..=above, |&i| (grid[i] - value).abs()).unwrap()
    }

    fn cached_fill_to_full_action(&self, state: &St) -> Option<usize> {
        if let Some(cached) = self.fill_to_full_action_by_state.lock().unwrap().get(&state.index) {
            return *cached;
        }
        let desired = self.max_state_energy - state.energy;
        let mut fill_action = None;
        if desired > 0.0 {
            let mut idx = self.nearest_grid_index(desired) as i64;
            while idx >= 0 {
                let heat = self.heat_to_store_discretized[idx as usize];
                if heat <= 0.0 {
                    break;
                }
                let candidate = &self.action_space[idx as usize];
                let successor = self.closest_state(&self.next_state(state, candidate, 0), Some(state), Some(candidate));
                if successor.energy <= self.max_state_energy {
                    fill_action = Some(candidate.index);
                    break;
                }
                idx -= 1;
            }
        }
        self.fill_to_full_action_by_state
            .lock()
            .unwrap()
            .insert(state.index, fill_action);
        fill_action
    }

    /// One pass per distinct hour and mode over every state. Hours that share duration, load,
    /// outdoor temperature, and forced on/off reuse the same result. Fill-to-full walks the
    /// tank model, once per state.
    fn build_available_actions_cache(&self) -> Vec<HourActions> {
        self.fill_to_full_action_by_state.lock().unwrap().clear();
        let mut cache: Vec<HourActions> = Vec::new();
        let states = &self.state_space;
        let energies = &self.state_energies;
        let actions = &self.action_space;
        let forced_on: Vec<usize> = self.params.hp_forced_on_steps.iter().map(|&s| s as usize).collect();
        let forced_off: Vec<usize> = self.params.hp_forced_off_steps.iter().map(|&s| s as usize).collect();
        let mut hours: Vec<(HourKey, HourActions)> = Vec::new();
        const ABSENT: i64 = -1;

        for time_step in 0..self.params.horizon {
            let dt = self.params.timestep_duration_hours[time_step];
            let load = self.params.load_kwh[time_step];
            // None: both modes are built and do not depend on hp_currently_on.
            // Some: tracking is off, so the single mode-1 slice pays this many turn-on minutes.
            let collapsed_turn_on =
                (!self.params.heat_pump_mode_tracking_enabled).then(|| self.turn_on_minutes(time_step, 1));
            let hour_key: HourKey = (
                dt,
                load,
                self.params.oat_f[time_step],
                forced_on.contains(&time_step),
                forced_off.contains(&time_step),
                collapsed_turn_on,
            );
            if let Some((_, cached_hour)) = hours.iter().find(|(key, _)| *key == hour_key) {
                cache.push(cached_hour.clone());
                continue;
            }

            let losses = self.losses_for_energies(energies, dt);
            let heat_to_full: Vec<f64> = energies.iter().map(|e| self.max_state_energy - e).collect();
            let mut by_state_and_mode: HashMap<(i64, i32), OfferedActions> = HashMap::new();
            let is_forced_off = forced_off.contains(&time_step);
            let include_off = !forced_on.contains(&time_step);
            let off_idx = include_off.then(|| {
                let desired: Vec<f64> = losses.iter().map(|l| 0.0 - load - l).collect();
                self.discrete_heat_to_store_index(&desired)
            });

            let track = self.params.heat_pump_mode_tracking_enabled;
            let modes: &[i32] = if track { &[0, 1] } else { &[1] };
            for &mode in modes {
                let started_cold = if track {
                    mode == 0
                } else {
                    time_step == 0 && !self.params.hp_currently_on
                };
                let max_hp = self.max_hp_for_energies(energies, time_step, mode, &losses);
                let min_short = if started_cold && self.params.hp_min_kw_elec > 0.0 {
                    MinShort::PerState(self.thermal_for_energies(
                        energies,
                        time_step,
                        self.params.hp_min_kw_elec * dt,
                        &losses,
                    ))
                } else {
                    MinShort::Zero
                };
                let hp_for_full: Vec<f64> = heat_to_full.iter().zip(&losses).map(|(h, l)| h + load + l).collect();
                let (include_on, fill_mask): (Vec<bool>, Vec<bool>) = if is_forced_off {
                    (vec![false; states.len()], vec![false; states.len()])
                } else {
                    let include_on: Vec<bool> = hp_for_full.iter().zip(&max_hp).map(|(h, m)| h >= m).collect();
                    let fill_mask = (0..states.len())
                        .map(|i| {
                            let min_short_i = match &min_short {
                                MinShort::Zero => 0.0,
                                MinShort::PerState(values) => values[i],
                            };
                            !include_on[i]
                                && heat_to_full[i] > 0.0
                                && hp_for_full[i] > 0.0
                                && hp_for_full[i] >= min_short_i
                        })
                        .collect();
                    (include_on, fill_mask)
                };
                let on_idx = include_on.iter().any(|&x| x).then(|| {
                    let desired: Vec<f64> = max_hp.iter().zip(&losses).map(|(m, l)| m - load - l).collect();
                    self.discrete_heat_to_store_index(&desired)
                });

                let mut fill_index_by_state: HashMap<usize, usize> = HashMap::new();
                for i in (0..states.len()).filter(|&i| fill_mask[i]) {
                    let state = &states[i];
                    let Some(fill_action) = self.cached_fill_to_full_action(state) else {
                        continue;
                    };
                    if let MinShort::PerState(values) = &min_short {
                        if values[i] > 0.0 && self.hp_heat_out_kwh(state, &actions[fill_action], time_step) < values[i]
                        {
                            continue;
                        }
                    }
                    fill_index_by_state.insert(i, fill_action);
                }

                let mut intern: HashMap<(i64, i64, i64), OfferedActions> = HashMap::new();
                for (i, state) in states.iter().enumerate() {
                    let oi = off_idx.as_ref().map_or(ABSENT, |codes| codes[i] as i64);
                    let mut ai = match &on_idx {
                        Some(codes) if include_on[i] => codes[i] as i64,
                        _ => ABSENT,
                    };
                    if ai == oi {
                        ai = ABSENT;
                    }
                    let mut fi = fill_index_by_state.get(&i).map_or(ABSENT, |&f| f as i64);
                    if fi == oi || fi == ai {
                        fi = ABSENT;
                    }
                    let result = intern
                        .entry((oi, ai, fi))
                        .or_insert_with(|| {
                            let (next_off, next_on, next_fill) = if track { (0, 1, 0) } else { (1, 1, 1) };
                            let mut chosen = Vec::new();
                            if oi >= 0 {
                                chosen.push((actions[oi as usize].clone(), next_off));
                            }
                            if ai >= 0 {
                                chosen.push((actions[ai as usize].clone(), next_on));
                            }
                            if fi >= 0 {
                                chosen.push((actions[fi as usize].clone(), next_fill));
                            }
                            Arc::new(chosen)
                        })
                        .clone();
                    by_state_and_mode.insert((state.index, mode), result);
                }
            }

            let by_state_and_mode = Arc::new(by_state_and_mode);
            hours.push((hour_key, by_state_and_mode.clone()));
            cache.push(by_state_and_mode);
        }
        cache
    }

    /// D' = D + load - house heat, before clipping to `[0, D_max]`.
    pub fn next_deficit_kwh(&self, deficit_kwh: f64, action: &Act, time_step: usize) -> f64 {
        match action.house_heat_kwh {
            None => deficit_kwh,
            Some(house) => deficit_kwh + self.params.load_kwh[time_step] - house,
        }
    }

    /// The last deficit level, D_max.
    fn last_deficit_level_kwh(&self) -> f64 {
        self.deficit_levels_kwh[self.deficit_levels_kwh.len() - 1]
    }

    /// The heat clipped at D_max, charged as unmet load: the house keeps cooling past D_max, so
    /// capping the deficit must not be free (see `docs/house_thermal_mass.md`).
    pub fn clipped_heat_cost(&self, deficit_index: usize, action: &Act, time_step: usize) -> f64 {
        if !self.params.deficit_enabled || !self.params.unmet_load_penalty_enabled {
            return 0.0;
        }
        let next_deficit = self.next_deficit_kwh(self.deficit_levels_kwh[deficit_index], action, time_step);
        let clipped_kwh = py::max(0.0, next_deficit - self.last_deficit_level_kwh());
        self.params.unmet_load_penalty_weight * self.max_heat_price_kwh * clipped_kwh
    }

    /// Discomfort of the deficit D' reached at the end of the step, for the step's duration:
    /// `p_max * (v * D' + w * D'^2 / D_max)` per hour.
    ///
    /// The linear term (v, the holding cost) makes even the first kWh cost something, so that
    /// the FLO fills the tank first and borrows from the house only when the tank cannot do it:
    /// a buffer for loads above the forecast, not storage to plan on. Borrowing a kWh for h
    /// hours costs h * v times the max heat price. The quadratic term (w) keeps a margin below
    /// D_max: holding one more kWh at D_max for an hour costs 2w more. D' is the exact (clipped)
    /// deficit, not its levels.
    pub fn comfort_cost(&self, deficit_index: usize, action: &Act, time_step: usize) -> f64 {
        let holding = self.params.deficit_holding_cost_weight;
        let weight = self.params.comfort_cost_weight;
        if !self.params.deficit_enabled || (holding == 0.0 && weight == 0.0) {
            return 0.0;
        }
        let d_max = self.last_deficit_level_kwh();
        let next_deficit = self.next_deficit_kwh(self.deficit_levels_kwh[deficit_index], action, time_step);
        let d = py::min(py::max(next_deficit, 0.0), d_max);
        let hours = self.params.timestep_duration_hours[time_step];
        self.max_heat_price_kwh * (holding * d + weight * d * d / d_max) * hours
    }

    /// Supply water temperature the house sees in the step (°F).
    ///
    /// Heat pump running: its expected leaving-water temperature. Tank discharging: the
    /// kWh-weighted temperature of the water drawn from the top, which gives the edge's constant
    /// heat call heat exactly since that heat is linear in SWT.
    pub fn edge_swt_f(&self, state: &St, action: &Act, time_step: usize) -> f64 {
        let key = (
            state.index,
            action.index,
            self.transition_variant(state, action, time_step),
        );
        if let Some(cached) = self.swt_cache.lock().unwrap().get(&key) {
            return *cached;
        }
        let swt = if action.heat_to_store_kwh >= 0.0 {
            self.expected_lwt_f(state, action.heat_to_store_kwh)
        } else {
            let drawn = self.discharge_drawn(state, action, time_step);
            let supplied = python_sum(drawn.iter().map(|&(_, kwh)| kwh));
            if supplied > 0.0 {
                python_sum(drawn.iter().map(|&(temp, kwh)| temp * kwh)) / supplied
            } else {
                state.top_temp
            }
        };
        self.swt_cache.lock().unwrap().insert(key, swt);
        swt
    }

    /// Heat the house takes in the step, in heat pump thermal kWh like `load_kwh`.
    ///
    /// In constant heat call the house takes Q_chc(SWT), but never more than the load plus the
    /// deficit it is owed: once at setpoint, the thermostats stop calling constantly.
    fn house_heat_kwh(&self, state: &St, action: &Act, time_step: usize, deficit_kwh: f64) -> f64 {
        let load = self.params.load_kwh[time_step];
        if !self.params.deficit_enabled {
            return load;
        }
        let dt = self.params.timestep_duration_hours[time_step];
        let chc = self.params.chc_heat_kwh(self.edge_swt_f(state, action, time_step), dt);
        py::max(0.0, py::min(chc, load + deficit_kwh))
    }

    /// Leaving-water temperature (°F) averaged across the step: the midpoint bulk temperature
    /// plus half the lift.
    pub fn expected_lwt_f(&self, state: &St, heat_to_store_kwh: f64) -> f64 {
        let capacity_kwh_per_k = self.capacity_kwh_per_k();
        let end_energy = py::min(
            py::max(state.energy + heat_to_store_kwh, self.min_state_energy),
            self.max_state_energy,
        );
        let start_f = kelvin_to_fahrenheit(state.energy / capacity_kwh_per_k);
        let end_f = kelvin_to_fahrenheit(end_energy / capacity_kwh_per_k);
        (start_f + end_f) / 2.0 + self.params.hp_constant_lift_f / 2.0
    }

    pub fn hp_heat_out_kwh(&self, state: &St, action: &Act, time_step: usize) -> f64 {
        let load = action.house_heat_kwh.unwrap_or(self.params.load_kwh[time_step]);
        let losses = self.losses_kwh(state, time_step);
        py::max(0.0, load + losses + action.heat_to_store_kwh)
    }

    pub fn losses_kwh(&self, state: &St, time_step: usize) -> f64 {
        let dt = self.params.timestep_duration_hours[time_step];
        self.params.storage_losses_percent / 100.0 * (state.energy - self.min_state_energy) * dt
    }

    /// Thermal kWh from `elec_in_kwh` at the COP of the tank's average temperature over the
    /// step. Stored heat warms the tank and lowers the COP, which lowers how much heat that
    /// electricity stores; the two are solved together, inside the tank's energy bounds.
    fn thermal_kwh_for_elec_in(&self, state: &St, time_step: usize, elec_in_kwh: f64) -> f64 {
        if elec_in_kwh <= 0.0 {
            return 0.0;
        }
        let load_losses = self.params.load_kwh[time_step] + self.losses_kwh(state, time_step);
        let cop_at_start = self
            .params
            .COP(self.params.oat_f[time_step], self.expected_lwt_f(state, 0.0));
        let capacity_kwh_per_k = self.capacity_kwh_per_k();
        // A stored kWh raises the average bulk by half of 1.8°F per kWh/K, and COP moves with that.
        let feedback = elec_in_kwh * self.params.cop_lwt_minus_oat_coeff * 0.5 * (1.8 / capacity_kwh_per_k);
        let heat_to_store = if feedback >= 1.0 {
            0.0
        } else {
            (elec_in_kwh * cop_at_start - load_losses) / (1.0 - feedback)
        };
        let heat_to_store = py::min(
            py::max(heat_to_store, self.min_state_energy - state.energy),
            self.max_state_energy - state.energy,
        );
        let lwt = self.expected_lwt_f(state, heat_to_store);
        elec_in_kwh * self.params.COP(self.params.oat_f[time_step], lwt)
    }

    fn max_hp_heat_out_kwh(&self, state: &St, time_step: usize, mode: i32) -> f64 {
        let max_hp_elec_in = self.max_hp_elec_in_kwh(time_step, self.turn_on_minutes(time_step, mode));
        self.thermal_kwh_for_elec_in(state, time_step, max_hp_elec_in)
    }

    pub fn usable_energy_kwh(&self, state: &St, rswt: f64) -> f64 {
        let mut total = 0.0;
        for temp in self.temps_by_layer(state) {
            if temp <= rswt {
                break;
            }
            total += self.layer_kwh_per_f() * (temp - rswt);
        }
        total
    }

    pub fn max_usable_energy_kwh(&self, rswt: f64) -> f64 {
        let t = self.params.max_tank_temp_f;
        let n = self.params.num_layers;
        let full = St::build(t, t, t, n, n, &self.params, -1);
        self.usable_energy_kwh(&full, rswt)
    }

    pub fn terminal_end_window_stats(&self) -> (f64, f64) {
        let window = self.params.terminal_cost_end_window_hours;
        let h = self.params.horizon;
        let start = (h as i64 - window).max(0) as usize;
        let prices_kwh: Vec<f64> = self.params.elec_price_mwh[start..h]
            .iter()
            .map(|p| p / 1000.0)
            .collect();
        let p_ref = median_kwh(&prices_kwh);
        // The tank is held above the supply temperature, so replacement heat leaves at that
        // temperature plus lift.
        let cops: Vec<f64> = (start..h)
            .map(|t| {
                self.params.COP(
                    self.params.oat_f[t],
                    self.params.rswt_f[t] + self.params.hp_constant_lift_f,
                )
            })
            .collect();
        let cop_bar = python_sum(cops.iter().copied()) / cops.len() as f64;
        (p_ref, cop_bar)
    }

    /// The price of refilling the usable heat `state` lacks against a full tank; `None` prices
    /// an empty tank.
    pub fn terminal_node_cost_of(&self, state: Option<&St>) -> f64 {
        if !self.params.terminal_cost_enabled {
            return 0.0;
        }
        let rswt = self.params.rswt_f[self.params.horizon - 1];
        let (p_ref, cop_bar) = self.terminal_end_window_stats();
        let e_max = self.max_usable_energy_kwh(rswt);
        let usable_gap = match state {
            None => e_max,
            Some(state) => py::max(0.0, e_max - self.usable_energy_kwh(state, rswt)),
        };
        p_ref / cop_bar * usable_gap
    }

    pub fn terminal_cost_full(&self) -> f64 {
        self.terminal_node_cost_of(None)
    }

    pub fn temps_by_layer(&self, state: &St) -> Vec<f64> {
        let n = self.params.num_layers;
        let (th1, th2) = (state.thermocline1, state.thermocline2);
        let mut temps = Vec::with_capacity(n.max(0) as usize);
        temps.extend(std::iter::repeat_n(state.top_temp, th1.max(0) as usize));
        temps.extend(std::iter::repeat_n(state.middle_temp, (th2 - th1).max(0) as usize));
        temps.extend(std::iter::repeat_n(state.bottom_temp, (n - th2).max(0) as usize));
        temps
    }

    /// Same winner as `min` over state distance, energy gap, then hotter top, then earlier
    /// index.
    fn closest_state_index(&self, state: &St, indices: &[usize]) -> usize {
        if indices.len() == 1 {
            return indices[0];
        }
        let predicted = self.temps_by_layer(state);
        let mut row_gap = vec![0.0; predicted.len()];
        py::min_by_key(indices.iter().copied(), |&idx| {
            let row = self.layer_row(idx);
            for (gap, (a, b)) in row_gap.iter_mut().zip(row.iter().zip(&predicted)) {
                *gap = (a - b).abs();
            }
            let distance = numpy_sum(&row_gap);
            let energy_gap = (self.state_energies[idx] - state.energy).abs();
            let top_temp = row[0];
            LexKey([distance, energy_gap, -top_temp, idx as f64])
        })
        .unwrap()
    }

    fn other_side_state(&self, predicted: &St, target: f64, above: bool, from_state: &St, action: &Act) -> Option<St> {
        let candidates: Vec<&St> = if above {
            let mut max_energy = target + OTHER_SIDE_MAX_WINDOW_KWH;
            if action.heat_to_store_kwh > 0.0 {
                max_energy = py::min(max_energy, self.max_state_energy);
            } else if action.heat_to_store_kwh < 0.0 {
                max_energy = py::min(max_energy, from_state.energy);
            }
            self.state_space
                .iter()
                .filter(|c| target < c.energy && c.energy <= max_energy)
                .collect()
        } else {
            let min_energy = target - OTHER_SIDE_MAX_WINDOW_KWH;
            self.state_space
                .iter()
                .filter(|c| min_energy <= c.energy && c.energy < target)
                .collect()
        };
        if candidates.is_empty() {
            return None;
        }
        py::min_by_key(candidates, |candidate| {
            LexKey([
                ((candidate.energy - target).abs() / 0.5).ceil(),
                self.state_distance(predicted, candidate),
                (candidate.energy - target).abs(),
                -candidate.top_temp,
            ])
        })
        .cloned()
    }

    pub fn deliverable_discharge_kwh(&self, state: &St, energy_kwh: f64, load_bucket: usize) -> f64 {
        python_sum(
            self.drawn_layer_heat(state, energy_kwh, load_bucket)
                .into_iter()
                .map(|(_, supplied)| supplied),
        )
    }

    fn layer_kwh_per_f(&self) -> f64 {
        self.params.storage_volume_gallons * 3.785 / self.params.num_layers as f64 * 4.187 / 3600.0 * 5.0 / 9.0
    }

    /// `(temperature °F, kWh supplied)` for water drawn from the top toward `energy_kwh`. Each
    /// layer returns to the bottom at its RWT and can be drawn again; the draw stops when the
    /// next water can give no heat, or after a full pass that supplies less than
    /// `MIN_DRAW_PASS_KWH`.
    fn drawn_layer_heat(&self, state: &St, energy_kwh: f64, load_bucket: usize) -> Vec<(f64, f64)> {
        let layer_kwh_per_f = self.layer_kwh_per_f();
        let mut layers = self.temps_by_layer(state);
        let mut drawn = Vec::new();
        let mut remaining_kwh = energy_kwh;
        while remaining_kwh > 1e-9 {
            let remaining_at_pass_start = remaining_kwh;
            let mut returned = Vec::with_capacity(layers.len());
            for &temp in &layers {
                let rwt = self.params.rwt(temp, load_bucket);
                let layer_kwh = layer_kwh_per_f * (temp - rwt);
                if layer_kwh <= 0.0 {
                    return drawn;
                }
                let supplied_kwh = py::min(remaining_kwh, layer_kwh);
                drawn.push((temp, supplied_kwh));
                remaining_kwh -= supplied_kwh;
                if remaining_kwh <= 1e-9 {
                    return drawn;
                }
                returned.push(rwt);
            }
            if remaining_at_pass_start - remaining_kwh < MIN_DRAW_PASS_KWH {
                return drawn;
            }
            layers = returned;
        }
        drawn
    }

    pub fn short_cycle_penalty(&self, state: &St, action: &Act, time_step: usize, mode: i32, deficit: usize) -> f64 {
        if !self.params.short_cycle_penalty_enabled || mode != 0 {
            return 0.0;
        }
        for (cached_action, next_mode) in self.get_available_actions(state, time_step, mode, deficit).iter() {
            if cached_action == action {
                if *next_mode != 0 {
                    return 0.0;
                }
                break;
            }
        }
        let heat_from_hp = self.hp_heat_out_kwh(state, action, time_step);
        if heat_from_hp <= 0.15 {
            return 0.0;
        }
        let max_hp_heat_out = self.max_hp_heat_out_kwh(state, time_step, 0);
        if max_hp_heat_out <= 1e-9 {
            return 0.0;
        }
        let fraction = py::min(1.0, heat_from_hp / max_hp_heat_out);
        self.horizon_median_elec_price_kwh * self.params.short_cycle_penalty_weight * (1.0 - fraction)
    }

    fn compute_difference_with_plans(&mut self) {
        let p = &self.params;
        let current_node_energy = St::build(
            p.initial_top_temp,
            p.initial_middle_temp,
            p.initial_bottom_temp,
            p.initial_thermocline1,
            p.initial_thermocline2,
            p,
            -1,
        )
        .energy;
        if let Some(previous) = p.previous_estimate_storage_kwh_now {
            self.storage_difference_with_plan_kwh = Some(py::round_ndigits((current_node_energy - previous).abs(), 2));
        }
        if let Some(previous) = p.previous_estimate_elec_price_mwh_now {
            self.first_hour_price_difference_mwh = Some(py::round_ndigits((p.elec_price_mwh[0] - previous).abs(), 2));
        }
    }

    pub fn stability_penalty(&self, time_step: usize, hp_kwh_el: f64) -> f64 {
        let p = &self.params;
        if !p.stability_penalty_enabled {
            return 0.0;
        }
        let (Some(previous_plan), Some(_), Some(_)) = (
            &p.previous_plan_hp_kwh_el_list,
            p.previous_estimate_storage_kwh_now,
            p.previous_estimate_elec_price_mwh_now,
        ) else {
            return 0.0;
        };
        if time_step >= previous_plan.len() {
            return 0.0;
        }
        let elapsed_hours = python_sum(p.timestep_duration_hours[..time_step].iter().copied());
        if elapsed_hours >= p.stability_penalty_horizon_hours as f64 {
            return 0.0;
        }
        if self.storage_difference_with_plan_kwh.unwrap() >= p.stability_penalty_threshold_kwh {
            return 0.0;
        }
        if self.first_hour_price_difference_mwh.unwrap() >= p.stability_penalty_threshold_price_mwh {
            return 0.0;
        }
        let duration_of_this_time_step = p.timestep_duration_hours[time_step];
        let duration_of_first_time_step = p.timestep_duration_hours[0];
        let previous_plan_for_this_time_step = if time_step == 0 {
            previous_plan[0]
        } else {
            ((duration_of_this_time_step - duration_of_first_time_step) * previous_plan[time_step - 1]
                + duration_of_first_time_step * previous_plan[time_step])
                / duration_of_this_time_step
        };
        self.horizon_median_elec_price_kwh
            * p.stability_penalty_weight
            * p.stability_penalty_decay.powf(elapsed_hours)
            * (hp_kwh_el - previous_plan_for_this_time_step).abs()
    }

    pub fn rswt_penalty(&self, state: &St, next_state: &St, action: &Act, time_step: usize) -> f64 {
        if !self.rswt_applies(state, next_state, action, time_step) {
            return 0.0;
        }
        let drawn = self.discharge_drawn(state, action, time_step);
        self.rswt_shortfall_penalty(&self.rswt_layers(&drawn, state, action, time_step), time_step)
    }

    fn rswt_applies(&self, state: &St, next_state: &St, action: &Act, time_step: usize) -> bool {
        // The house deficit replaces the RSWT penalty.
        if !self.params.rswt_penalty_enabled || self.params.deficit_enabled {
            return false;
        }
        if action.heat_to_store_kwh >= 0.0 || self.params.load_kwh[time_step] <= 0.0 {
            return false;
        }
        let rswt = self.params.rswt_f[time_step];
        !(state.top_temp >= rswt && next_state.top_temp >= rswt)
    }

    /// Layers the load would have drawn at RSWT, for the water `drawn` from the top. Counting
    /// layers at RSWT rather than layers drawn keeps lukewarm water, which gives little heat
    /// per layer and is drawn many times over, from weighing more than colder water.
    fn rswt_layers(&self, drawn: &[(f64, f64)], state: &St, action: &Act, time_step: usize) -> Vec<(f64, f64)> {
        let rswt = self.params.rswt_f[time_step];
        let load_bucket = self.transition_variant(state, action, time_step);
        let rswt_layer_kwh = self.layer_kwh_per_f() * (rswt - self.params.rwt(rswt, load_bucket));
        if rswt_layer_kwh <= 0.0 {
            return Vec::new();
        }
        drawn
            .iter()
            .map(|&(temp, supplied_kwh)| (temp, supplied_kwh / rswt_layer_kwh))
            .collect()
    }

    fn rswt_shortfall_penalty(&self, layers: &[(f64, f64)], time_step: usize) -> f64 {
        let p = &self.params;
        let rswt = p.rswt_f[time_step];
        let max_hour = p.rswt_penalty_decay_max_hour as f64;
        let elapsed_hours = python_sum(p.timestep_duration_hours[..time_step].iter().copied());
        let layer_gallons = p.storage_volume_gallons / p.num_layers as f64;
        let shortfall = python_sum(layers.iter().map(|&(temp, fraction)| {
            fraction * layer_gallons * py::max(0.0, (p.rswt_penalty_exponent_rate * (rswt - temp)).exp() - 1.0)
        }));
        self.horizon_median_elec_price_kwh
            * p.rswt_penalty_decay.powf(max_hour - py::min(elapsed_hours, max_hour))
            * p.rswt_penalty_weight
            * shortfall
    }

    fn discharge_drawn(&self, state: &St, action: &Act, time_step: usize) -> Vec<(f64, f64)> {
        if action.heat_to_store_kwh >= 0.0 {
            return Vec::new();
        }
        self.drawn_layer_heat(
            state,
            -action.heat_to_store_kwh,
            self.transition_variant(state, action, time_step),
        )
    }

    /// Load the storage is credited with supplying but cannot: a discharge that would end below
    /// the coldest grid state, or heat the water drawn from the top cannot give.
    pub fn unmet_load_penalty(&self, state: &St, next_state: &St, action: &Act, time_step: usize) -> f64 {
        let deliverable = python_sum(
            self.discharge_drawn(state, action, time_step)
                .into_iter()
                .map(|(_, supplied)| supplied),
        );
        self.unmet_load_value(state, next_state, action, time_step, deliverable)
    }

    fn unmet_load_value(&self, state: &St, next_state: &St, action: &Act, time_step: usize, deliverable: f64) -> f64 {
        if !self.params.unmet_load_penalty_enabled || action.heat_to_store_kwh >= 0.0 {
            return 0.0;
        }
        let losses = self.losses_kwh(state, time_step);
        let requested = -action.heat_to_store_kwh;
        let undeliverable = py::max(0.0, requested - losses - deliverable);
        let unmet_load_kwh = if undeliverable > 0.0 {
            undeliverable
        } else {
            let target = state.energy + action.heat_to_store_kwh;
            if target >= self.lowest_state_energy {
                return 0.0;
            }
            py::max(0.0, next_state.energy - target - losses)
        };
        self.params.unmet_load_penalty_weight * self.max_heat_price_kwh * unmet_load_kwh
    }
}

/// A `min` key compared as a Python tuple of floats.
#[derive(PartialEq)]
struct LexKey<const N: usize>([f64; N]);

impl<const N: usize> PartialOrd for LexKey<N> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        use std::cmp::Ordering;
        if self.0 == other.0 {
            Some(Ordering::Equal)
        } else if py::tuple_lt(&self.0, &other.0) {
            Some(Ordering::Less)
        } else {
            Some(Ordering::Greater)
        }
    }
}

impl Asset for HeatPumpWaterTankAsset {
    type S = St;
    type A = Act;
    type P = HeatPumpWaterTankParams;
    type Terms = HeatPumpWaterTankEdgeTerms;
    type MatrixParams = HeatPumpWaterTankTransitionMatrixParams;

    fn name(&self) -> &str {
        "heat_pump_water_tank"
    }

    fn params(&self) -> &HeatPumpWaterTankParams {
        &self.params
    }

    fn state_space(&self) -> &[St] {
        &self.state_space
    }

    fn action_space(&self) -> &[Act] {
        &self.action_space
    }

    /// 0: the heat pump was off at the end of the previous step. 1: it ran at this step's full
    /// available power through the previous step. With tracking off the graph keeps only
    /// mode 1, so it is about half as large.
    fn get_modes(&self) -> Vec<i32> {
        if !self.params.heat_pump_mode_tracking_enabled {
            return vec![1];
        }
        vec![0, 1]
    }

    fn initial_mode(&self) -> i32 {
        if !self.params.heat_pump_mode_tracking_enabled || self.params.hp_currently_on {
            1
        } else {
            0
        }
    }

    /// 0, step, 2*step, ..., deficit_max_kwh (see `docs/house_thermal_mass.md`). With the deficit
    /// off the graph keeps only level 0, so it is unchanged.
    fn get_deficit_levels_kwh(&self) -> Vec<f64> {
        let d_max = match self.params.deficit_max_kwh {
            Some(d_max) if self.params.deficit_enabled => d_max,
            _ => return vec![0.0],
        };
        let step = self.params.deficit_step_kwh;
        let mut levels: Vec<f64> = (0..=(d_max / step + 1e-9) as i64).map(|i| i as f64 * step).collect();
        if d_max - levels[levels.len() - 1] > 1e-9 {
            levels.push(d_max);
        }
        levels
    }

    fn initial_deficit_index(&self) -> usize {
        let levels = self.get_deficit_levels_kwh();
        py::min_by_key(0..levels.len(), |&i| {
            (levels[i] - self.params.initial_deficit_kwh).abs()
        })
        .unwrap()
    }

    /// The two deficit levels around D', weighted so that their average is D' (as the tank states
    /// are). D' is clipped to `[0, D_max]` first.
    fn deficit_successors(
        &self,
        _state: &St,
        deficit_index: usize,
        action: &Act,
        time_step: usize,
    ) -> Vec<(usize, f64)> {
        let levels = &self.deficit_levels_kwh;
        if levels.len() == 1 {
            return vec![(0, 1.0)];
        }
        let target = self.next_deficit_kwh(levels[deficit_index], action, time_step);
        let target = py::min(py::max(target, levels[0]), self.last_deficit_level_kwh());
        let upper = levels.iter().position(|&level| level >= target - 1e-9).unwrap();
        if (levels[upper] - target).abs() < 1e-9 {
            return vec![(upper, 1.0)];
        }
        let lower = upper - 1;
        let upper_weight = (target - levels[lower]) / (levels[upper] - levels[lower]);
        vec![(lower, 1.0 - upper_weight), (upper, upper_weight)]
    }

    /// Cost of the deficit on an edge: the heat clipped at D_max plus the comfort cost.
    fn deficit_cost(&self, _state: &St, deficit_index: usize, action: &Act, time_step: usize) -> f64 {
        self.clipped_heat_cost(deficit_index, action, time_step) + self.comfort_cost(deficit_index, action, time_step)
    }

    /// The cached actions assume the house takes the load. With the deficit on, the house takes
    /// `house_heat_kwh` instead: the off and on actions shift by the difference, so the heat pump
    /// still makes zero or its max, and fill-to-full keeps its target. When that target then takes
    /// more than the heat pump's max, because the house also takes the deficit it is owed, the on
    /// action is offered instead. Each action returned carries the house heat of its edge.
    fn get_available_actions(&self, state: &St, time_step: usize, mode: i32, deficit: usize) -> Cow<'_, [(Act, i32)]> {
        let cached: &[(Act, i32)] = &self.available_actions_cache[time_step][&(state.index, mode)];
        if !self.params.deficit_enabled {
            return Cow::Borrowed(cached);
        }
        let deficit_kwh = self.deficit_levels_kwh[deficit];
        let load = self.params.load_kwh[time_step];
        let fill = self
            .fill_to_full_action_by_state
            .lock()
            .unwrap()
            .get(&state.index)
            .copied()
            .flatten();
        let mut available: Vec<(Act, i32)> = Vec::with_capacity(cached.len());
        for &(ref action, next_mode) in cached {
            let (mut action, mut next_mode) = (action, next_mode);
            let mut house = self.house_heat_kwh(state, action, time_step, deficit_kwh);
            let mut is_fill = fill == Some(action.index);
            if is_fill && house > load {
                let max_hp = self.max_hp_heat_out_kwh(state, time_step, mode);
                let losses = self.losses_kwh(state, time_step);
                if house + losses + action.heat_to_store_kwh > max_hp {
                    action = &self.action_space[self.discrete_heat_to_store_index(&[max_hp - load - losses])[0]];
                    house = self.house_heat_kwh(state, action, time_step, deficit_kwh);
                    (next_mode, is_fill) = (1, false);
                }
            }
            let index = if is_fill {
                action.index
            } else {
                self.discrete_heat_to_store_index(&[action.heat_to_store_kwh + load - house])[0]
            };
            if available.iter().any(|(a, m)| a.index == index && *m == next_mode) {
                continue;
            }
            let shifted = Act {
                house_heat_kwh: Some(house),
                ..self.action_space[index].clone()
            };
            available.push((shifted, next_mode));
        }
        Cow::Owned(available)
    }

    fn next_state(&self, state: &St, action: &Act, transition_variant: usize) -> St {
        self.model.next_state(state, action, transition_variant)
    }

    fn transition_matrix_variant_count(&self) -> usize {
        self.params.load_bucket_upper_kwh.len() + 1
    }

    fn action_uses_transition_variants(&self, action: &Act) -> bool {
        action.heat_to_store_kwh < -NET_HEAT_TO_STORE_MIN_DISCHARGE_KWH
    }

    fn transition_variant(&self, _state: &St, action: &Act, time_step: usize) -> usize {
        if !self.action_uses_transition_variants(action) {
            return 0;
        }
        let load = py::max(0.0, self.params.load_kwh[time_step]);
        for (i, &upper) in self.params.load_bucket_upper_kwh.iter().enumerate() {
            if load < upper {
                return i;
            }
        }
        self.params.load_bucket_upper_kwh.len()
    }

    fn closest_state(&self, state: &St, from_state: Option<&St>, action: Option<&Act>) -> St {
        let mut energy_window_kwh = 0.5;
        let target = state.energy;
        let mut indices = self.state_indices_within_energy(target, energy_window_kwh);
        while indices.is_empty() {
            if energy_window_kwh > 1.0 && 80.0 < state.top_temp && state.top_temp < 170.0 {
                self.logger.warning(&format!(
                    "No state within ±{} kWh of predicted state {state}",
                    py::float_repr(energy_window_kwh)
                ));
            }
            indices = self.state_indices_within_energy(target, energy_window_kwh);
            energy_window_kwh += 0.5;
        }

        if let (Some(from_state), Some(action)) = (from_state, action) {
            if action.heat_to_store_kwh < -NET_HEAT_TO_STORE_MIN_DISCHARGE_KWH {
                let colder_of = |indices: &[usize]| -> Vec<usize> {
                    indices
                        .iter()
                        .copied()
                        .filter(|&i| self.state_energies[i] < from_state.energy)
                        .collect()
                };
                let mut colder = colder_of(&indices);
                while colder.is_empty() && indices.len() < self.state_space.len() {
                    energy_window_kwh += 0.5;
                    indices = self.state_indices_within_energy(target, energy_window_kwh);
                    colder = colder_of(&indices);
                }
                if !colder.is_empty() {
                    indices = colder;
                }
            }
        }

        self.state_space[self.closest_state_index(state, &indices)].clone()
    }

    /// The closest state and a state on the other side of the predicted energy, weighted so
    /// that their average energy is the predicted energy.
    ///
    /// A discharge the tank cannot actually give (the water drawn from the top is at or below
    /// its return temperature before the requested heat is out) stays at the energy the tank
    /// model reaches. Matching the requested energy instead would land on a colder grid state
    /// that sheds the heat by growing the cold bottom and leaving the top untouched.
    fn successors(&self, state: &St, action: &Act, transition_variant: usize) -> Vec<(St, f64)> {
        let predicted = self.next_state(state, action, transition_variant);
        let closest = self.closest_state(&predicted, Some(state), Some(action));
        let requested_end = state.energy + action.heat_to_store_kwh;
        let mut target = requested_end;
        if action.heat_to_store_kwh < -NET_HEAT_TO_STORE_MIN_DISCHARGE_KWH {
            let deliverable = self.deliverable_discharge_kwh(state, -action.heat_to_store_kwh, transition_variant);
            if -action.heat_to_store_kwh - deliverable > 1e-6 {
                target = predicted.energy;
            }
        }
        if (closest.energy - target).abs() < 1e-6 {
            return vec![(closest, 1.0)];
        }
        let Some(other) = self.other_side_state(&predicted, target, closest.energy < target, state, action) else {
            return vec![(closest, 1.0)];
        };
        let (lower, upper) = if closest.energy < target {
            (closest, other)
        } else {
            (other, closest)
        };
        let upper_weight = (target - lower.energy) / (upper.energy - lower.energy);
        vec![(lower, 1.0 - upper_weight), (upper, upper_weight)]
    }

    fn rollout_quantity(&self, state: &St) -> Option<f64> {
        Some(state.energy)
    }

    fn state_distance(&self, state1: &St, state2: &St) -> f64 {
        let temps_1 = self.temps_by_layer(state1);
        let temps_2 = self.temps_by_layer(state2);
        python_sum(temps_1.iter().zip(&temps_2).map(|(a, b)| (a - b).abs()))
    }

    fn cost(&self, state: &St, next_state: &St, action: &Act, time_step: usize, mode: i32, deficit: usize) -> f64 {
        let terms = self.edge_terms(state, action, time_step, mode, deficit);
        self.cost_to_successor(&terms, state, next_state, action, time_step)
    }

    fn edge_terms(
        &self,
        state: &St,
        action: &Act,
        time_step: usize,
        mode: i32,
        deficit: usize,
    ) -> HeatPumpWaterTankEdgeTerms {
        let elec_used_kwh = self.elec_used_kwh(state, action, time_step);
        let drawn = self.discharge_drawn(state, action, time_step);
        HeatPumpWaterTankEdgeTerms {
            elec_used_kwh,
            energy_cost: self.params.elec_price_mwh[time_step] / 1000.0 * elec_used_kwh,
            stability_penalty: self.stability_penalty(time_step, elec_used_kwh),
            short_cycle_penalty: self.short_cycle_penalty(state, action, time_step, mode, deficit),
            rswt_layers: self.rswt_layers(&drawn, state, action, time_step),
            deliverable_kwh: python_sum(drawn.iter().map(|&(_, supplied)| supplied)),
        }
    }

    fn cost_to_successor(
        &self,
        terms: &HeatPumpWaterTankEdgeTerms,
        state: &St,
        next_state: &St,
        action: &Act,
        time_step: usize,
    ) -> f64 {
        let mut cost = terms.energy_cost;
        if self.rswt_applies(state, next_state, action, time_step) {
            cost += self.rswt_shortfall_penalty(&terms.rswt_layers, time_step);
        }
        cost += self.unmet_load_value(state, next_state, action, time_step, terms.deliverable_kwh);
        cost += terms.stability_penalty;
        cost += terms.short_cycle_penalty;
        cost
    }

    fn elec_used_kwh(&self, state: &St, action: &Act, time_step: usize) -> f64 {
        let cop = self.params.COP(
            self.params.oat_f[time_step],
            self.expected_lwt_f(state, action.heat_to_store_kwh),
        );
        self.hp_heat_out_kwh(state, action, time_step) / cop
    }

    fn initial_state(&self) -> St {
        let p = &self.params;
        St::build(
            p.initial_top_temp,
            p.initial_middle_temp,
            p.initial_bottom_temp,
            p.initial_thermocline1,
            p.initial_thermocline2,
            p,
            -1,
        )
    }

    fn transition_matrix_params(&self) -> HeatPumpWaterTankTransitionMatrixParams {
        HeatPumpWaterTankTransitionMatrixParams::from_asset_params(&self.params)
    }

    fn update_params(&mut self, params: HeatPumpWaterTankParams) {
        self.params = params.clone();
        self.model.params = params;
        self.on_params_updated();
    }

    fn allow_transition(&self, _state: &St, next_state: &St, action: &Act, _time_step: usize) -> bool {
        !(action.heat_to_store_kwh > 0.0 && next_state.energy > self.max_state_energy)
    }

    fn terminal_node_cost(&self, state: &St) -> f64 {
        self.terminal_node_cost_of(Some(state))
    }

    /// The deficit left at the end of the horizon, repaid at the tank's terminal price of heat.
    fn terminal_deficit_cost(&self, deficit_index: usize) -> f64 {
        if !self.params.terminal_cost_enabled || !self.params.deficit_enabled {
            return 0.0;
        }
        let (p_ref, cop_bar) = self.terminal_end_window_stats();
        p_ref / cop_bar * self.deficit_levels_kwh[deficit_index]
    }
}
