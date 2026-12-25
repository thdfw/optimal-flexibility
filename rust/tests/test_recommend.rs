//! recommend: one flo.params in, one flo.recommendation out, complete over prices. Uses the
//! cached transition matrix for the one-tank, nine-sensor, 120-gallon shape (the same build
//! test_generate_bid needs).

mod common;

use std::sync::LazyLock;

use bruce::sema::base::SemaType;
use bruce::sema::enums::SeasonalStorageMode;
use bruce::sema::property_format::{LeftRightDot, NonNegativeInt, PositiveInt, UTCMilliseconds, UTCSeconds, UUID4Str};
use bruce::sema::types::{
    FloOptimalPath, FloOptimalPathTypeName, FloOptimalPathVersion, FloParams, FloParamsTuning, FloParamsTypeName,
    FloParamsVersion, FloPathPenaltiesBruce, FloRecommendation, FloRerunRequest, FloRerunRequestParams,
    FloRerunRequestTypeName, FloRerunRequestVersion, FloTuningBruce, FloTuningBruceTypeName, FloTuningBruceVersion,
};
use bruce::service::{params_from_request, recommend};
use common::approx;
use serde_json::{json, Map, Value};

const HORIZON: usize = 12;
const LMP: [f64; HORIZON] = [
    28.14, 28.53, 46.38, 44.84, 44.8, 32.94, 39.68, 32.07, 30.07, 27.95, 29.87, 35.63,
];
const DIST: [f64; HORIZON] = [
    50.13, 50.13, 487.63, 487.63, 487.63, 487.63, 487.63, 54.98, 54.98, 54.98, 54.98, 487.63,
];

fn positive(value: i64) -> PositiveInt {
    PositiveInt::new(value).unwrap()
}

fn non_negative(value: i64) -> NonNegativeInt {
    NonNegativeInt::new(value).unwrap()
}

/// The request, validated as the word's constructor validates it.
fn oak_request() -> FloParams {
    let Value::Object(experimental) = json!({"UnmetLoadPenaltyEnabled": true, "UnmetLoadPenaltyWeight": 10.0}) else {
        unreachable!()
    };
    let request = FloParams {
        type_name: FloParamsTypeName,
        version: FloParamsVersion,
        g_node_alias: LeftRightDot::new("hw1.isone.me.versant.keene.oak").unwrap(),
        created_ms: UTCMilliseconds::new(1762008900000).unwrap(),
        start_unix_s: UTCSeconds::new(1762009200).unwrap(),
        step_duration_minutes: vec![positive(60); HORIZON],
        price_usd_mwh_list: LMP.iter().zip(DIST).map(|(lmp, dist)| lmp + dist).collect(),
        oat_f_list: vec![20.0; HORIZON],
        load_kwh_list: vec![6.0; HORIZON],
        rswt_f_list: vec![120.0; HORIZON],
        weather_forecast_id: UUID4Str::new("5f1c2b3a-8d4e-4f60-9a7b-1c2d3e4f5a6b").unwrap(),
        price_forecast_id: UUID4Str::new("0b6f4c1e-5a3d-4e9b-8f27-6c1d2e3f4a5b").unwrap(),
        seasonal_storage_mode: SeasonalStorageMode::BufferOnly,
        tanks_modeled: positive(1),
        gallons_per_tank: positive(120),
        temp_sensors_per_tank: positive(9),
        max_tank_temp_f: 160.0,
        initial_top_temp_f: 130.0,
        initial_middle_temp_f: 120.0,
        initial_bottom_temp_f: 110.0,
        initial_thermocline1: positive(3),
        initial_thermocline2: positive(6),
        hp_currently_on: true,
        hp_max_kw_el: 9.66,
        hp_turn_on_minutes: positive(12),
        cop_intercept: 2.731,
        cop_lwt_minus_oat_coeff: -0.007403,
        price_max_usd_mwh: 2000.0,
        price_min_usd_mwh: -100.0,
        previous_optimal_path: None,
        previous_estimate_elec_usd_mwh_now: None,
        tuning: FloParamsTuning::FloTuningBruce(Box::new(FloTuningBruce {
            type_name: FloTuningBruceTypeName,
            version: FloTuningBruceVersion,
            num_layers: positive(9),
            storage_losses_percent: 0.5,
            hp_min_kw_el: 0.0,
            hp_max_kw_th: 25.0,
            max_load_kw_th: 20.0,
            hp_constant_lift_f: 20.0,
            load_bucket_upper_kwh_list: vec![],
            rwt_intercept_by_bucket_list: vec![49.463],
            rwt_slope_by_bucket_list: vec![0.427],
            rwt_min_f: 50.0,
            rswt_penalty_enabled: true,
            rswt_penalty_weight: 0.02,
            rswt_penalty_decay: 0.9,
            rswt_penalty_exponent_rate: 0.15,
            rswt_penalty_decay_max_hour: non_negative(12),
            short_cycle_penalty_enabled: true,
            short_cycle_penalty_weight: 6.0,
            stability_penalty_enabled: true,
            stability_penalty_weight: 0.5,
            stability_penalty_decay: 0.75,
            stability_penalty_threshold_kwh: 10.0,
            stability_penalty_threshold_price_mwh: 15.0,
            stability_penalty_horizon_hours: non_negative(20),
            terminal_cost_enabled: true,
            terminal_cost_end_window_hours: non_negative(24),
            experimental,
        })),
    };
    request.validate().unwrap();
    request
}

