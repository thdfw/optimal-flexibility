//! The FLO boundary: one `flo.params` (or a `flo.rerun.request` that wraps one) in, one
//! `flo.recommendation` out.
//!
//! `recommend` builds the heat-pump-and-tank asset and its graph, solves, and answers with a
//! recommendation that is complete over prices: one PQ pair per quantity change from the
//! market ceiling down, and beside each pair the plan its edge leads to, the tank store along
//! that plan with its empty and full energies, and the penalties and total cost charged along
//! it. The graph is built and discarded per call; the transition matrix for the plant shape
//! must already be cached.

use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};

use crate::graph_optimizer::assets::base::{resolve_bruce_git_commit, Asset};
use crate::graph_optimizer::assets::heat_pump_water_tank::state::compute_energy;
use crate::graph_optimizer::assets::heat_pump_water_tank::{HeatPumpWaterTankAsset, HeatPumpWaterTankParams};
use crate::graph_optimizer::graph::{EdgeId, Graph};
use crate::numerics::py_round;
pub use crate::numerics::thermocline_layer;
use crate::py::{self, float_repr};
use crate::sema::base::{SemaError, SemaType};
use crate::sema::codec::{Decoded, Mode, SemaCodec, SemaWord};
use crate::sema::enums::{MarketPriceUnit, MarketQuantityUnit};
use crate::sema::property_format::{GitCommit, LeftRightDot, NonEmptyString, PositiveInt, UTCMilliseconds};
use crate::sema::types::{
    FloOptimalPath, FloOptimalPathTypeName, FloOptimalPathVersion, FloParams, FloParamsTuning, FloPathPenaltiesBruce,
    FloPathPenaltiesBruceTypeName, FloPathPenaltiesBruceVersion, FloRecommendation, FloRecommendationTypeName,
    FloRecommendationVersion, FloRerunRequest, FloRerunRequestParams, FloTankStorePath, FloTankStorePathTypeName,
    FloTankStorePathVersion, FloTuningAlice, FloTuningBruce, PriceQuantityUnitless, PriceQuantityUnitlessTypeName,
    PriceQuantityUnitlessVersion,
};

pub const FLO_NAME: &str = "bruce";
pub const FLO_REPO: &str = "github.com/thdfw/optimal-flexibility";
pub const UNKNOWN_COMMIT: &str = "0000000000000000000000000000000000000000";
pub const EMPTY_STORE_TEMP_F: f64 = 70.0;

/// The commit of the checkout this crate was built in: its HEAD, else forty zeros.
pub fn bruce_git_commit() -> String {
    resolve_bruce_git_commit(UNKNOWN_COMMIT)
}

/// The kind an `Experimental` knob is read as.
#[derive(Clone, Copy)]
pub enum Knob {
    Bool,
    Float,
    Int,
}

/// One knob of the tuning's `Experimental` dict, of the kind this bruce reads it as. A missing
/// key or another kind is refused with the key named, since a knob under tuning has no default.
pub fn experimental_knob(tuning: &FloTuningBruce, key: &str, kind: Knob) -> Result<Value, String> {
    let Some(value) = tuning.experimental.get(key) else {
        return Err(format!("flo.tuning.bruce Experimental lacks {key}"));
    };
    let (ok, name) = match kind {
        Knob::Bool => (value.is_boolean(), "bool"),
        Knob::Float => (value.is_number(), "float"),
        Knob::Int => (value.is_i64() || value.is_u64(), "int"),
    };
    if !ok {
        return Err(format!(
            "flo.tuning.bruce Experimental {key} must be {name}, got {value}"
        ));
    }
    Ok(match kind {
        Knob::Float => Value::from(value.as_f64().unwrap()),
        _ => value.clone(),
    })
}

/// `experimental_knob` when `key` is present; `default` when it is not.
pub fn experimental_knob_or(tuning: &FloTuningBruce, key: &str, kind: Knob, default: Value) -> Result<Value, String> {
    if !tuning.experimental.contains_key(key) {
        return Ok(default);
    }
    experimental_knob(tuning, key, kind)
}

