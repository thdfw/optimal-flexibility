//! The heat pump, the stratified tank, the distribution system, the forecasts and the penalty
//! knobs that one solve runs on.

use serde::Serialize;

use crate::graph_optimizer::assets::base::{resolve_bruce_git_commit, Params};
use crate::py::float_repr;

pub const NET_HEAT_TO_STORE_MIN_DISCHARGE_KWH: f64 = 0.25;

#[derive(Clone, Debug, Serialize)]
pub struct HeatPumpWaterTankParams {
    pub horizon: usize,
    pub start_unix_s: i64,
    pub site_id: String,
    pub elec_price_mwh: Vec<f64>,
    pub bid_min_price_mwh: f64,
    pub bid_max_price_mwh: f64,
    pub timestep_duration_hours: Vec<f64>,
    pub bruce_git_commit: String,

    // Storage
    pub num_layers: i64,
    pub storage_volume_gallons: f64,
    pub storage_losses_percent: f64,
    pub max_tank_temp_f: f64,

    // Heat pump
    pub hp_min_kw_elec: f64,
    pub hp_max_kw_elec: f64,
    pub hp_turn_on_minutes: i64,
    pub hp_constant_lift_f: f64,
    pub cop_intercept: f64,
    pub cop_lwt_minus_oat_coeff: f64,

    // Distribution system: RWT vs SWT per load bucket ([0, u0), [u0, u1), …, [last, inf) kWh)
    pub load_bucket_upper_kwh: Vec<f64>,
    pub rwt_intercept_by_bucket: Vec<f64>,
    pub rwt_slope_by_bucket: Vec<f64>,
    pub rwt_min: f64,

    // Action range (storage change)
    pub hp_max_kw_th: f64,
    pub max_load_kw_th: f64,
    pub heat_pump_mode_tracking_enabled: bool,

    // RSWT penalty
    pub rswt_penalty_enabled: bool,
    pub rswt_penalty_weight: f64,
    pub rswt_penalty_decay: f64,
    pub rswt_penalty_exponent_rate: f64,
    pub rswt_penalty_decay_max_hour: i64,

    // House thermal mass (see docs/house_thermal_mass.md). Everything
    // here is in heat pump thermal kWh, like load_kwh: the caller converts from distribution kWh
    // (times rho).
    // Constant heat call (chc) regression: SWT - RWT = chc_delta_t_intercept_f
    // + chc_delta_t_swt_coeff * SWT, at chc_mass_flow_kg_h. That mass flow is the distribution's
    // times rho, so that the chc heat is in heat pump thermal kWh.
    pub deficit_enabled: bool,
    pub chc_delta_t_intercept_f: Option<f64>,
    pub chc_delta_t_swt_coeff: Option<f64>,
    pub chc_mass_flow_kg_h: Option<f64>,
    pub deficit_max_kwh: Option<f64>,
    pub deficit_step_kwh: f64,
    // Comfort cost per hour: max heat price * (deficit_holding_cost_weight * D
    // + comfort_cost_weight * D^2 / deficit_max_kwh). The linear term keeps the house a buffer
    // rather than storage the FLO plans on: borrowing a kWh for h hours costs
    // h * deficit_holding_cost_weight times the max heat price. The quadratic term keeps a
    // margin below deficit_max_kwh: holding one more kWh at the max for an hour costs
    // 2 * comfort_cost_weight more.
    pub deficit_holding_cost_weight: f64,
    pub comfort_cost_weight: f64,

    // Unmet load penalty
    pub unmet_load_penalty_enabled: bool,
    pub unmet_load_penalty_weight: f64,

    // Short-cycle penalty (from-off fill-to-full below this step's max power)
    pub short_cycle_penalty_enabled: bool,
    pub short_cycle_penalty_weight: f64,

    // Plan stability penalty
    pub stability_penalty_enabled: bool,
    pub stability_penalty_weight: f64,
    pub stability_penalty_decay: f64,
    pub stability_penalty_threshold_kwh: f64,
    pub stability_penalty_threshold_price_mwh: f64,
    pub stability_penalty_horizon_hours: i64,
    pub previous_plan_hp_kwh_el_list: Option<Vec<f64>>,
    pub previous_estimate_storage_kwh_now: Option<f64>,
    pub previous_estimate_elec_price_mwh_now: Option<f64>,

    // Terminal cost
    pub terminal_cost_enabled: bool,
    pub terminal_cost_end_window_hours: i64,