fn tuning_of(request: &mut FloParams) -> &mut FloTuningBruce {
    let FloParamsTuning::FloTuningBruce(tuning) = &mut request.tuning else {
        panic!("oak_request is tuned for bruce")
    };
    tuning
}

/// A `flo.rerun.request` wrapping `params`, validated as the word's constructor validates it.
fn rerun(params: FloParams, hp_forced_on_steps: Vec<i64>, hp_forced_off_steps: Vec<i64>) -> FloRerunRequest {
    let request = FloRerunRequest {
        type_name: FloRerunRequestTypeName,
        version: FloRerunRequestVersion,
        params: FloRerunRequestParams::FloParams(Box::new(params)),
        hp_forced_on_steps: hp_forced_on_steps.into_iter().map(non_negative).collect(),
        hp_forced_off_steps: hp_forced_off_steps.into_iter().map(non_negative).collect(),
    };
    request.validate().unwrap();
    request
}

static RECOMMENDATION: LazyLock<FloRecommendation> = LazyLock::new(|| recommend(oak_request()).unwrap());

fn recommendation() -> &'static FloRecommendation {
    &RECOMMENDATION
}

fn is_descending_and_unique(values: &[i64]) -> bool {
    values.windows(2).all(|w| w[0] > w[1])
}

fn is_ascending(values: &[i64]) -> bool {
    values.windows(2).all(|w| w[0] <= w[1])
}

#[test]
fn test_round_trips_through_the_word() {
    let recommendation = recommendation();
    let again = FloRecommendation::from_bytes(&recommendation.to_bytes()).unwrap();
    assert_eq!(&again, recommendation);
    assert_eq!(recommendation.flo_name.as_str(), "bruce");
}

#[test]
fn test_pairs_descend_from_the_ceiling() {
    let pairs = &recommendation().pq_pairs;
    assert_eq!(pairs[0].price_x1000, 2000 * 1000);
    assert_eq!(pairs[0].quantity_x1000, 0);
    assert!(pairs.len() >= 2);
    let prices: Vec<i64> = pairs.iter().map(|p| p.price_x1000).collect();
    assert!(is_descending_and_unique(&prices));
    let quantities: Vec<i64> = pairs.iter().map(|p| p.quantity_x1000).collect();
    assert!(is_ascending(&quantities));
}

