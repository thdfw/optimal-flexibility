//! House deficit: a node dimension like modes, kept out of the state and the transition matrix.
//!
//! See docs/house_thermal_mass.md. Needs the cached transition matrix for
//! the default geometry, and for the small tank of the behaviour tests (120 gallons, 9 layers).

mod common;

use std::borrow::Cow;
use std::collections::HashSet;

use bruce::graph_optimizer::assets::base::Asset;
use bruce::graph_optimizer::assets::heat_pump_water_tank::{
    HeatPumpWaterTankAction, HeatPumpWaterTankAsset, HeatPumpWaterTankParams, HeatPumpWaterTankState,
};
use bruce::graph_optimizer::Graph;
use bruce::numerics::python_sum;
use common::approx;

const HORIZON: usize = 4;

fn close(actual: f64, expected: f64) -> bool {
    approx(actual, expected, None, None)
}

fn params(overrides: impl FnOnce(&mut HeatPumpWaterTankParams)) -> Result<HeatPumpWaterTankParams, String> {
    let mut values = HeatPumpWaterTankParams::new(
        1762009200,
        "test".into(),
        vec![80.0, 300.0, 300.0, 60.0],
        vec![120.0; HORIZON],
        vec![6.0; HORIZON],
        vec![20.0; HORIZON],
    );
    values.horizon = HORIZON;
    values.initial_top_temp = 130.0;
    values.initial_middle_temp = 120.0;
    values.initial_bottom_temp = 110.0;
    values.initial_thermocline1 = 3;
    values.initial_thermocline2 = 6;
    overrides(&mut values);
    values.validated()
}

fn deficit_on(p: &mut HeatPumpWaterTankParams) {
    p.deficit_enabled = true;
    p.chc_delta_t_intercept_f = Some(-24.556);
    p.chc_delta_t_swt_coeff = Some(0.305);
    p.chc_mass_flow_kg_h = Some(1000.0);
    p.deficit_max_kwh = Some(2.5);
}

fn asset_off() -> HeatPumpWaterTankAsset {
    HeatPumpWaterTankAsset::new(params(|_| {}).unwrap())
}

/// The deficit on, then `overrides`.
fn asset_on(overrides: impl FnOnce(&mut HeatPumpWaterTankParams)) -> HeatPumpWaterTankAsset {
    HeatPumpWaterTankAsset::new(
        params(|p| {
            deficit_on(p);
            overrides(p);
        })
        .unwrap(),
    )
}

fn uniform_state(asset: &HeatPumpWaterTankAsset, temp: f64) -> HeatPumpWaterTankState {
    let n = asset.params.num_layers;
    asset
        .state_space
        .iter()
        .find(|s| s.top_temp == temp && s.thermocline1 == n && s.thermocline2 == n)
        .unwrap()
        .clone()
}

fn off_action(
    asset: &HeatPumpWaterTankAsset,
    state: &HeatPumpWaterTankState,
    deficit: usize,
) -> HeatPumpWaterTankAction {
    let actions = asset.get_available_actions(state, 0, 0, deficit);
    bruce::py::min_by_key(actions.iter(), |(a, _)| a.heat_to_store_kwh)
        .unwrap()
        .0
        .clone()
}

#[test]
fn test_deficit_off_is_one_level() {
    let asset = asset_off();
    assert_eq!(asset.get_deficit_levels_kwh(), vec![0.0]);
    assert_eq!(asset.initial_deficit_index(), 0);
}

#[test]
fn test_levels_end_at_deficit_max_and_initial_deficit_snaps_to_nearest() {
    let asset = asset_on(|p| p.initial_deficit_kwh = 1.4);
    assert_eq!(asset.get_deficit_levels_kwh(), vec![0.0, 1.0, 2.0, 2.5]);
    assert_eq!(asset.initial_deficit_index(), 1);
}