fn float_knob(tuning: &FloTuningBruce, key: &str) -> Result<f64, String> {
    Ok(experimental_knob(tuning, key, Knob::Float)?.as_f64().unwrap())
}

fn float_knob_or(tuning: &FloTuningBruce, key: &str, default: f64) -> Result<f64, String> {
    Ok(experimental_knob_or(tuning, key, Knob::Float, Value::from(default))?
        .as_f64()
        .unwrap())
}

/// Set the house deficit's knobs on `params` (`docs/house_thermal_mass.md`), from the tuning's
/// `Experimental` dict. Without `DeficitEnabled` the deficit is off and nothing else is read. With it on, the chc regression, rho and the deficit's
/// max are required (the LTN copies the first two from its heating.curve, so the FLO models the
/// same curve as the RSWT it sends); the initial deficit, the levels' step and the comfort cost's
/// two weights default as bruce's params do.
///
/// The knobs are in distribution kWh, as the scada measures them; bruce works in heat pump
/// thermal kWh, like the load. Rho is applied here, once: the chc mass flow and every deficit in
/// kWh are multiplied by it.
fn set_deficit_params(params: &mut HeatPumpWaterTankParams, tuning: &FloTuningBruce) -> Result<(), String> {
    let enabled = experimental_knob_or(tuning, "DeficitEnabled", Knob::Bool, Value::Bool(false))?;
    if enabled != Value::Bool(true) {
        return Ok(());
    }
    let rho = float_knob(tuning, "Rho")?;
    if rho <= 0.0 {
        return Err(format!("Experimental.Rho must be positive, got {}", float_repr(rho)));
    }
    params.deficit_enabled = true;
    params.chc_delta_t_intercept_f = Some(float_knob(tuning, "ChcDeltaTInterceptF")?);
    params.chc_delta_t_swt_coeff = Some(float_knob(tuning, "ChcDeltaTSwtCoeff")?);
    params.chc_mass_flow_kg_h = Some(rho * float_knob(tuning, "ChcMassFlowKgH")?);
    params.deficit_max_kwh = Some(rho * float_knob(tuning, "DeficitMaxKwh")?);
    params.initial_deficit_kwh = rho * float_knob_or(tuning, "InitialDeficitKwh", params.initial_deficit_kwh)?;
    params.deficit_step_kwh = rho * float_knob_or(tuning, "DeficitStepKwh", params.deficit_step_kwh)?;
    params.comfort_cost_weight = float_knob_or(tuning, "ComfortCostWeight", params.comfort_cost_weight)?;
    params.deficit_holding_cost_weight =
        float_knob_or(tuning, "DeficitHoldingCostWeight", params.deficit_holding_cost_weight)?;
    Ok(())
}

