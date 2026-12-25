"""House deficit: a node dimension like modes, kept out of the state and the transition matrix.

See docs/house_thermal_mass.md. Needs the cached transition matrix for the default geometry.
"""

import functools
from typing import NamedTuple

import pytest

from bruce.graph_optimizer import Graph
from bruce.graph_optimizer.assets.heat_pump_water_tank import (
    HeatPumpWaterTankAsset,
    HeatPumpWaterTankParams,
)

HORIZON = 4
DEFICIT_ON: dict[str, object] = {
    "deficit_enabled": True,
    "chc_delta_t_intercept_f": -24.556,
    "chc_delta_t_swt_coeff": 0.305,
    "chc_mass_flow_kg_h": 1000.0,
    "deficit_max_kwh": 2.5,
}


def _params(**overrides: object) -> HeatPumpWaterTankParams:
    values: dict[str, object] = {
        "horizon": HORIZON,
        "start_unix_s": 1762009200,
        "site_id": "test",
        "elec_price_mwh": [80.0, 300.0, 300.0, 60.0],
        "rswt_f": [120.0] * HORIZON,
        "load_kwh": [6.0] * HORIZON,
        "oat_f": [20.0] * HORIZON,
        "initial_top_temp": 130,
        "initial_middle_temp": 120,
        "initial_bottom_temp": 110,
        "initial_thermocline1": 3,
        "initial_thermocline2": 6,
    }
    values.update(overrides)
    return HeatPumpWaterTankParams(**values)  # type: ignore[arg-type]


def test_deficit_off_is_one_level() -> None:
    asset = HeatPumpWaterTankAsset(_params())
    assert asset.get_deficit_levels_kwh() == [0.0]
    assert asset.initial_deficit_index() == 0


def test_levels_end_at_deficit_max_and_initial_deficit_snaps_to_nearest() -> None:
    asset = HeatPumpWaterTankAsset(_params(**DEFICIT_ON, initial_deficit_kwh=1.4))
    assert asset.get_deficit_levels_kwh() == [0.0, 1.0, 2.0, 2.5]
    assert asset.initial_deficit_index() == 1


def test_deficit_enabled_requires_chc_params() -> None:
    with pytest.raises(ValueError, match="deficit_enabled requires"):
        _params(deficit_enabled=True)


def test_chc_heat_kwh() -> None:
    params = _params(**DEFICIT_ON)
    # 1000 kg/h over 1 h, delta T = -24.556 + 0.305 * 120 = 12.044 °F
    assert params.chc_heat_kwh(120.0, 1.0) == pytest.approx(1000 * 4.184 / 3600 * 12.044 * 5 / 9)
    assert params.chc_heat_kwh(50.0, 1.0) == 0.0


def test_deficit_levels_multiply_nodes() -> None:
    off = Graph(HeatPumpWaterTankAsset(_params()))
    on = Graph(HeatPumpWaterTankAsset(_params(**DEFICIT_ON, initial_deficit_kwh=2.0)))
    assert len(on.nodes[0]) == 4 * len(off.nodes[0])
    assert on.find_initial_node().deficit == 2


def _uniform_state(asset: HeatPumpWaterTankAsset, temp: float):
    n = asset.params.num_layers
    return next(
        s for s in asset.state_space if s.top_temp == temp and s.thermocline1 == n and s.thermocline2 == n
    )


def _off_action(asset: HeatPumpWaterTankAsset, state, deficit: int = 0):
    return min(
        (action for action, _ in asset.get_available_actions(state, 0, 0, deficit)),
        key=lambda a: a.heat_to_store_kwh,
    )


def test_deficit_off_keeps_the_cached_actions() -> None:
    asset = HeatPumpWaterTankAsset(_params())
    state = _uniform_state(asset, 100)
    actions = asset.get_available_actions(state, 0, 0)
    assert actions == list(asset._available_actions_cache[0][(state.index, 0)])
    assert all(action.house_heat_kwh is None for action, _ in actions)