#[test]
fn test_deficit_enabled_requires_chc_params() {
    let error = params(|p| p.deficit_enabled = true).unwrap_err();
    assert!(error.contains("deficit_enabled requires"), "{error}");
}

#[test]
fn test_chc_heat_kwh() {
    let params = params(deficit_on).unwrap();
    // 1000 kg/h over 1 h, delta T = -24.556 + 0.305 * 120 = 12.044 °F
    let expected = 1000.0 * 4.184 / 3600.0 * 12.044 * 5.0 / 9.0;
    assert!(close(params.chc_heat_kwh(120.0, 1.0), expected));
    assert_eq!(params.chc_heat_kwh(50.0, 1.0), 0.0);
}

#[test]
fn test_deficit_levels_multiply_nodes() {
    let off = Graph::new(asset_off()).unwrap();
    let on = Graph::new(asset_on(|p| p.initial_deficit_kwh = 2.0)).unwrap();
    assert_eq!(on.nodes[0].len(), 4 * off.nodes[0].len());
    assert_eq!(on.node(on.find_initial_node().unwrap()).deficit, 2);
}

#[test]
fn test_deficit_off_keeps_the_cached_actions() {
    let asset = asset_off();
    let state = uniform_state(&asset, 100.0);
    let actions = asset.get_available_actions(&state, 0, 0, 0);
    assert!(matches!(actions, Cow::Borrowed(_)));
    assert!(actions.iter().all(|(action, _)| action.house_heat_kwh.is_none()));
}

/// Tank at 100 °F, heat pump off: the house takes Q_chc(100 °F) < load, and the heat pump still
/// makes (about) nothing.
#[test]
fn test_cold_tank_discharge_gives_the_house_its_chc_heat() {
    let asset = asset_on(|_| {});
    let state = uniform_state(&asset, 100.0);
    let off = off_action(&asset, &state, 0);
    let house = off.house_heat_kwh.unwrap();
    assert!(close(asset.edge_swt_f(&state, &off, 0), 100.0));
    assert!(close(house, asset.params.chc_heat_kwh(100.0, 1.0)));
    assert!(house < asset.params.load_kwh[0]);
    assert!((0.0..0.1 + 1e-9).contains(&asset.hp_heat_out_kwh(&state, &off, 0)));
}

/// Tank at 160 °F: the house takes the load plus the deficit it is owed.
#[test]
fn test_hot_tank_repays_at_most_the_deficit() {
    let asset = asset_on(|_| {});
    let state = uniform_state(&asset, 160.0);
    let load = asset.params.load_kwh[0];
    assert!(close(off_action(&asset, &state, 0).house_heat_kwh.unwrap(), load));
    assert!(close(off_action(&asset, &state, 2).house_heat_kwh.unwrap(), load + 2.0));
}

/// A fill-to-full that fits when the house takes the load may not when it also takes the deficit
/// it is owed: the node then offers the full-power action instead.
#[test]
fn test_no_action_needs_more_than_the_heat_pumps_maximum() {
    let asset = asset_on(|p| p.deficit_step_kwh = 2.5);
    let full_power = |actions: &[(HeatPumpWaterTankAction, i32)]| actions.iter().any(|(_, next_mode)| *next_mode != 0);
    let mut replaced = 0;
    for mode in asset.get_modes() {
        // Within 2%: actions are rounded to 0.1 kWh, and the max is worked out at the load's COP.
        let max_elec_kwh = 1.02 * asset.max_hp_elec_in_kwh(0, asset.turn_on_minutes(0, mode));
        for state in asset.state_space.iter().step_by(5) {
            // At no deficit the house never takes more than the load, so every fill fits.
            let fits = !full_power(&asset.get_available_actions(state, 0, mode, 0));
            for deficit in 0..asset.get_deficit_levels_kwh().len() {
                let available = asset.get_available_actions(state, 0, mode, deficit);
                for (action, _) in available.iter() {
                    assert!(asset.elec_used_kwh(state, action, 0) <= max_elec_kwh);
                }
                if fits && full_power(&available) {
                    replaced += 1;
                }
            }
        }
    }
    assert!(replaced > 0);
}