#[test]
fn test_one_path_per_pair_and_first_step_is_the_bid() {
    let recommendation = recommendation();
    assert_eq!(recommendation.optimal_path_list.len(), recommendation.pq_pairs.len());
    for (pair, path) in recommendation.pq_pairs.iter().zip(&recommendation.optimal_path_list) {
        assert_eq!(path.hp_avg_w_list[0], pair.quantity_x1000);
        assert_eq!(*path.start_unix_s, 1762009200);
        assert_eq!(path.hp_avg_w_list.len(), path.store_wh_list.len());
        assert_eq!(path.store_wh_list.len(), path.step_duration_minutes.len());
        assert_eq!(path.hp_avg_w_list.len(), HORIZON);
    }
}

#[test]
fn test_the_store_and_the_penalties_follow_each_path() {
    let recommendation = recommendation();
    let stores = recommendation.store_state_list.as_ref().unwrap();
    let penalties = recommendation.path_penalties_list.as_ref().unwrap();
    assert_eq!(stores.len(), penalties.len());
    assert_eq!(penalties.len(), recommendation.optimal_path_list.len());
    for ((path, store), charged) in recommendation.optimal_path_list.iter().zip(stores).zip(penalties) {
        let n = path.step_duration_minutes.len();
        assert_eq!(*store.store_layers, 9);
        assert_eq!(store.top_f_list.len(), n);
        assert_eq!(store.thermocline2_list.len(), n);
        assert!(store
            .thermocline1_list
            .iter()
            .zip(&store.thermocline2_list)
            .all(|(t1, t2)| 1 <= **t1 && **t1 <= **t2 && **t2 <= 9));
        assert!(store
            .top_f_list
            .iter()
            .zip(&store.middle_f_list)
            .zip(&store.bottom_f_list)
            .all(|((t, m), b)| b <= m && m <= t));
        assert_eq!(charged.rswt_penalty_usd_list.len(), n);
        assert_eq!(charged.short_cycle_penalty_usd_list.len(), n);
        let charges: Vec<f64> = charged
            .rswt_penalty_usd_list
            .iter()
            .chain(&charged.stability_penalty_usd_list)
            .chain(&charged.short_cycle_penalty_usd_list)
            .copied()
            .collect();
        assert!(charges.iter().all(|&x| x >= 0.0));
        assert!(charged.terminal_cost_usd >= 0.0);
        assert!(store.empty_store_wh < *path.store_wh_list.iter().min().unwrap());
        assert!(*path.store_wh_list.iter().max().unwrap() <= store.full_store_wh);
        assert!(charged.terminal_cost_usd <= charged.terminal_cost_empty_store_usd);
        assert!(charged.path_cost_usd >= charged.terminal_cost_usd + bruce::numerics::python_sum(charges));
    }
}

#[test]
fn test_bytes_boundary() {
    use bruce::service::recommend_bytes;

    let recommendation = recommendation();
    let reply = FloRecommendation::from_bytes(&recommend_bytes(&oak_request().to_bytes()).unwrap()).unwrap();
    assert_eq!(reply.pq_pairs, recommendation.pq_pairs);
    assert_eq!(reply.optimal_path_list, recommendation.optimal_path_list);
    assert_eq!(reply.store_state_list, recommendation.store_state_list);
}

/// The previous path starts at the slot that cleared, the request at the slot after: the plan
/// bruce compares against starts at the path's step 1, and the store it expected now is the
/// store at the end of step 0.
#[test]
fn test_the_previous_path_lines_up_from_its_second_step() {
    let request = oak_request();
    let previous = FloOptimalPath {
        type_name: FloOptimalPathTypeName,
        version: FloOptimalPathVersion,
        start_unix_s: UTCSeconds::new(*request.start_unix_s - 3600).unwrap(),
        step_duration_minutes: vec![positive(60), positive(60), positive(60)],
        hp_avg_w_list: vec![3000, 4500, 0],
        store_wh_list: vec![180000, 185000, 182000],
    };
    let request = FloParams {
        previous_optimal_path: Some(previous),
        previous_estimate_elec_usd_mwh_now: Some(89.0),
        ..request
    };
    let params = params_from_request(&request, None, None).unwrap();
    assert_eq!(params.previous_plan_hp_kwh_el_list, Some(vec![4.5, 0.0]));
    assert_eq!(params.previous_estimate_storage_kwh_now, Some(180.0));
    assert_eq!(params.previous_estimate_elec_price_mwh_now, Some(89.0));
}