    // Initial state
    pub hp_currently_on: bool,
    pub initial_top_temp: f64,
    pub initial_middle_temp: f64,
    pub initial_bottom_temp: f64,
    pub initial_thermocline1: i64,
    pub initial_thermocline2: i64,
    pub initial_deficit_kwh: f64,

    // Forecasts
    pub rswt_f: Vec<f64>,
    pub load_kwh: Vec<f64>,
    pub oat_f: Vec<f64>,
    /// Locational marginal price only. Empty when the caller has only the total price.
    pub lmp_usd_mwh: Vec<f64>,

    /// 0-based time steps where the heat pump must run (on) or stay off (off).
    pub hp_forced_on_steps: Vec<i64>,
    pub hp_forced_off_steps: Vec<i64>,
}

impl HeatPumpWaterTankParams {
    /// The required fields; every other field at its default. Call `validated` once the
    /// caller's fields are set.
    pub fn new(
        start_unix_s: i64,
        site_id: String,
        elec_price_mwh: Vec<f64>,
        rswt_f: Vec<f64>,
        load_kwh: Vec<f64>,
        oat_f: Vec<f64>,
    ) -> Self {
        Self {
            horizon: 48,
            start_unix_s,
            site_id,
            elec_price_mwh,
            bid_min_price_mwh: -100.0,
            bid_max_price_mwh: 2000.0,
            timestep_duration_hours: Vec::new(),
            bruce_git_commit: resolve_bruce_git_commit("Unknown"),
            num_layers: 27,
            storage_volume_gallons: 360.0,
            storage_losses_percent: 0.5,
            max_tank_temp_f: 160.0,
            hp_min_kw_elec: 0.0,
            hp_max_kw_elec: 9.66,
            hp_turn_on_minutes: 12,
            hp_constant_lift_f: 20.0,
            cop_intercept: 2.731,
            cop_lwt_minus_oat_coeff: -0.007403,
            load_bucket_upper_kwh: Vec::new(),
            rwt_intercept_by_bucket: vec![49.463],
            rwt_slope_by_bucket: vec![0.427],
            rwt_min: 50.0,
            hp_max_kw_th: 25.0,
            max_load_kw_th: 20.0,
            heat_pump_mode_tracking_enabled: true,
            rswt_penalty_enabled: true,
            rswt_penalty_weight: 0.075,
            rswt_penalty_decay: 0.9,
            rswt_penalty_exponent_rate: 0.05,
            rswt_penalty_decay_max_hour: 12,
            deficit_enabled: false,
            chc_delta_t_intercept_f: None,
            chc_delta_t_swt_coeff: None,
            chc_mass_flow_kg_h: None,
            deficit_max_kwh: None,
            deficit_step_kwh: 1.0,
            deficit_holding_cost_weight: 0.1,
            comfort_cost_weight: 0.1,
            unmet_load_penalty_enabled: true,
            unmet_load_penalty_weight: 10.0,
            short_cycle_penalty_enabled: false,
            short_cycle_penalty_weight: 6.0,
            stability_penalty_enabled: true,
            stability_penalty_weight: 0.5,
            stability_penalty_decay: 0.75,
            stability_penalty_threshold_kwh: 10.0,
            stability_penalty_threshold_price_mwh: 15.0,
            stability_penalty_horizon_hours: 20,
            previous_plan_hp_kwh_el_list: None,
            previous_estimate_storage_kwh_now: None,
            previous_estimate_elec_price_mwh_now: None,
            terminal_cost_enabled: true,
            terminal_cost_end_window_hours: 24,
            hp_currently_on: true,
            initial_top_temp: 160.0,
            initial_middle_temp: 160.0,
            initial_bottom_temp: 100.0,
            initial_thermocline1: 9,
            initial_thermocline2: 9,
            initial_deficit_kwh: 0.0,
            rswt_f,
            load_kwh,
            oat_f,
            lmp_usd_mwh: Vec::new(),
            hp_forced_on_steps: Vec::new(),
            hp_forced_off_steps: Vec::new(),
        }
    }

    /// The validators, in the order they run: the base params, then the load buckets, the LMP,
    /// the forced steps, the initial thermoclines and the house deficit.
    pub fn validated(mut self) -> Result<Self, String> {
        self.normalize_timestep_duration_hours()?;
        self.validate_load_rwt_buckets()?;
        self.validate_lmp_usd_mwh()?;
        self.validate_hp_forced_steps()?;
        self.validate_initial_thermoclines()?;
        self.validate_deficit()?;
        Ok(self)
    }