/// Spell the request as bruce's own params. The store is modeled at the tuning's NumLayers,
/// and the thermoclines the house observed in sensor positions are mapped onto those layers.
/// `hp_forced_on_steps` and `hp_forced_off_steps` are 0-based steps where the heat pump must
/// run or stay off.
pub fn params_from_request(
    request: &FloParams,
    hp_forced_on_steps: Option<Vec<i64>>,
    hp_forced_off_steps: Option<Vec<i64>>,
) -> Result<HeatPumpWaterTankParams, String> {
    let tuning = match &request.tuning {
        FloParamsTuning::FloTuningBruce(tuning) => tuning,
        FloParamsTuning::FloTuningAlice(_) => {
            return Err(format!(
                "bruce answers flo.tuning.bruce, not {}",
                <FloTuningAlice as SemaType>::TYPE_NAME
            ));
        }
    };
    let sensors = *request.tanks_modeled * *request.temp_sensors_per_tank;
    let hours: Vec<f64> = request
        .step_duration_minutes
        .iter()
        .map(|m| **m as f64 / 60.0)
        .collect();
    // The previous path starts at the slot that cleared; this request starts at the slot after
    // it. Its step 0 is behind us, its store at the end of step 0 is the store now, and its plan
    // from step 1 on lines up with this request's steps for the stability penalty.
    let (previous_plan_kwh, previous_storage_kwh) = match &request.previous_optimal_path {
        None => (None, None),
        Some(previous) => {
            let previous_hours: Vec<f64> = previous
                .step_duration_minutes
                .iter()
                .map(|m| **m as f64 / 60.0)
                .collect();
            if previous.hp_avg_w_list.len() != previous_hours.len() {
                return Err("zip() argument 2 is shorter or longer than argument 1".into());
            }
            let plan: Vec<f64> = previous.hp_avg_w_list[1..]
                .iter()
                .zip(&previous_hours[1..])
                .map(|(&w, h)| w as f64 * h / 1000.0)
                .collect();
            (Some(plan), Some(previous.store_wh_list[0] as f64 / 1000.0))
        }
    };

    let mut params = HeatPumpWaterTankParams::new(
        *request.start_unix_s,
        request.g_node_alias.to_string(),
        request.price_usd_mwh_list.clone(),
        request.rswt_f_list.clone(),
        request.load_kwh_list.clone(),
        request.oat_f_list.clone(),
    );
    params.bruce_git_commit = bruce_git_commit();
    params.horizon = hours.len();
    params.timestep_duration_hours = hours;
    params.bid_min_price_mwh = request.price_min_usd_mwh;
    params.bid_max_price_mwh = request.price_max_usd_mwh;
    params.num_layers = *tuning.num_layers;
    params.storage_volume_gallons = (*request.tanks_modeled * *request.gallons_per_tank) as f64;
    params.storage_losses_percent = tuning.storage_losses_percent;
    params.max_tank_temp_f = request.max_tank_temp_f;
    params.hp_min_kw_elec = tuning.hp_min_kw_el;
    params.hp_max_kw_elec = request.hp_max_kw_el;
    params.hp_turn_on_minutes = *request.hp_turn_on_minutes;
    params.hp_constant_lift_f = tuning.hp_constant_lift_f;
    params.cop_intercept = request.cop_intercept;
    params.cop_lwt_minus_oat_coeff = request.cop_lwt_minus_oat_coeff;
    params.load_bucket_upper_kwh = tuning.load_bucket_upper_kwh_list.clone();
    params.rwt_intercept_by_bucket = tuning.rwt_intercept_by_bucket_list.clone();
    params.rwt_slope_by_bucket = tuning.rwt_slope_by_bucket_list.clone();
    params.rwt_min = tuning.rwt_min_f;
    params.hp_max_kw_th = tuning.hp_max_kw_th;
    params.max_load_kw_th = tuning.max_load_kw_th;
    params.rswt_penalty_enabled = tuning.rswt_penalty_enabled;
    params.rswt_penalty_weight = tuning.rswt_penalty_weight;
    params.rswt_penalty_decay = tuning.rswt_penalty_decay;
    params.rswt_penalty_exponent_rate = tuning.rswt_penalty_exponent_rate;
    params.rswt_penalty_decay_max_hour = *tuning.rswt_penalty_decay_max_hour;
    params.unmet_load_penalty_enabled = experimental_knob(tuning, "UnmetLoadPenaltyEnabled", Knob::Bool)?
        .as_bool()
        .unwrap();
    params.unmet_load_penalty_weight = experimental_knob(tuning, "UnmetLoadPenaltyWeight", Knob::Float)?
        .as_f64()
        .unwrap();
    params.heat_pump_mode_tracking_enabled =
        experimental_knob_or(tuning, "HeatPumpModeTrackingEnabled", Knob::Bool, Value::Bool(true))?
            .as_bool()
            .unwrap();
    params.short_cycle_penalty_enabled = tuning.short_cycle_penalty_enabled;
    params.short_cycle_penalty_weight = tuning.short_cycle_penalty_weight;
    params.stability_penalty_enabled = tuning.stability_penalty_enabled;
    params.stability_penalty_weight = tuning.stability_penalty_weight;
    params.stability_penalty_decay = tuning.stability_penalty_decay;
    params.stability_penalty_threshold_kwh = tuning.stability_penalty_threshold_kwh;
    params.stability_penalty_threshold_price_mwh = tuning.stability_penalty_threshold_price_mwh;
    params.stability_penalty_horizon_hours = *tuning.stability_penalty_horizon_hours;
    params.previous_plan_hp_kwh_el_list = previous_plan_kwh;
    params.previous_estimate_storage_kwh_now = previous_storage_kwh;
    params.previous_estimate_elec_price_mwh_now = request.previous_estimate_elec_usd_mwh_now;
    params.terminal_cost_enabled = tuning.terminal_cost_enabled;
    params.terminal_cost_end_window_hours = *tuning.terminal_cost_end_window_hours;
    params.hp_currently_on = request.hp_currently_on;
    params.initial_top_temp = request.initial_top_temp_f;
    params.initial_middle_temp = request.initial_middle_temp_f;
    params.initial_bottom_temp = request.initial_bottom_temp_f;
    params.initial_thermocline1 = thermocline_layer(*request.initial_thermocline1, sensors, *tuning.num_layers) as i64;
    params.initial_thermocline2 = thermocline_layer(*request.initial_thermocline2, sensors, *tuning.num_layers) as i64;
    params.hp_forced_on_steps = hp_forced_on_steps.unwrap_or_default();
    params.hp_forced_off_steps = hp_forced_off_steps.unwrap_or_default();
    set_deficit_params(&mut params, tuning)?;
    params.validated()
}