def test_cold_tank_discharge_gives_the_house_its_chc_heat() -> None:
    """Tank at 100 °F, heat pump off: the house takes Q_chc(100 °F) < load, and the heat pump
    still makes (about) nothing."""
    asset = HeatPumpWaterTankAsset(_params(**DEFICIT_ON))
    state = _uniform_state(asset, 100)
    off = _off_action(asset, state)
    assert asset.edge_swt_f(state, off, 0) == pytest.approx(100.0)
    assert off.house_heat_kwh == pytest.approx(asset.params.chc_heat_kwh(100.0, 1.0))
    assert off.house_heat_kwh < asset.params.load_kwh[0]
    assert 0 <= asset._hp_heat_out_kwh(state, off, 0) < 0.1 + 1e-9


def test_hot_tank_repays_at_most_the_deficit() -> None:
    """Tank at 160 °F: the house takes the load plus the deficit it is owed."""
    asset = HeatPumpWaterTankAsset(_params(**DEFICIT_ON))
    state = _uniform_state(asset, 160)
    load = asset.params.load_kwh[0]
    assert _off_action(asset, state, 0).house_heat_kwh == pytest.approx(load)
    assert _off_action(asset, state, 2).house_heat_kwh == pytest.approx(load + 2.0)


def test_no_action_needs_more_than_the_heat_pumps_maximum() -> None:
    """A fill-to-full that fits when the house takes the load may not when it also takes the
    deficit it is owed: the node then offers the full-power action instead."""
    asset = HeatPumpWaterTankAsset(_params(**DEFICIT_ON, deficit_step_kwh=2.5))
    replaced = 0
    for mode in asset.get_modes():
        # Within 2%: actions are rounded to 0.1 kWh, and the max is worked out at the load's COP.
        max_elec_kwh = 1.02 * asset._max_hp_elec_in_kwh(0, asset._turn_on_minutes(0, mode))
        for state in asset.state_space[::5]:
            cached = asset._available_actions_cache[0][(state.index, mode)]
            for deficit in range(len(asset.get_deficit_levels_kwh())):
                available = asset.get_available_actions(state, 0, mode, deficit)
                for action, _ in available:
                    assert asset.elec_used_kwh(state, action, 0) <= max_elec_kwh
                if not any(next_mode for _, next_mode in cached) and any(next_mode for _, next_mode in available):
                    replaced += 1
    assert replaced > 0


def _expected_level(asset: HeatPumpWaterTankAsset, successors: list[tuple[int, float]]) -> float:
    levels = asset.get_deficit_levels_kwh()
    return sum(weight * levels[i] for i, weight in successors)


def test_deficit_splits_between_two_levels_like_the_tank_states() -> None:
    """Cold tank, D = 0: D' = load - Q_chc(100 °F) ≈ 2.16 kWh lies between levels 2 and 2.5."""
    asset = HeatPumpWaterTankAsset(_params(**DEFICIT_ON))
    state = _uniform_state(asset, 100)
    off = _off_action(asset, state)
    d_next = asset.next_deficit_kwh(0.0, off, 0)
    successors = asset.deficit_successors(state, 0, off, 0)
    assert [i for i, _ in successors] == [2, 3]
    assert sum(w for _, w in successors) == pytest.approx(1.0)
    assert _expected_level(asset, successors) == pytest.approx(d_next)


def test_deficit_is_clipped_to_its_range() -> None:
    asset = HeatPumpWaterTankAsset(_params(**DEFICIT_ON))
    cold = _uniform_state(asset, 100)
    assert asset.deficit_successors(cold, 3, _off_action(asset, cold, 3), 0) == [(3, 1.0)]
    # Hot tank with D = 1 kWh: the house takes load + D, so D' = 0.
    hot = _uniform_state(asset, 160)
    assert asset.deficit_successors(hot, 1, _off_action(asset, hot, 1), 0) == [(0, 1.0)]


def test_the_deficit_grows_by_the_load_the_house_misses() -> None:
    asset = HeatPumpWaterTankAsset(_params(**DEFICIT_ON))
    state = _uniform_state(asset, 100)
    off = _off_action(asset, state)
    load = asset.params.load_kwh[0]
    assert asset.next_deficit_kwh(1.0, off, 0) == pytest.approx(1.0 + load - asset.params.chc_heat_kwh(100.0, 1.0))