/// Leaving a previous plan whose store and price came true costs money when the tuning enables
/// the penalty, and nothing when it does not.
#[test]
fn test_the_stability_penalty_is_charged_only_when_enabled() {
    use bruce::graph_optimizer::assets::base::Asset;
    use bruce::graph_optimizer::assets::heat_pump_water_tank::HeatPumpWaterTankAsset;

    for enabled in [true, false] {
        let mut request = oak_request();
        let params = params_from_request(&request, None, None).unwrap();
        let store_now_wh =
            bruce::numerics::py_round(HeatPumpWaterTankAsset::new(params).initial_state().energy * 1000.0);
        request.previous_optimal_path = Some(FloOptimalPath {
            type_name: FloOptimalPathTypeName,
            version: FloOptimalPathVersion,
            start_unix_s: UTCSeconds::new(*request.start_unix_s - 3600).unwrap(),
            step_duration_minutes: vec![positive(60); 3],
            // A plan no path matches: 1 W in each of the steps still ahead.
            hp_avg_w_list: vec![0, 1, 1],
            store_wh_list: vec![store_now_wh; 3],
        });
        request.previous_estimate_elec_usd_mwh_now = Some(request.price_usd_mwh_list[0]);
        tuning_of(&mut request).stability_penalty_enabled = enabled;
        let answer = recommend(request).unwrap();
        let charged = answer
            .path_penalties_list
            .as_ref()
            .unwrap()
            .iter()
            .flat_map(|word| &word.stability_penalty_usd_list)
            .any(|&x| x > 0.0);
        assert_eq!(charged, enabled);
    }
}

#[test]
fn test_thermoclines_map_onto_the_tunings_layers() {
    use bruce::service::thermocline_layer;

    // Nine sensors on nine layers: the observed position is the layer.
    assert_eq!([1, 3, 6, 9].map(|k| thermocline_layer(k, 9, 9)), [1, 3, 6, 9]);
    // Twelve sensors across three tanks modeled on nine layers: same fraction of the store,
    // rounded to a layer, never below the first.
    assert_eq!([1, 4, 8, 12].map(|k| thermocline_layer(k, 12, 9)), [1, 3, 6, 9]);
    // Coarser sensors than layers.
    assert_eq!([1, 2, 3].map(|k| thermocline_layer(k, 3, 9)), [3, 6, 9]);
}

#[test]
fn test_params_take_the_layers_from_the_tuning() {
    let mut request = oak_request();
    let params = params_from_request(&request, None, None).unwrap();
    assert_eq!(params.num_layers, *tuning_of(&mut request).num_layers);
    assert_eq!((params.initial_thermocline1, params.initial_thermocline2), (3, 6));
}

#[test]
fn test_a_rerun_request_puts_the_forced_steps_on_the_optimizer_params() {
    let params = params_from_request(&oak_request(), Some(vec![1, 4]), Some(vec![2])).unwrap();
    assert_eq!(params.hp_forced_on_steps, vec![1, 4]);
    assert_eq!(params.hp_forced_off_steps, vec![2]);
}

fn experimental(value: Value) -> Map<String, Value> {
    let Value::Object(map) = value else {
        panic!("not an object")
    };
    map
}