/// Cold tank, D = 0: D' = load - Q_chc(100 °F) ≈ 2.16 kWh lies between levels 2 and 2.5.
#[test]
fn test_deficit_splits_between_two_levels_like_the_tank_states() {
    let asset = asset_on(|_| {});
    let state = uniform_state(&asset, 100.0);
    let off = off_action(&asset, &state, 0);
    let d_next = asset.next_deficit_kwh(0.0, &off, 0);
    let successors = asset.deficit_successors(&state, 0, &off, 0);
    assert_eq!(successors.iter().map(|(i, _)| *i).collect::<Vec<_>>(), vec![2, 3]);
    assert!(close(python_sum(successors.iter().map(|(_, w)| *w)), 1.0));
    let levels = asset.get_deficit_levels_kwh();
    assert!(close(
        python_sum(successors.iter().map(|(i, w)| w * levels[*i])),
        d_next
    ));
}

#[test]
fn test_deficit_is_clipped_to_its_range() {
    let asset = asset_on(|_| {});
    let cold = uniform_state(&asset, 100.0);
    assert_eq!(
        asset.deficit_successors(&cold, 3, &off_action(&asset, &cold, 3), 0),
        vec![(3, 1.0)]
    );
    // Hot tank with D = 1 kWh: the house takes load + D, so D' = 0.
    let hot = uniform_state(&asset, 160.0);
    assert_eq!(
        asset.deficit_successors(&hot, 1, &off_action(&asset, &hot, 1), 0),
        vec![(0, 1.0)]
    );
}

#[test]
fn test_the_deficit_grows_by_the_load_the_house_misses() {
    let asset = asset_on(|_| {});
    let state = uniform_state(&asset, 100.0);
    let off = off_action(&asset, &state, 0);
    let expected = 1.0 + asset.params.load_kwh[0] - asset.params.chc_heat_kwh(100.0, 1.0);
    assert!(close(asset.next_deficit_kwh(1.0, &off, 0), expected));
}

#[test]
fn test_graph_edges_combine_tank_and_deficit_weights() {
    let mut g = Graph::new(asset_on(|_| {})).unwrap();
    assert!(g.edge_list.iter().any(|edge| {
        let deficits: HashSet<usize> = edge.heads.iter().map(|h| g.node(*h).deficit).collect();
        deficits.len() > 1
    }));
    for edge in &g.edge_list {
        assert!(close(python_sum(edge.weights.iter().copied()), 1.0));
    }
    g.find_shortest_path();
    let start = g.node(g.find_initial_node().unwrap());
    assert_eq!(g.rollout(start.best_edge.unwrap(), None).len(), HORIZON);
}

#[test]
fn test_deficit_turns_the_rswt_penalty_off() {
    for (asset, penalized) in [(asset_off(), true), (asset_on(|_| {}), false)] {
        let state = uniform_state(&asset, 100.0);
        let action = off_action(&asset, &state, 0);
        let next_state = asset.successors(&state, &action, 0)[0].0.clone();
        assert_eq!(asset.rswt_penalty(&state, &next_state, &action, 0) > 0.0, penalized);
    }
}

/// The house heat of an edge depends on the node's deficit, so the penalty must look the action up
/// among that node's own.
#[test]
fn test_a_full_power_start_is_no_short_cycle_at_any_deficit() {
    let asset = asset_on(|p| p.short_cycle_penalty_enabled = true);
    let mut penalized_fills = 0;
    for deficit in 0..asset.get_deficit_levels_kwh().len() {
        let mut full_power_starts = 0;
        for state in asset.state_space.iter().step_by(20) {
            for (action, next_mode) in asset.get_available_actions(state, 0, 0, deficit).iter() {
                let penalty = asset.short_cycle_penalty(state, action, 0, 0, deficit);
                assert_eq!(
                    asset.edge_terms(state, action, 0, 0, deficit).short_cycle_penalty,
                    penalty
                );
                if *next_mode == 1 {
                    full_power_starts += 1;
                    assert_eq!(penalty, 0.0);
                } else if penalty > 0.0 {
                    penalized_fills += 1;
                }
            }
        }
        assert!(full_power_starts > 0);
    }
    // A start that only tops the tank up is still charged.
    assert!(penalized_fills > 0);
}