def test_graph_edges_combine_tank_and_deficit_weights() -> None:
    g = Graph(HeatPumpWaterTankAsset(_params(**DEFICIT_ON)))
    edges = [edge for edge_list in g.edges.values() for edge in edge_list]
    assert any(len({head.deficit for head in edge.heads}) > 1 for edge in edges)
    for edge in edges:
        assert sum(edge.weights) == pytest.approx(1.0)
    g.find_shortest_path()
    start = g.find_initial_node()
    assert start.best_edge is not None
    assert len(g.rollout(start.best_edge)) == HORIZON


def test_deficit_turns_the_rswt_penalty_off() -> None:
    off_asset = HeatPumpWaterTankAsset(_params())
    on_asset = HeatPumpWaterTankAsset(_params(**DEFICIT_ON))
    for asset, penalized in ((off_asset, True), (on_asset, False)):
        state = _uniform_state(asset, 100)
        action = _off_action(asset, state)
        next_state = asset.successors(state, action)[0][0]
        assert (asset.rswt_penalty(state, next_state, action, 0) > 0) == penalized


def test_a_full_power_start_is_no_short_cycle_at_any_deficit() -> None:
    """The house heat of an edge depends on the node's deficit, so the penalty must look the
    action up among that node's own."""
    asset = HeatPumpWaterTankAsset(_params(**DEFICIT_ON, short_cycle_penalty_enabled=True))
    penalized_fills = 0
    for deficit in range(len(asset.get_deficit_levels_kwh())):
        full_power_starts = 0
        for state in asset.state_space[::20]:
            for action, next_mode in asset.get_available_actions(state, 0, 0, deficit):
                penalty = asset.short_cycle_penalty(state, action, 0, 0, deficit)
                assert asset.edge_terms(state, action, 0, 0, deficit).short_cycle_penalty == penalty
                if next_mode == 1:
                    full_power_starts += 1
                    assert penalty == 0.0
                elif penalty > 0:
                    penalized_fills += 1
        assert full_power_starts > 0
    # A start that only tops the tank up is still charged.
    assert penalized_fills > 0


def test_heat_clipped_at_deficit_max_is_charged_as_unmet_load() -> None:
    asset = HeatPumpWaterTankAsset(_params(**DEFICIT_ON))
    state = _uniform_state(asset, 100)
    assert asset.clipped_heat_cost(0, _off_action(asset, state, 0), 0) == 0.0
    at_max = _off_action(asset, state, 3)
    clipped = asset.next_deficit_kwh(2.5, at_max, 0) - 2.5
    assert clipped > 0
    expected = asset.params.unmet_load_penalty_weight * asset._max_heat_price_kwh * clipped
    assert asset.clipped_heat_cost(3, at_max, 0) == pytest.approx(expected)
    assert asset.deficit_cost(state, 3, at_max, 0) == pytest.approx(expected + asset.comfort_cost(3, at_max, 0))


def test_comfort_cost_is_quadratic_in_the_deficit_reached() -> None:
    asset = HeatPumpWaterTankAsset(_params(**DEFICIT_ON, comfort_cost_weight=0.2, deficit_holding_cost_weight=0.0))
    state = _uniform_state(asset, 100)
    action = _off_action(asset, state, 0)
    d = asset.next_deficit_kwh(0.0, action, 0)
    assert 0 < d < 2.5
    expected = 0.2 * asset._max_heat_price_kwh * d * d / 2.5
    assert asset.comfort_cost(0, action, 0) == pytest.approx(expected)
    # Past D_max the comfort cost stops at its value at D_max; the clipped heat takes over.
    at_max = _off_action(asset, state, 3)
    assert asset.comfort_cost(3, at_max, 0) == pytest.approx(0.2 * asset._max_heat_price_kwh * 2.5)
    off = HeatPumpWaterTankAsset(_params(**DEFICIT_ON, comfort_cost_weight=0.0, deficit_holding_cost_weight=0.0))
    state = _uniform_state(off, 100)
    assert off.comfort_cost(0, _off_action(off, state, 0), 0) == 0.0
    assert HeatPumpWaterTankAsset(_params()).params.comfort_cost_weight > 0