fn sema_error(e: SemaError) -> String {
    e.to_string()
}

/// The `flo.params` bruce solves. A 002, 003 or 004 request is lifted to 005; a 002's
/// unmet-load penalty is off, and a 004's CopLwtCoeff is the lift coefficient. A 001 request
/// names no price forecast, so it is refused; the message names both versions.
pub fn lift_flo_params(word: SemaWord) -> Result<FloParams, String> {
    match word {
        SemaWord::FloParams(params) => Ok(*params),
        SemaWord::FloParams002(params) => params
            .upgrade()
            .and_then(|p| p.upgrade())
            .and_then(|p| p.upgrade())
            .map_err(sema_error),
        SemaWord::FloParams003(params) => params.upgrade().and_then(|p| p.upgrade()).map_err(sema_error),
        SemaWord::FloParams004(params) => params.upgrade().map_err(sema_error),
        other => Err(format!(
            "bruce reads flo.params {} and this is {}",
            FloParams::VERSION.unwrap_or("None"),
            other.version().unwrap_or("None")
        )),
    }
}

/// What `recommend` answers: a `flo.params`, or a `flo.rerun.request` that wraps one.
pub enum FloRequest {
    Params(Box<FloParams>),
    Rerun(Box<FloRerunRequest>),
}

impl From<FloParams> for FloRequest {
    fn from(params: FloParams) -> Self {
        FloRequest::Params(Box::new(params))
    }
}

impl From<FloRerunRequest> for FloRequest {
    fn from(request: FloRerunRequest) -> Self {
        FloRequest::Rerun(Box::new(request))
    }
}

/// The `flo.params` bruce solves, and the steps a re-run forces on or off. A
/// `flo.rerun.request` wraps the journaled params, so its params are lifted as a request's
/// are.
pub fn flo_to_solve(request: &FloRequest) -> Result<(FloParams, Vec<i64>, Vec<i64>), String> {
    match request {
        FloRequest::Rerun(rerun) => {
            let params = match &rerun.params {
                FloRerunRequestParams::FloParams001(p) => SemaWord::from((**p).clone()),
                FloRerunRequestParams::FloParams002(p) => SemaWord::from((**p).clone()),
                FloRerunRequestParams::FloParams003(p) => SemaWord::from((**p).clone()),
                FloRerunRequestParams::FloParams004(p) => SemaWord::from((**p).clone()),
                FloRerunRequestParams::FloParams(p) => SemaWord::from((**p).clone()),
            };
            let steps = |steps: &[crate::sema::property_format::NonNegativeInt]| steps.iter().map(|s| **s).collect();
            Ok((
                lift_flo_params(params)?,
                steps(&rerun.hp_forced_on_steps),
                steps(&rerun.hp_forced_off_steps),
            ))
        }
        FloRequest::Params(params) => Ok((params.as_ref().clone(), Vec::new(), Vec::new())),
    }
}