#[test]
fn test_a_002_request_is_read_as_005_with_the_unmet_load_penalty_off() {
    use bruce::service::flo_params_from_bytes;

    let raw = std::fs::read("src/sema/samples/flo.params.002.json").unwrap();
    let mut params = flo_params_from_bytes(&raw).unwrap();
    assert_eq!(params.to_dict()["Version"], "005");
    assert_eq!(params.g_node_alias.as_str(), "hw1.isone.me.versant.keene.oak");
    let tuning = tuning_of(&mut params);
    assert_eq!(tuning.to_dict()["Version"], "003");
    assert_eq!(
        tuning.experimental,
        experimental(json!({"UnmetLoadPenaltyEnabled": false, "UnmetLoadPenaltyWeight": 10.0}))
    );
}

#[test]
fn test_a_003_request_is_read_as_005_with_its_knobs_in_experimental() {
    use bruce::service::flo_params_from_bytes;

    let raw = std::fs::read("src/sema/samples/flo.params.003.json").unwrap();
    let mut params = flo_params_from_bytes(&raw).unwrap();
    assert_eq!(params.to_dict()["Version"], "005");
    assert_eq!(
        tuning_of(&mut params).experimental,
        experimental(json!({"UnmetLoadPenaltyEnabled": true, "UnmetLoadPenaltyWeight": 10.0}))
    );
}

#[test]
fn test_mode_tracking_defaults_on_when_its_experimental_key_is_absent() {
    let params = params_from_request(&oak_request(), None, None).unwrap();
    assert!(params.heat_pump_mode_tracking_enabled);
}

#[test]
fn test_mode_tracking_is_read_from_experimental() {
    let mut request = oak_request();
    tuning_of(&mut request)
        .experimental
        .insert("HeatPumpModeTrackingEnabled".into(), Value::Bool(false));
    let params = params_from_request(&request, None, None).unwrap();
    assert!(!params.heat_pump_mode_tracking_enabled);
}

#[test]
fn test_a_knob_missing_from_experimental_is_refused_by_name() {
    let mut request = oak_request();
    tuning_of(&mut request)
        .experimental
        .shift_remove("UnmetLoadPenaltyWeight");
    let error = params_from_request(&request, None, None).unwrap_err();
    assert!(error.contains("UnmetLoadPenaltyWeight"), "{error}");
}

#[test]
fn test_the_unmet_load_series_is_echoed_in_experimental() {
    let recommendation = recommend(oak_request()).unwrap();
    let penalties = recommendation.path_penalties_list.as_ref().unwrap();
    for (word, path) in penalties.iter().zip(&recommendation.optimal_path_list) {
        let series = word.experimental["UnmetLoadPenaltyUsdList"].as_array().unwrap();
        assert_eq!(series.len(), path.hp_avg_w_list.len());
        assert!(series.iter().all(|v| v.as_f64().unwrap() >= 0.0));
    }
}

#[test]
fn test_a_001_request_names_the_version_bruce_reads() {
    use bruce::service::flo_params_from_bytes;

    let raw = std::fs::read("src/sema/samples/flo.params.001.json").unwrap();
    let error = flo_params_from_bytes(&raw).unwrap_err();
    assert!(error.contains("bruce reads flo.params 005 and this is 001"), "{error}");
}

#[test]
fn test_a_rerun_of_an_older_params_names_the_version_bruce_reads() {
    use bruce::service::flo_to_solve;

    let params: Value =
        serde_json::from_str(&std::fs::read_to_string("src/sema/samples/flo.params.001.json").unwrap()).unwrap();
    let request = FloRerunRequest::from_dict(&json!({
        "Params": params,
        "HpForcedOnSteps": [],
        "HpForcedOffSteps": [],
        "TypeName": "flo.rerun.request",
        "Version": "003",
    }))
    .unwrap();
    let error = flo_to_solve(&request.into()).unwrap_err();
    assert!(error.contains("bruce reads flo.params 005 and this is 001"), "{error}");
}

fn cheapest(recommendation: &FloRecommendation) -> (&FloOptimalPath, &FloPathPenaltiesBruce) {
    let penalties = recommendation.path_penalties_list.as_ref().unwrap();
    let index = bruce::py::min_by_key(0..penalties.len(), |&i| penalties[i].path_cost_usd).unwrap();
    (&recommendation.optimal_path_list[index], &penalties[index])
}