#[test]
fn test_heat_clipped_at_deficit_max_is_charged_as_unmet_load() {
    let asset = asset_on(|_| {});
    let state = uniform_state(&asset, 100.0);
    assert_eq!(asset.clipped_heat_cost(0, &off_action(&asset, &state, 0), 0), 0.0);
    let at_max = off_action(&asset, &state, 3);
    let clipped = asset.next_deficit_kwh(2.5, &at_max, 0) - 2.5;
    assert!(clipped > 0.0);
    let expected = asset.params.unmet_load_penalty_weight * asset.max_heat_price_kwh * clipped;
    assert!(close(asset.clipped_heat_cost(3, &at_max, 0), expected));
    assert!(close(
        asset.deficit_cost(&state, 3, &at_max, 0),
        expected + asset.comfort_cost(3, &at_max, 0)
    ));
}

#[test]
fn test_comfort_cost_is_quadratic_in_the_deficit_reached() {
    let asset = asset_on(|p| {
        p.comfort_cost_weight = 0.2;
        p.deficit_holding_cost_weight = 0.0;
    });
    let state = uniform_state(&asset, 100.0);
    let action = off_action(&asset, &state, 0);
    let d = asset.next_deficit_kwh(0.0, &action, 0);
    assert!(0.0 < d && d < 2.5);
    let expected = 0.2 * asset.max_heat_price_kwh * d * d / 2.5;
    assert!(close(asset.comfort_cost(0, &action, 0), expected));
    // Past D_max the comfort cost stops at its value at D_max; the clipped heat takes over.
    let at_max = off_action(&asset, &state, 3);
    assert!(close(
        asset.comfort_cost(3, &at_max, 0),
        0.2 * asset.max_heat_price_kwh * 2.5
    ));
    let off = asset_on(|p| {
        p.comfort_cost_weight = 0.0;
        p.deficit_holding_cost_weight = 0.0;
    });
    let state = uniform_state(&off, 100.0);
    assert_eq!(off.comfort_cost(0, &off_action(&off, &state, 0), 0), 0.0);
    assert!(params(|_| {}).unwrap().comfort_cost_weight > 0.0);
}

/// Even the first kWh borrowed from the house costs something: v * p_max per kWh and hour.
#[test]
fn test_the_holding_cost_is_linear_in_the_deficit_reached() {
    let asset = asset_on(|p| {
        p.comfort_cost_weight = 0.0;
        p.deficit_holding_cost_weight = 0.3;
    });
    let state = uniform_state(&asset, 100.0);
    let action = off_action(&asset, &state, 0);
    let d = asset.next_deficit_kwh(0.0, &action, 0);
    assert!(0.0 < d && d < 2.5);
    assert!(close(
        asset.comfort_cost(0, &action, 0),
        0.3 * asset.max_heat_price_kwh * d
    ));
    let both = asset_on(|p| {
        p.comfort_cost_weight = 0.2;
        p.deficit_holding_cost_weight = 0.3;
    });
    let expected = both.max_heat_price_kwh * (0.3 * d + 0.2 * d * d / 2.5);
    assert!(close(both.comfort_cost(0, &action, 0), expected));
    assert!(params(|_| {}).unwrap().deficit_holding_cost_weight > 0.0);
}