    fn normalize_timestep_duration_hours(&mut self) -> Result<(), String> {
        if self.timestep_duration_hours.is_empty() {
            self.timestep_duration_hours = vec![1.0; self.horizon];
        } else if self.timestep_duration_hours.len() != self.horizon {
            return Err(format!(
                "timestep_duration_hours length ({}) must equal horizon ({})",
                self.timestep_duration_hours.len(),
                self.horizon
            ));
        }
        if self.timestep_duration_hours.iter().any(|&dt| dt <= 0.0) {
            return Err("each timestep_duration_hours entry must be positive".into());
        }
        if self.elec_price_mwh.len() != self.horizon {
            return Err(format!(
                "elec_price_mwh length ({}) must equal horizon ({})",
                self.elec_price_mwh.len(),
                self.horizon
            ));
        }
        if self.bid_min_price_mwh >= self.bid_max_price_mwh {
            return Err(format!(
                "bid_min_price_mwh ({}) must be less than bid_max_price_mwh ({})",
                self.bid_min_price_mwh, self.bid_max_price_mwh
            ));
        }
        Ok(())
    }

    fn validate_load_rwt_buckets(&self) -> Result<(), String> {
        let n = self.load_bucket_upper_kwh.len() + 1;
        if self.rwt_intercept_by_bucket.len() != n || self.rwt_slope_by_bucket.len() != n {
            return Err(format!(
                "rwt_intercept_by_bucket and rwt_slope_by_bucket length must be len(load_bucket_upper_kwh) + 1 ({n})"
            ));
        }
        if self.load_bucket_upper_kwh.windows(2).any(|w| w[1] <= w[0]) {
            return Err("load_bucket_upper_kwh must be strictly increasing".into());
        }
        if self.load_bucket_upper_kwh.iter().any(|&u| u <= 0.0) {
            return Err("load_bucket_upper_kwh entries must be positive".into());
        }
        Ok(())
    }

    fn validate_lmp_usd_mwh(&self) -> Result<(), String> {
        if !self.lmp_usd_mwh.is_empty() && self.lmp_usd_mwh.len() != self.horizon {
            return Err(format!(
                "lmp_usd_mwh length ({}) must equal horizon ({})",
                self.lmp_usd_mwh.len(),
                self.horizon
            ));
        }
        Ok(())
    }

    fn validate_hp_forced_steps(&self) -> Result<(), String> {
        for (name, steps) in [
            ("hp_forced_on_steps", &self.hp_forced_on_steps),
            ("hp_forced_off_steps", &self.hp_forced_off_steps),
        ] {
            let out_of_range: Vec<i64> = steps
                .iter()
                .copied()
                .filter(|&s| !(0 <= s && s < self.horizon as i64))
                .collect();
            if !out_of_range.is_empty() {
                return Err(format!(
                    "{name} must be in [0, horizon) ([0, {})), got {out_of_range:?}",
                    self.horizon
                ));
            }
        }
        let mut both: Vec<i64> = self
            .hp_forced_on_steps
            .iter()
            .copied()
            .filter(|s| self.hp_forced_off_steps.contains(s))
            .collect();
        both.sort();
        both.dedup();
        if !both.is_empty() {
            return Err(format!("Time steps cannot be forced both on and off: {both:?}"));
        }
        Ok(())
    }

    fn validate_initial_thermoclines(&self) -> Result<(), String> {
        let (th1, th2, n) = (self.initial_thermocline1, self.initial_thermocline2, self.num_layers);
        if n < 1 {
            return Err("num_layers must be at least 1".into());
        }
        if !(1 <= th1 && th1 <= n) {
            return Err(format!(
                "initial_thermocline1 must be in [1, num_layers] ([1, {n}]), got {th1}"
            ));
        }
        if !(1 <= th2 && th2 <= n) {
            return Err(format!(
                "initial_thermocline2 must be in [1, num_layers] ([1, {n}]), got {th2}"
            ));
        }
        if th2 < th1 {
            return Err(format!(
                "initial_thermocline2 ({th2}) must be >= initial_thermocline1 ({th1})"
            ));
        }
        Ok(())
    }