#[test]
fn test_forced_off_steps_are_zero_and_cost_more() {
    let (path, charged) = cheapest(recommendation());
    let running: Vec<i64> = path
        .hp_avg_w_list
        .iter()
        .enumerate()
        .filter(|(_, &watts)| watts > 0)
        .map(|(i, _)| i as i64)
        .take(2)
        .collect();
    assert_eq!(running.len(), 2);
    let again = recommend(rerun(oak_request(), vec![], running.clone())).unwrap();
    for solved in &again.optimal_path_list {
        assert_eq!(solved.hp_avg_w_list[running[0] as usize], 0);
        assert_eq!(solved.hp_avg_w_list[running[1] as usize], 0);
    }
    let (_, again_charged) = cheapest(&again);
    assert!(again_charged.path_cost_usd > charged.path_cost_usd);
}

/// A cold store has room for a full step of heat, so forcing the first step on (the heat pump
/// starts off) is the turn-on-derated maximum: the nameplate with HpTurnOnMinutes taken off
/// the front. The action grid lands on the nearest step under that.
#[test]
fn test_forced_on_steps_run_at_the_heat_pumps_maximum() {
    let request = FloParams {
        initial_top_temp_f: 80.0,
        initial_middle_temp_f: 75.0,
        initial_bottom_temp_f: 70.0,
        hp_currently_on: false,
        ..oak_request()
    };
    let again = recommend(rerun(request.clone(), vec![0], vec![])).unwrap();
    let derated =
        bruce::numerics::py_round(request.hp_max_kw_el * (1.0 - *request.hp_turn_on_minutes as f64 / 60.0) * 1000.0);
    for solved in &again.optimal_path_list {
        let watts = solved.hp_avg_w_list[0];
        assert!((watts - derated).abs() <= 40, "{watts}");
    }
}

/// The house deficit (docs/house_thermal_mass.md), its knobs in
/// Experimental. The chc mass flow makes the chc heat at the request's RSWT (120 F) its load
/// (6 kWh).
fn deficit_request(knobs: Value) -> FloParams {
    let mut request = oak_request();
    let defaults = json!({
        "DeficitEnabled": true,
        "ChcDeltaTInterceptF": -24.556,
        "ChcDeltaTSwtCoeff": 0.305,
        "ChcMassFlowKgH": 771,
        "Rho": 1.2,
        "DeficitMaxKwh": 4.0,
        "InitialDeficitKwh": 2.0,
        "DeficitStepKwh": 2.0,
        "ComfortCostWeight": 0.3,
        "DeficitHoldingCostWeight": 0.2,
    });
    let tuning = tuning_of(&mut request);
    tuning.experimental.extend(experimental(defaults));
    tuning.experimental.extend(experimental(knobs));
    request
}

#[test]
fn test_the_deficit_is_off_without_its_key() {
    let params = params_from_request(&oak_request(), None, None).unwrap();
    assert!(!params.deficit_enabled);
    assert!(params.rswt_penalty_enabled);
}

/// The knobs are in distribution kWh; bruce multiplies the chc mass flow and every deficit in kWh
/// by rho (1.2), to work in heat pump thermal kWh.
#[test]
fn test_the_deficit_knobs_are_read_from_experimental() {
    let params = params_from_request(&deficit_request(json!({})), None, None).unwrap();
    assert!(params.deficit_enabled);
    assert_eq!(params.chc_delta_t_intercept_f, Some(-24.556));
    assert_eq!(params.chc_delta_t_swt_coeff, Some(0.305));
    assert!(approx(params.chc_mass_flow_kg_h.unwrap(), 771.0 * 1.2, None, None));
    assert!(approx(params.deficit_max_kwh.unwrap(), 4.0 * 1.2, None, None));
    assert!(approx(params.initial_deficit_kwh, 2.0 * 1.2, None, None));
    assert!(approx(params.deficit_step_kwh, 2.0 * 1.2, None, None));
    assert_eq!(
        (params.comfort_cost_weight, params.deficit_holding_cost_weight),
        (0.3, 0.2)
    );
}