def test_the_holding_cost_is_linear_in_the_deficit_reached() -> None:
    """Even the first kWh borrowed from the house costs something: v * p_max per kWh and hour."""
    asset = HeatPumpWaterTankAsset(_params(**DEFICIT_ON, comfort_cost_weight=0.0, deficit_holding_cost_weight=0.3))
    state = _uniform_state(asset, 100)
    action = _off_action(asset, state, 0)
    d = asset.next_deficit_kwh(0.0, action, 0)
    assert 0 < d < 2.5
    assert asset.comfort_cost(0, action, 0) == pytest.approx(0.3 * asset._max_heat_price_kwh * d)
    both = HeatPumpWaterTankAsset(_params(**DEFICIT_ON, comfort_cost_weight=0.2, deficit_holding_cost_weight=0.3))
    p_max = both._max_heat_price_kwh
    assert both.comfort_cost(0, action, 0) == pytest.approx(p_max * (0.3 * d + 0.2 * d * d / 2.5))
    assert HeatPumpWaterTankAsset(_params()).params.deficit_holding_cost_weight > 0


def test_deficit_left_at_the_end_is_charged() -> None:
    asset = HeatPumpWaterTankAsset(_params(**DEFICIT_ON))
    p_ref, cop_bar = asset._terminal_end_window_stats()
    assert asset.terminal_deficit_cost(0) == 0.0
    assert asset.terminal_deficit_cost(3) == pytest.approx(p_ref / cop_bar * 2.5)
    assert HeatPumpWaterTankAsset(_params(**DEFICIT_ON, terminal_cost_enabled=False)).terminal_deficit_cost(3) == 0.0


def test_terminal_nodes_carry_the_deficit_cost() -> None:
    g = Graph(HeatPumpWaterTankAsset(_params(**DEFICIT_ON)))
    state_index = g.nodes[HORIZON][0].state.index
    no_debt = g.nodes_by[HORIZON][(state_index, 0, 0)]
    debt = g.nodes_by[HORIZON][(state_index, 0, 3)]
    assert debt.pathcost - no_debt.pathcost == pytest.approx(g.asset.terminal_deficit_cost(3))
    assert debt.pathcost > no_debt.pathcost


# Behaviour: a small tank (120 gallons, 9 layers) and a 6 kWh load, so that the tank alone cannot
# carry the house through a 4 hour peak. The chc mass flow makes the chc heat at RSWT the load.
PEAK = [40.0] * 4 + [500.0] * 4 + [40.0] * 4
PEAK_HOURS = range(4, 8)
B_HORIZON = 12
B_LOAD = 6.0
B_DEFICIT_MAX = 6.0
# The house can carry this peak only if the heat pump can fill the tank and repay the house around
# it; the default 9.66 kW cannot, and runs during the peak.
PEAK_HP_MAX_KW = 12.0
B_MASS_FLOW = B_LOAD * 3600 / (4.184 * (-24.556 + 0.305 * 120) * 5 / 9)


class _Step(NamedTuple):
    elec_kwh: float
    house_kwh: float
    deficit_kwh: float  # at the end of the step, as the plan's house heat leaves it