    fn validate_deficit(&self) -> Result<(), String> {
        if self.initial_deficit_kwh < 0.0 {
            return Err(format!(
                "initial_deficit_kwh must be >= 0, got {}",
                float_repr(self.initial_deficit_kwh)
            ));
        }
        if self.deficit_step_kwh <= 0.0 {
            return Err(format!(
                "deficit_step_kwh must be positive, got {}",
                float_repr(self.deficit_step_kwh)
            ));
        }
        for (name, weight) in [
            ("comfort_cost_weight", self.comfort_cost_weight),
            ("deficit_holding_cost_weight", self.deficit_holding_cost_weight),
        ] {
            if weight < 0.0 {
                return Err(format!("{name} must be >= 0, got {}", float_repr(weight)));
            }
        }
        if !self.deficit_enabled {
            return Ok(());
        }
        let missing: Vec<String> = [
            ("chc_delta_t_intercept_f", self.chc_delta_t_intercept_f),
            ("chc_delta_t_swt_coeff", self.chc_delta_t_swt_coeff),
            ("chc_mass_flow_kg_h", self.chc_mass_flow_kg_h),
            ("deficit_max_kwh", self.deficit_max_kwh),
        ]
        .iter()
        .filter(|(_, value)| value.is_none())
        .map(|(name, _)| format!("'{name}'"))
        .collect();
        if !missing.is_empty() {
            return Err(format!("deficit_enabled requires [{}]", missing.join(", ")));
        }
        for (name, value) in [
            ("chc_mass_flow_kg_h", self.chc_mass_flow_kg_h),
            ("deficit_max_kwh", self.deficit_max_kwh),
        ] {
            if let Some(value) = value.filter(|&value| value <= 0.0) {
                return Err(format!("{name} must be positive, got {}", float_repr(value)));
            }
        }
        Ok(())
    }

    /// Heat the house takes in constant heat call at `swt_f` over `hours`, in heat pump thermal
    /// kWh (`chc_mass_flow_kg_h` carries rho). Panics without the chc parameters, which
    /// `validated` requires when the deficit is on.
    pub fn chc_heat_kwh(&self, swt_f: f64, hours: f64) -> f64 {
        let (Some(intercept), Some(coeff), Some(mass_flow)) = (
            self.chc_delta_t_intercept_f,
            self.chc_delta_t_swt_coeff,
            self.chc_mass_flow_kg_h,
        ) else {
            panic!("chc_heat_kwh requires the chc parameters");
        };
        let delta_t_f = crate::py::max(0.0, intercept + coeff * swt_f);
        // 4.184 kJ/kg/K as the scada's heating_curve.rswt_f, so that the chc heat at its RSWT is
        // its load.
        mass_flow * hours * 4.184 / 3600.0 * delta_t_f * 5.0 / 9.0
    }

    pub fn delta_t(&self, _swt: f64) -> f64 {
        self.hp_constant_lift_f
    }

    pub fn rwt(&self, swt_f: f64, bucket: usize) -> f64 {
        let intercept = self.rwt_intercept_by_bucket[bucket];
        let slope = self.rwt_slope_by_bucket[bucket];
        let predicted_rwt_f = intercept + slope * swt_f;
        if self.rwt_min > swt_f {
            return swt_f;
        }
        crate::py::max(self.rwt_min, crate::py::min(predicted_rwt_f, swt_f))
    }

    #[allow(non_snake_case)]
    pub fn COP(&self, oat: f64, lwt: f64) -> f64 {
        self.cop_intercept + self.cop_lwt_minus_oat_coeff * crate::py::max(0.0, lwt - oat)
    }
}

impl Params for HeatPumpWaterTankParams {
    fn horizon(&self) -> usize {
        self.horizon
    }

    fn elec_price_mwh(&self) -> &[f64] {
        &self.elec_price_mwh
    }

    fn bid_min_price_mwh(&self) -> f64 {
        self.bid_min_price_mwh
    }

    fn bid_max_price_mwh(&self) -> f64 {
        self.bid_max_price_mwh
    }

    fn validate_bid_params_update(&self, updated: &Self) -> Result<(), String> {
        const ALLOWED_FIELDS: [&str; 7] = [
            "initial_top_temp",
            "initial_middle_temp",
            "initial_bottom_temp",
            "initial_thermocline1",
            "initial_thermocline2",
            "initial_deficit_kwh",
            "hp_currently_on",
        ];
        let old = serde_json::to_value(self).unwrap();
        let new = serde_json::to_value(updated).unwrap();
        let (old, new) = (old.as_object().unwrap(), new.as_object().unwrap());
        let diffs: Vec<String> = old
            .iter()
            .filter(|(key, old_val)| new.get(*key) != Some(*old_val) && !ALLOWED_FIELDS.contains(&key.as_str()))
            .map(|(key, old_val)| {
                format!(
                    "  {key}: {old_val} → {}",
                    new.get(key).unwrap_or(&serde_json::Value::Null)
                )
            })
            .collect();
        if !diffs.is_empty() {
            return Err(format!(
                "Disallowed params update for bid generation:\n{}",
                diffs.join("\n")
            ));
        }
        Ok(())
    }
}