/// With rho applied, the chc heat at the request's RSWT is its load in heat pump thermal kWh, as
/// the scada's RSWT has it: (6 / rho) distribution kWh times rho.
#[test]
fn test_the_chc_heat_at_the_rswt_is_the_load() {
    let request = oak_request();
    let (load, rswt) = (request.load_kwh_list[0], request.rswt_f_list[0]);
    let rho = 1.2;
    let delta_t_c = (-24.556 + 0.305 * rswt) * 5.0 / 9.0;
    let mass_flow = load / rho * 3600.0 / (4.184 * delta_t_c);
    let request = deficit_request(json!({"Rho": rho, "ChcMassFlowKgH": mass_flow}));
    let params = params_from_request(&request, None, None).unwrap();
    assert!(approx(params.chc_heat_kwh(rswt, 1.0), load, None, None));
}

#[test]
fn test_rho_must_be_positive() {
    let error = params_from_request(&deficit_request(json!({"Rho": 0.0})), None, None).unwrap_err();
    assert!(error.contains("Rho"), "{error}");
}

#[test]
fn test_the_optional_deficit_knobs_default_as_the_params_do() {
    let mut request = deficit_request(json!({}));
    for key in [
        "InitialDeficitKwh",
        "DeficitStepKwh",
        "ComfortCostWeight",
        "DeficitHoldingCostWeight",
    ] {
        tuning_of(&mut request).experimental.shift_remove(key).unwrap();
    }
    let params = params_from_request(&request, None, None).unwrap();
    assert_eq!(params.initial_deficit_kwh, 0.0);
    assert!(approx(params.deficit_step_kwh, 1.0 * 1.2, None, None));
    assert_eq!(
        (params.comfort_cost_weight, params.deficit_holding_cost_weight),
        (0.1, 0.1)
    );
}

#[test]
fn test_a_required_deficit_knob_missing_is_refused_by_name() {
    for key in [
        "ChcDeltaTInterceptF",
        "ChcDeltaTSwtCoeff",
        "ChcMassFlowKgH",
        "Rho",
        "DeficitMaxKwh",
    ] {
        let mut request = deficit_request(json!({}));
        tuning_of(&mut request).experimental.shift_remove(key).unwrap();
        let error = params_from_request(&request, None, None).unwrap_err();
        assert!(error.contains(key), "{error}");
    }
}

static DEFICIT_RECOMMENDATION: LazyLock<FloRecommendation> =
    LazyLock::new(|| recommend(deficit_request(json!({}))).unwrap());

fn floats(value: &Value) -> Vec<f64> {
    value.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()
}

#[test]
fn test_a_deficit_request_bids_like_any_other() {
    let recommendation = &*DEFICIT_RECOMMENDATION;
    let pairs = &recommendation.pq_pairs;
    assert_eq!((pairs[0].price_x1000, pairs[0].quantity_x1000), (2000 * 1000, 0));
    assert!(pairs.len() >= 2);
    let prices: Vec<i64> = pairs.iter().map(|p| p.price_x1000).collect();
    assert!(is_descending_and_unique(&prices));
    let quantities: Vec<i64> = pairs.iter().map(|p| p.quantity_x1000).collect();
    assert!(is_ascending(&quantities));
    let penalties = recommendation.path_penalties_list.as_ref().unwrap();
    assert_eq!(recommendation.optimal_path_list.len(), pairs.len());
    assert_eq!(penalties.len(), pairs.len());
    for ((pair, path), charged) in pairs.iter().zip(&recommendation.optimal_path_list).zip(penalties) {
        assert_eq!(path.hp_avg_w_list[0], pair.quantity_x1000);
        assert_eq!(path.hp_avg_w_list.len(), HORIZON);
        // The deficit replaces the RSWT penalty; its comfort cost is echoed in experimental.
        assert!(charged.rswt_penalty_usd_list.iter().all(|&x| x == 0.0));
        let comfort = floats(&charged.experimental["ComfortCostUsdList"]);
        assert_eq!(comfort.len(), HORIZON);
        assert!(comfort.iter().all(|&x| x >= 0.0));
    }
}