#[test]
fn test_deficit_left_at_the_end_is_charged() {
    let asset = asset_on(|_| {});
    let (p_ref, cop_bar) = asset.terminal_end_window_stats();
    assert_eq!(asset.terminal_deficit_cost(0), 0.0);
    assert!(close(asset.terminal_deficit_cost(3), p_ref / cop_bar * 2.5));
    let disabled = asset_on(|p| p.terminal_cost_enabled = false);
    assert_eq!(disabled.terminal_deficit_cost(3), 0.0);
}

#[test]
fn test_terminal_nodes_carry_the_deficit_cost() {
    let g = Graph::new(asset_on(|_| {})).unwrap();
    let state_index = g.nodes[HORIZON][0].state.index;
    let terminal = &g.nodes_by.as_ref().unwrap()[HORIZON];
    let no_debt = g.node(terminal[&(state_index, 0, 0)]).pathcost;
    let debt = g.node(terminal[&(state_index, 0, 3)]).pathcost;
    assert!(close(debt - no_debt, g.asset.terminal_deficit_cost(3)));
    assert!(debt > no_debt);
}

// Behaviour: a small tank (120 gallons, 9 layers) and a 6 kWh load, so that the tank alone cannot
// carry the house through a 4 hour peak. The chc mass flow makes the chc heat at RSWT the load.
const B_HORIZON: usize = 12;
const PEAK: [f64; B_HORIZON] = [
    40.0, 40.0, 40.0, 40.0, 500.0, 500.0, 500.0, 500.0, 40.0, 40.0, 40.0, 40.0,
];
const PEAK_HOURS: std::ops::Range<usize> = 4..8;
const B_LOAD: f64 = 6.0;
const B_DEFICIT_MAX: f64 = 6.0;
/// The house can carry this peak only if the heat pump can fill the tank and repay the house around
/// it; the default 9.66 kW cannot, and runs during the peak.
const PEAK_HP_MAX_KW: f64 = 12.0;

struct Step {
    elec_kwh: f64,
    house_kwh: f64,
    /// At the end of the step, as the plan's house heat leaves it.
    deficit_kwh: f64,
}

fn plan(
    deficit: bool,
    prices: [f64; B_HORIZON],
    overrides: impl FnOnce(&mut HeatPumpWaterTankParams),
) -> (f64, Vec<Step>) {
    let mut values = HeatPumpWaterTankParams::new(
        1762009200,
        "test".into(),
        prices.to_vec(),
        vec![120.0; B_HORIZON],
        vec![B_LOAD; B_HORIZON],
        vec![20.0; B_HORIZON],
    );
    values.horizon = B_HORIZON;
    values.num_layers = 9;
    values.storage_volume_gallons = 120.0;
    values.initial_top_temp = 130.0;
    values.initial_middle_temp = 120.0;
    values.initial_bottom_temp = 110.0;
    values.initial_thermocline1 = 3;
    values.initial_thermocline2 = 6;
    values.stability_penalty_enabled = false;
    if deficit {
        values.deficit_enabled = true;
        values.chc_delta_t_intercept_f = Some(-24.556);
        values.chc_delta_t_swt_coeff = Some(0.305);
        values.chc_mass_flow_kg_h = Some(B_LOAD * 3600.0 / (4.184 * (-24.556 + 0.305 * 120.0) * 5.0 / 9.0));
        values.deficit_max_kwh = Some(B_DEFICIT_MAX);
        values.deficit_step_kwh = 2.0;
    }
    overrides(&mut values);
    let mut graph = Graph::new(HeatPumpWaterTankAsset::new(values.validated().unwrap())).unwrap();
    graph.find_shortest_path();
    let initial = graph.node(graph.find_initial_node().unwrap());
    let mut d = graph.asset.params.initial_deficit_kwh;
    let steps: Vec<Step> = graph
        .rollout(initial.best_edge.unwrap(), None)
        .into_iter()
        .map(|(id, _)| {
            let edge = graph.edge(id);
            let house_kwh = edge.action.house_heat_kwh.unwrap_or(B_LOAD);
            d = (d + (B_LOAD - house_kwh)).clamp(0.0, B_DEFICIT_MAX);
            Step {
                elec_kwh: edge.elec_used_kwh,
                house_kwh,
                deficit_kwh: d,
            }
        })
        .collect();
    assert_eq!(steps.len(), B_HORIZON);
    (initial.pathcost, steps)
}