/// The energy of the whole store at one temperature, in watt-hours, on the reference every
/// state's energy is measured from.
pub fn store_wh_at(temp_f: f64, params: &HeatPumpWaterTankParams) -> i64 {
    let n = params.num_layers;
    py_round(compute_energy(temp_f, temp_f, temp_f, n, n, params) * 1000.0)
}

/// The three words one first-step edge leads to: the plan, the tank store along it and
/// bruce's penalties along it, step for step.
pub struct PathWords {
    pub path: FloOptimalPath,
    pub store: FloTankStorePath,
    pub penalties: FloPathPenaltiesBruce,
}

/// The plan the first-step edge leads to: that edge, then the plan onward (`Graph::rollout`),
/// each step at the head the rollout takes. Per step, the heat pump's average watts, the store
/// at the end of the step, and the four penalties the step is charged at that head; the path
/// cost is every step's cost at its head plus the last head's terminal cost.
///
/// With the house deficit on, the penalties' Experimental also carries the heat the house takes
/// per step (HouseHeatKwhList, heat pump thermal kWh), the house's deficit at the start and at
/// the end of each step, one more than the steps, and the graph level it sits on
/// (HouseDeficitKwhList, HouseDeficitLevelKwhList), the deficit's cap (HouseDeficitMaxKwh), all
/// three in distribution kWh like InitialDeficitKwh, and the cost of the deficit left at the end
/// (TerminalDeficitCostUsd). That cost is in PathCostUsd but not in TerminalCostUsd, which the
/// word bounds by an empty store's.
pub fn path_words(
    graph: &Graph<HeatPumpWaterTankAsset>,
    request: &FloParams,
    first: EdgeId,
) -> Result<PathWords, SemaError> {
    let asset = &graph.asset;
    let hours: Vec<f64> = request
        .step_duration_minutes
        .iter()
        .map(|m| **m as f64 / 60.0)
        .collect();
    let mut hp_avg_w = Vec::new();
    let mut store_wh = Vec::new();
    let mut top_f = Vec::new();
    let mut middle_f = Vec::new();
    let mut bottom_f = Vec::new();
    let mut thermocline1 = Vec::new();
    let mut thermocline2 = Vec::new();
    let mut rswt = Vec::new();
    let mut unmet_load = Vec::new();
    let mut stability = Vec::new();
    let mut short_cycle = Vec::new();
    let mut comfort = Vec::new();
    let mut house_heat = Vec::new();
    let deficit_on = asset.params.deficit_enabled;
    let levels = asset.get_deficit_levels_kwh();
    let deficit_max = levels[levels.len() - 1];
    // The plan's deficit, in heat pump thermal kWh, carried with each edge's house heat and
    // clipped to [0, D_max] as the graph does, before splitting into its levels; at the start,
    // then at the end of each step.
    let mut d = asset.params.initial_deficit_kwh;
    let mut deficit = vec![d];
    let mut deficit_level = vec![levels[graph.node(graph.edge(first).tail).deficit]];
    let mut steps_cost = 0.0;
    let steps = graph.rollout(first, Some(hours.len()));
    for (h, &(edge_id, head)) in hours.iter().zip(&steps) {
        let edge = graph.edge(edge_id);
        let tail = graph.node(edge.tail);
        let t = tail.time_step;
        let start = &tail.state;
        let end = &graph.node(head).state;
        hp_avg_w.push(py_round(edge.elec_used_kwh / h * 1000.0));
        let clipped_heat_cost = asset.clipped_heat_cost(tail.deficit, &edge.action, t);
        let comfort_cost = asset.comfort_cost(tail.deficit, &edge.action, t);
        steps_cost +=
            asset.cost(start, end, &edge.action, t, tail.mode, tail.deficit) + clipped_heat_cost + comfort_cost;
        store_wh.push(py_round(end.energy * 1000.0));
        top_f.push(py_round(end.top_temp));
        middle_f.push(py_round(end.middle_temp));
        bottom_f.push(py_round(end.bottom_temp));
        thermocline1.push(PositiveInt::new(end.thermocline1)?);
        thermocline2.push(PositiveInt::new(end.thermocline2)?);
        rswt.push(asset.rswt_penalty(start, end, &edge.action, t));
        unmet_load.push(asset.unmet_load_penalty(start, end, &edge.action, t) + clipped_heat_cost);
        comfort.push(comfort_cost);
        stability.push(asset.stability_penalty(t, edge.elec_used_kwh));
        short_cycle.push(asset.short_cycle_penalty(start, &edge.action, t, tail.mode, tail.deficit));
        if deficit_on {
            let load = asset.params.load_kwh[t];
            let house = edge.action.house_heat_kwh.unwrap_or(load);
            d = py::min(py::max(d + load - house, 0.0), deficit_max);
            house_heat.push(house);
            deficit.push(d);
            deficit_level.push(levels[graph.node(head).deficit]);
        }
    }
    let n = hp_avg_w.len();
    let terminal_node = graph.node(steps[n - 1].1);
    let terminal_cost = asset.terminal_node_cost(&terminal_node.state);
    // Kept out of TerminalCostUsd, which the word bounds by an empty store's terminal cost.
    let terminal_deficit_cost = asset.terminal_deficit_cost(terminal_node.deficit);
    let mut experimental = Map::new();
    experimental.insert("UnmetLoadPenaltyUsdList".into(), Value::from(unmet_load));
    experimental.insert("ComfortCostUsdList".into(), Value::from(comfort));
    if deficit_on {
        // The house heat in heat pump thermal kWh, like LoadKwhList; the deficits in distribution
        // kWh, like the request's InitialDeficitKwh and DeficitMaxKwh.
        let FloParamsTuning::FloTuningBruce(tuning) = &request.tuning else {
            unreachable!("params_from_request refuses any other tuning")
        };
        let rho = float_knob(tuning, "Rho").map_err(SemaError::invalid)?;
        let rounded = |kwh: &[f64], rho: f64| -> Value {
            kwh.iter()
                .map(|x| py::round_ndigits(x / rho, 3))
                .collect::<Vec<f64>>()
                .into()
        };
        experimental.insert("HouseHeatKwhList".into(), rounded(&house_heat, 1.0));
        experimental.insert("HouseDeficitKwhList".into(), rounded(&deficit, rho));
        experimental.insert("HouseDeficitLevelKwhList".into(), rounded(&deficit_level, rho));
        experimental.insert(
            "HouseDeficitMaxKwh".into(),
            py::round_ndigits(deficit_max / rho, 3).into(),
        );
        experimental.insert("TerminalDeficitCostUsd".into(), terminal_deficit_cost.into());
    }
    let words = PathWords {
        path: FloOptimalPath {
            type_name: FloOptimalPathTypeName,
            version: FloOptimalPathVersion,
            start_unix_s: request.start_unix_s,
            step_duration_minutes: request.step_duration_minutes[..n].to_vec(),
            hp_avg_w_list: hp_avg_w,
            store_wh_list: store_wh,
        },
        store: FloTankStorePath {
            type_name: FloTankStorePathTypeName,
            version: FloTankStorePathVersion,
            store_layers: PositiveInt::new(asset.params.num_layers)?,
            top_f_list: top_f,
            middle_f_list: middle_f,
            bottom_f_list: bottom_f,
            thermocline1_list: thermocline1,
            thermocline2_list: thermocline2,
            empty_store_wh: store_wh_at(EMPTY_STORE_TEMP_F, &asset.params),
            full_store_wh: store_wh_at(asset.params.max_tank_temp_f, &asset.params),
        },
        penalties: FloPathPenaltiesBruce {
            type_name: FloPathPenaltiesBruceTypeName,
            version: FloPathPenaltiesBruceVersion,
            rswt_penalty_usd_list: rswt,
            stability_penalty_usd_list: stability,
            short_cycle_penalty_usd_list: short_cycle,
            terminal_cost_usd: terminal_cost,
            terminal_cost_empty_store_usd: asset.terminal_cost_full(),
            path_cost_usd: steps_cost + terminal_cost + terminal_deficit_cost,
            experimental,
        },
    };
    words.path.validate()?;
    words.store.validate()?;
    words.penalties.validate()?;
    Ok(words)
}