@functools.cache
def _plan(deficit: bool, prices: tuple[float, ...] = tuple(PEAK), **overrides: object) -> tuple[float, list[_Step]]:
    values: dict[str, object] = {
        "horizon": B_HORIZON,
        "start_unix_s": 1762009200,
        "site_id": "test",
        "num_layers": 9,
        "storage_volume_gallons": 120,
        "elec_price_mwh": list(prices),
        "rswt_f": [120.0] * B_HORIZON,
        "load_kwh": [B_LOAD] * B_HORIZON,
        "oat_f": [20.0] * B_HORIZON,
        "initial_top_temp": 130,
        "initial_middle_temp": 120,
        "initial_bottom_temp": 110,
        "initial_thermocline1": 3,
        "initial_thermocline2": 6,
        "stability_penalty_enabled": False,
    }
    if deficit:
        values.update(
            deficit_enabled=True,
            chc_delta_t_intercept_f=-24.556,
            chc_delta_t_swt_coeff=0.305,
            chc_mass_flow_kg_h=B_MASS_FLOW,
            deficit_max_kwh=B_DEFICIT_MAX,
            deficit_step_kwh=2.0,
        )
    values.update(overrides)
    graph = Graph(HeatPumpWaterTankAsset(HeatPumpWaterTankParams(**values)))  # type: ignore[arg-type]
    graph.find_shortest_path()
    initial = graph.find_initial_node()
    assert initial.best_edge is not None
    steps: list[_Step] = []
    d = graph.asset.params.initial_deficit_kwh
    for edge, _ in graph.rollout(initial.best_edge):
        house = edge.action.house_heat_kwh
        house = B_LOAD if house is None else house
        d = min(max(d + (B_LOAD - house), 0.0), B_DEFICIT_MAX)
        steps.append(_Step(edge.elec_used_kwh, house, d))
    assert len(steps) == B_HORIZON
    return initial.pathcost, steps


def test_the_house_carries_the_peak_the_tank_cannot() -> None:
    cost_off, off = _plan(False, hp_max_kw_elec=PEAK_HP_MAX_KW)
    cost_on, on = _plan(True, hp_max_kw_elec=PEAK_HP_MAX_KW)
    # Without the house, the tank runs out and the heat pump runs during the peak.
    assert sum(off[t].elec_kwh for t in PEAK_HOURS) > 1
    # With it, the house gives up heat during the peak instead, and the plan is cheaper.
    assert sum(on[t].elec_kwh for t in PEAK_HOURS) < 0.1
    assert max(on[t].deficit_kwh for t in PEAK_HOURS) > 2
    assert cost_on < cost_off


def test_the_deficit_is_repaid_after_the_peak() -> None:
    _, on = _plan(True, hp_max_kw_elec=PEAK_HP_MAX_KW)
    after = on[PEAK_HOURS[-1] + 1 :]
    assert any(s.house_kwh > B_LOAD + 0.5 for s in after)
    assert after[-1].deficit_kwh < max(s.deficit_kwh for s in after) - 1


def test_a_heavier_comfort_cost_keeps_the_house_further_from_its_max() -> None:
    _, light = _plan(True, hp_max_kw_elec=PEAK_HP_MAX_KW, comfort_cost_weight=0.1)
    _, heavy = _plan(True, hp_max_kw_elec=PEAK_HP_MAX_KW, comfort_cost_weight=1.0)
    assert max(s.deficit_kwh for s in heavy) < max(s.deficit_kwh for s in light) - 1
    assert sum(s.deficit_kwh for s in heavy) < sum(s.deficit_kwh for s in light)


def test_flat_prices_do_not_leave_the_house_underheated() -> None:
    # Even without a comfort cost, the deficit is a debt: with nothing to gain from holding it,
    # the plan repays it, and never sits at its max. (Its last hours are left out: the deficit
    # left at the end of the horizon is priced by the terminal cost.)
    _, flat = _plan(True, tuple([60.0] * B_HORIZON), comfort_cost_weight=0.0)
    held = [s.deficit_kwh for s in flat[:-2]]
    assert min(held[2:]) < 0.5
    assert max(held) < B_DEFICIT_MAX - 1


def test_the_house_is_a_buffer_not_storage_when_the_tank_can_cover_the_peak() -> None:
    # A one hour peak the tank can carry: without the holding cost the plan still borrows from
    # the house (the first kWh are almost free); with it, the tank does it all.
    one_hour_peak = tuple([40.0] * 4 + [500.0] + [40.0] * 7)
    _, free = _plan(True, one_hour_peak, deficit_holding_cost_weight=0.0)
    _, held = _plan(True, one_hour_peak)
    assert max(s.deficit_kwh for s in free) > 0.3
    assert max(s.deficit_kwh for s in held) < 1e-6