#[test]
fn test_a_deficit_bid_at_the_forecast_price_is_the_shortest_path() {
    use bruce::graph_optimizer::assets::base::Asset;
    use bruce::graph_optimizer::assets::heat_pump_water_tank::HeatPumpWaterTankAsset;
    use bruce::graph_optimizer::Graph;

    let params = params_from_request(&deficit_request(json!({})), None, None).unwrap();
    let forecast = params.elec_price_mwh[0];
    let mut graph = Graph::new(HeatPumpWaterTankAsset::new(params)).unwrap();
    assert_eq!(graph.asset.get_deficit_levels_kwh().len(), 3);
    graph.find_shortest_path();
    let initial = graph.node(graph.find_initial_node().unwrap());
    assert_eq!(initial.deficit, 1);
    let planned_kwh = graph.edge(initial.best_edge.unwrap()).elec_used_kwh.max(0.0);
    let pairs = graph.generate_bid(forecast, None).unwrap();
    // Pair i holds for prices in (price_{i+1}, price_i].
    let at_forecast = pairs.iter().rfind(|p| p.price_mwh >= forecast).unwrap();
    assert!(approx(at_forecast.quantity_kwh, planned_kwh, None, None));
}

/// The deficits come back in distribution kWh, as the request states them: from the initial
/// deficit, within [0, DeficitMaxKwh], on the levels' step.
#[test]
fn test_a_deficit_path_carries_the_house_deficit() {
    for charged in DEFICIT_RECOMMENDATION.path_penalties_list.as_ref().unwrap() {
        let heat = floats(&charged.experimental["HouseHeatKwhList"]);
        let deficit = floats(&charged.experimental["HouseDeficitKwhList"]);
        let level = floats(&charged.experimental["HouseDeficitLevelKwhList"]);
        assert_eq!(heat.len(), HORIZON);
        assert_eq!((deficit.len(), level.len()), (HORIZON + 1, HORIZON + 1));
        assert!(heat.iter().all(|&x| x >= 0.0));
        assert!(approx(deficit[0], 2.0, None, None) && approx(level[0], 2.0, None, None));
        assert!(deficit.iter().all(|&x| (0.0..=4.0 + 1e-9).contains(&x)));
        assert!(level.iter().all(|x| [0.0, 2.0, 4.0].contains(x)));
        let max = charged.experimental["HouseDeficitMaxKwh"].as_f64().unwrap();
        assert!(approx(max, 4.0, None, None));
        assert!(charged.experimental["TerminalDeficitCostUsd"].as_f64().unwrap() >= 0.0);
    }
}

/// A store left empty with the house owed heat: the deficit's terminal cost would put
/// TerminalCostUsd above an empty store's (axiom TerminalCostBound), so it is reported on its own
/// and only added to the path cost.
#[test]
fn test_the_deficit_left_at_the_end_is_not_in_the_terminal_cost() {
    let request = FloParams {
        initial_top_temp_f: 100.0,
        initial_middle_temp_f: 95.0,
        initial_bottom_temp_f: 90.0,
        ..deficit_request(json!({"InitialDeficitKwh": 4.0}))
    };
    let answer = recommend(rerun(request, vec![], (0..HORIZON as i64).collect())).unwrap();
    let charged = &answer.path_penalties_list.as_ref().unwrap()[0];
    assert!(charged.terminal_cost_usd <= charged.terminal_cost_empty_store_usd);
    assert!(charged.experimental["TerminalDeficitCostUsd"].as_f64().unwrap() > 0.0);
}