fn elec(steps: &[Step]) -> f64 {
    steps.iter().map(|s| s.elec_kwh).sum()
}

fn max_deficit(steps: &[Step]) -> f64 {
    steps.iter().map(|s| s.deficit_kwh).fold(f64::NEG_INFINITY, f64::max)
}

#[test]
fn test_the_house_carries_the_peak_the_tank_cannot() {
    let (cost_off, off) = plan(false, PEAK, |p| p.hp_max_kw_elec = PEAK_HP_MAX_KW);
    let (cost_on, on) = plan(true, PEAK, |p| p.hp_max_kw_elec = PEAK_HP_MAX_KW);
    // Without the house, the tank runs out and the heat pump runs during the peak.
    assert!(elec(&off[PEAK_HOURS]) > 1.0);
    // With it, the house gives up heat during the peak instead, and the plan is cheaper.
    assert!(elec(&on[PEAK_HOURS]) < 0.1);
    assert!(max_deficit(&on[PEAK_HOURS]) > 2.0);
    assert!(cost_on < cost_off);
}

#[test]
fn test_the_deficit_is_repaid_after_the_peak() {
    let (_, on) = plan(true, PEAK, |p| p.hp_max_kw_elec = PEAK_HP_MAX_KW);
    let after = &on[PEAK_HOURS.end..];
    assert!(after.iter().any(|s| s.house_kwh > B_LOAD + 0.5));
    assert!(after[after.len() - 1].deficit_kwh < max_deficit(after) - 1.0);
}

#[test]
fn test_a_heavier_comfort_cost_keeps_the_house_further_from_its_max() {
    let (_, light) = plan(true, PEAK, |p| {
        p.hp_max_kw_elec = PEAK_HP_MAX_KW;
        p.comfort_cost_weight = 0.1;
    });
    let (_, heavy) = plan(true, PEAK, |p| {
        p.hp_max_kw_elec = PEAK_HP_MAX_KW;
        p.comfort_cost_weight = 1.0;
    });
    assert!(max_deficit(&heavy) < max_deficit(&light) - 1.0);
    let total = |steps: &[Step]| steps.iter().map(|s| s.deficit_kwh).sum::<f64>();
    assert!(total(&heavy) < total(&light));
}

/// Even without a comfort cost, the deficit is a debt: with nothing to gain from holding it, the
/// plan repays it, and never sits at its max. (Its last hours are left out: the deficit left at
/// the end of the horizon is priced by the terminal cost.)
#[test]
fn test_flat_prices_do_not_leave_the_house_underheated() {
    let (_, flat) = plan(true, [60.0; B_HORIZON], |p| p.comfort_cost_weight = 0.0);
    let held = &flat[..B_HORIZON - 2];
    assert!(held[2..].iter().any(|s| s.deficit_kwh < 0.5));
    assert!(max_deficit(held) < B_DEFICIT_MAX - 1.0);
}

/// A one hour peak the tank can carry: without the holding cost the plan still borrows from the
/// house (the first kWh are almost free); with it, the tank does it all.
#[test]
fn test_the_house_is_a_buffer_not_storage_when_the_tank_can_cover_the_peak() {
    let mut one_hour_peak = [40.0; B_HORIZON];
    one_hour_peak[4] = 500.0;
    let (_, free) = plan(true, one_hour_peak, |p| p.deficit_holding_cost_weight = 0.0);
    let (_, held) = plan(true, one_hour_peak, |_| {});
    assert!(max_deficit(&free) > 0.3);
    assert!(max_deficit(&held) < 1e-6);
}