/// Answer one request. The bid curve descends from the market ceiling
/// (`Graph::generate_bid`); the first pair sits at the request's own PriceMaxUsdMwh and each
/// pair's path is the first-step edge that pair's price selects. A `flo.rerun.request`
/// solves the same way with the heat pump forced on or off at the steps the word names.
pub fn recommend(request: impl Into<FloRequest>) -> Result<FloRecommendation, String> {
    recommend_timed(request).map(|(recommendation, _)| recommendation)
}

/// `recommend`, with the seconds each graph phase took.
pub fn recommend_timed(request: impl Into<FloRequest>) -> Result<(FloRecommendation, Vec<(String, f64)>), String> {
    let (flo, forced_on, forced_off) = flo_to_solve(&request.into())?;
    let flo = &flo;
    let params = params_from_request(flo, Some(forced_on), Some(forced_off))?;
    let forecast_price_mwh = params.elec_price_mwh[0];
    let mut graph = Graph::new(HeatPumpWaterTankAsset::new(params))?;
    graph.find_shortest_path();
    let pairs = graph.generate_bid(forecast_price_mwh, None)?;
    let mut pq_pairs = Vec::new();
    let mut words = Vec::new();
    for (i, pair) in pairs.iter().enumerate() {
        let price_mwh = if i == 0 { flo.price_max_usd_mwh } else { pair.price_mwh };
        let first = graph.best_edge_at_price(pair.price_mwh)?;
        let for_pair = path_words(&graph, flo, first).map_err(sema_error)?;
        let pair = PriceQuantityUnitless {
            type_name: PriceQuantityUnitlessTypeName,
            version: PriceQuantityUnitlessVersion,
            price_x1000: py_round(price_mwh * 1000.0),
            quantity_x1000: for_pair.path.hp_avg_w_list[0],
        };
        pair.validate().map_err(sema_error)?;
        pq_pairs.push(pair);
        words.push(for_pair);
    }
    let created_ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64;
    let flo_git_commit = graph.asset.params().bruce_git_commit.clone();
    let mut optimal_path_list = Vec::new();
    let mut store_state_list = Vec::new();
    let mut path_penalties_list = Vec::new();
    for w in words {
        optimal_path_list.push(w.path);
        store_state_list.push(w.store);
        path_penalties_list.push(w.penalties);
    }
    let recommendation = FloRecommendation {
        type_name: FloRecommendationTypeName,
        version: FloRecommendationVersion,
        bidder_alias: flo.g_node_alias.clone(),
        pq_pairs,
        price_unit: MarketPriceUnit::USDPerMWh,
        quantity_unit: MarketQuantityUnit::AvgkW,
        optimal_path_list,
        store_state_list: Some(store_state_list),
        path_penalties_list: Some(path_penalties_list),
        flo_name: LeftRightDot::new(FLO_NAME).map_err(sema_error)?,
        flo_repo: NonEmptyString::new(FLO_REPO).map_err(sema_error)?,
        flo_git_commit: GitCommit::new(flo_git_commit).map_err(sema_error)?,
        created_ms: UTCMilliseconds::new(created_ms).map_err(sema_error)?,
    };
    recommendation.validate().map_err(sema_error)?;
    Ok((recommendation, graph.phase_seconds))
}

/// The `flo.params` bruce solves, from the request's bytes.
pub fn flo_params_from_bytes(request_bytes: &[u8]) -> Result<FloParams, String> {
    let data: Value = serde_json::from_slice(request_bytes).map_err(|e| format!("Invalid JSON: {e}"))?;
    match SemaCodec.from_dict(&data, Mode::Strict, false).map_err(sema_error)? {
        Decoded::Word(word) => lift_flo_params(word),
        Decoded::Degraded(_) => unreachable!("strict mode never degrades"),
    }
}

/// The boundary as bytes: `flo.params` JSON in, `flo.recommendation` JSON out.
pub fn recommend_bytes(request_bytes: &[u8]) -> Result<Vec<u8>, String> {
    Ok(recommend(flo_params_from_bytes(request_bytes)?)?.to_bytes())
}
