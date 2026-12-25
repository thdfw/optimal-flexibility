from __future__ import annotations

from datetime import datetime, timedelta
from typing import Any
from zoneinfo import ZoneInfo

from bruce.graph_optimizer.graph import Edge, Graph, Node

# Forecast wall times and plot titles use Eastern Time (handles DST).
_AMERICA_NEW_YORK = ZoneInfo("America/New_York")

from .action import HeatPumpWaterTankAction
from .asset import HeatPumpWaterTankAsset
from .params import HeatPumpWaterTankParams
from .state import HeatPumpWaterTankState

HpGraph = Graph[HeatPumpWaterTankState, HeatPumpWaterTankAction, HeatPumpWaterTankParams]


def _graph_asset(graph: HpGraph) -> HeatPumpWaterTankAsset:
    asset = graph.asset
    if not isinstance(asset, HeatPumpWaterTankAsset):
        raise TypeError("plot_graph_results requires a HeatPumpWaterTankAsset")
    return asset


def _initial_node(graph: HpGraph) -> Node[HeatPumpWaterTankState]:
    return graph.find_initial_node()


def _path_nodes_and_edges(
    graph: HpGraph,
    initial_node: Node[HeatPumpWaterTankState],
) -> tuple[list[Node[HeatPumpWaterTankState]], list[Edge[HeatPumpWaterTankState, HeatPumpWaterTankAction]]]:
    """The planned nodes (initial through terminal) and the edge leaving each but the last."""
    if initial_node.best_edge is None:
        return [initial_node], []
    steps = graph.rollout(initial_node.best_edge)
    return [initial_node] + [head for _, head in steps], [edge for edge, _ in steps]


def _step_start_datetimes(params: HeatPumpWaterTankParams) -> list[datetime]:
    """Wall-clock start of each step in America/New_York; last is end of final step."""
    t0 = datetime.fromtimestamp(params.start_unix_s, tz=_AMERICA_NEW_YORK)
    out: list[datetime] = [t0]
    for dt_h in params.timestep_duration_hours:
        out.append(out[-1] + timedelta(hours=dt_h))
    return out


def _hp_heat_out_kwh(
    asset: HeatPumpWaterTankAsset,
    state: HeatPumpWaterTankState,
    action: HeatPumpWaterTankAction,
    time_step: int,
) -> float:
    return asset._hp_heat_out_kwh(state, action, time_step)


def _path_lwt_for_cop(
    path_nodes: list[Node[HeatPumpWaterTankState]],
    path_edges: list[Edge[HeatPumpWaterTankState, HeatPumpWaterTankAction]],
    asset: HeatPumpWaterTankAsset,
) -> list[float]:
    """Per-step LWT (°F) for COP on the planned path, matching ``elec_used_kwh``.

    Each step averages the bulk temperature at its start and the bulk temperature its stored
    heat reaches, then adds half the lift. Hours past the path reuse the last leaving-water
    temperature; an empty path uses max tank temperature.
    """
    params = asset.params
    if not path_nodes:
        return [params.max_tank_temp_f] * params.horizon
    out: list[float] = []
    for t in range(params.horizon):
        i = min(t, len(path_nodes) - 1)
        if i < len(path_edges):
            out.append(asset.expected_lwt_f(path_nodes[i].state, path_edges[i].action.heat_to_store_kwh))
        elif out:
            out.append(out[-1])
        else:
            out.append(asset.expected_lwt_f(path_nodes[i].state, 0.0))
    return out


def _thermal_and_normalized_prices(
    params: HeatPumpWaterTankParams,
    lwt_f: list[float] | None = None,
) -> tuple[list[float], list[float], list[float], list[float]]:
    """Per-step thermal price series and companion overlays for the power panel.

    Thermal price is (LMP + distribution) / step COP. Thermal LMP is LMP / step COP.
    Overlay: LMP/COP(t) + Dist/COP(t) − Dist/mean_COP ($/MWh_th), i.e. total thermal price
    with the distribution leg re-valued from step COP to horizon mean COP. Electricity
    price / mean COP is returned for the elec line.
    """
    if lwt_f is None:
        lwt_f = [params.max_tank_temp_f] * params.horizon
    if len(lwt_f) != params.horizon:
        raise ValueError(f"lwt_f length ({len(lwt_f)}) must equal horizon ({params.horizon})")
    cops = [params.COP(params.oat_f[t], lwt_f[t]) for t in range(params.horizon)]
    mean_cop = sum(cops) / len(cops)
    thermal = [float(p / cop) for p, cop in zip(params.elec_price_mwh, cops, strict=True)]
    thermal_lmp: list[float] = []
    thermal_overlay: list[float] = []
    if params.lmp_usd_mwh:
        dist_mwh = [
            float(e - l)
            for e, l in zip(params.elec_price_mwh, params.lmp_usd_mwh, strict=True)
        ]
        thermal_lmp = [
            float(l / cop) for l, cop in zip(params.lmp_usd_mwh, cops, strict=True)
        ]
        thermal_overlay = [
            float(l / cop + d / cop - d / mean_cop)
            for l, d, cop in zip(params.lmp_usd_mwh, dist_mwh, cops, strict=True)
        ]
    normalized = [float(p / mean_cop) for p in params.elec_price_mwh]
    return thermal, thermal_lmp, thermal_overlay, normalized


_ELEC_PRICE_HIGHLIGHT_USD_MWH = 400.0


def _highlight_high_elec_price(
    ax: Any,
    step_starts: list[datetime],
    elec_price_mwh: list[float],
) -> None:
    """Light yellow bands when forecast electricity price is above $/MWh threshold."""
    n_steps = min(len(elec_price_mwh), len(step_starts) - 1)
    for i in range(n_steps):
        if elec_price_mwh[i] > _ELEC_PRICE_HIGHLIGHT_USD_MWH:
            ax.axvspan(
                step_starts[i],
                step_starts[i + 1],
                facecolor="#ffe9a8",
                alpha=0.16,
                zorder=0,
            )


def _overlay_scaled_to_thermal_range(
    thermal: list[float], overlay: list[float]
) -> list[float]:
    """Affine map overlay onto the thermal price min–max so both share the plot band."""
    if not overlay or len(overlay) != len(thermal):
        return []
    t_min, t_max = min(thermal), max(thermal)
    o_min, o_max = min(overlay), max(overlay)
    if o_max <= o_min:
        mid = (t_min + t_max) / 2.0
        return [float(mid)] * len(overlay)
    span_t = t_max - t_min
    span_o = o_max - o_min
    return [
        float(t_min + (x - o_min) / span_o * span_t)
        for x in overlay
    ]


def graph_plot_data(graph: HpGraph) -> dict[str, Any]:
    """Series for the three-panel heat-pump plot. Times are America/New_York wall clocks."""
    import matplotlib
    from matplotlib.colors import Normalize, to_rgba

    asset = _graph_asset(graph)
    params = asset.params
    initial_node = _initial_node(graph)
    step_starts = _step_start_datetimes(params)
    sp_time: list[datetime] = step_starts

    sp_top_temp: list[float] = []
    sp_middle_temp: list[float] = []
    sp_bottom_temp: list[float] = []
    sp_thermocline1: list[int] = []
    sp_thermocline2: list[int] = []
    sp_hp_heat_out_kw: list[float] = []
    sp_stored_energy: list[float] = []
    sp_rswt_penalty: list[float] = []
    sp_unmet_load_penalty: list[float] = []
    sp_stability_penalty: list[float] = []
    sp_short_cycle_penalty: list[float] = []

    path_nodes, path_edges = _path_nodes_and_edges(graph, initial_node)

    for i, node in enumerate(path_nodes):
        if i == len(path_edges):
            if path_edges:
                last_edge = path_edges[-1]
                t = last_edge.tail.time_step
                dt = params.timestep_duration_hours[t]
                sp_hp_heat_out_kw.append(_hp_heat_out_kwh(asset, last_edge.tail.state, last_edge.action, t) / dt)
            sp_rswt_penalty.append(0.0)
            sp_unmet_load_penalty.append(0.0)
            sp_stability_penalty.append(0.0)
            sp_short_cycle_penalty.append(0.0)
        else:
            edge = path_edges[i]
            t = node.time_step
            dt = params.timestep_duration_hours[t]
            next_state = path_nodes[i + 1].state
            heat_out = _hp_heat_out_kwh(asset, node.state, edge.action, t)
            sp_hp_heat_out_kw.append(heat_out / dt)
            sp_rswt_penalty.append(asset.rswt_penalty(node.state, next_state, edge.action, t))
            sp_unmet_load_penalty.append(
                asset.unmet_load_penalty(node.state, next_state, edge.action, t)
            )
            hp_kwh_el = asset.elec_used_kwh(node.state, edge.action, t)
            sp_stability_penalty.append(asset.stability_penalty(t, hp_kwh_el))
            sp_short_cycle_penalty.append(
                asset.short_cycle_penalty(node.state, edge.action, t, node.mode, node.deficit)
            )

        st = node.state
        sp_top_temp.append(st.top_temp)
        sp_middle_temp.append(st.middle_temp)
        sp_bottom_temp.append(st.bottom_temp)
        sp_thermocline1.append(st.thermocline1)
        sp_thermocline2.append(st.thermocline2)
        sp_stored_energy.append(st.energy)

    sp_soc = [
        (e - asset.min_state_energy) / (asset.max_state_energy - asset.min_state_energy) * 100
        for e in sp_stored_energy
    ]
    terminal_node = path_nodes[-1]
    terminal_cost = asset.terminal_node_cost(terminal_node.state) + asset.terminal_deficit_cost(terminal_node.deficit)
    terminal_cost_full = asset.terminal_cost_full()
    terminal_cost_pct = (
        100.0 * terminal_cost / terminal_cost_full if terminal_cost_full > 0 else 0.0
    )

    load_kw = [float(v) for v in (
        params.load_kwh[t] / params.timestep_duration_hours[t] for t in range(params.horizon)
    )]
    prices = [float(v) for v in params.elec_price_mwh]
    thermal_prices, thermal_lmps, thermal_overlay, normalized_prices = _thermal_and_normalized_prices(
        params,
        _path_lwt_for_cop(path_nodes, path_edges, asset),
    )
    thermal_overlay_scaled = _overlay_scaled_to_thermal_range(thermal_prices, thermal_overlay)
    # Repeat the last step so a post-step line covers the final interval.
    if load_kw:
        load_kw.append(load_kw[-1])
    if prices:
        prices.append(prices[-1])
        thermal_prices.append(thermal_prices[-1])
        normalized_prices.append(normalized_prices[-1])
        if thermal_lmps:
            thermal_lmps.append(thermal_lmps[-1])
            thermal_overlay.append(thermal_overlay[-1])
            if thermal_overlay_scaled:
                thermal_overlay_scaled.append(thermal_overlay_scaled[-1])

    norm = Normalize(vmin=60, vmax=180)
    cmap = matplotlib.colormaps["Reds"]

    def temp_rgba(temp: float) -> str:
        r, g, b, _ = to_rgba(cmap(float(norm(temp))))
        return f"rgba({round(r * 255)},{round(g * 255)},{round(b * 255)},0.7)"

    def text_color(temp: float, i: int) -> str:
        rswt = params.rswt_f[i] if i < len(params.rswt_f) else None
        if rswt is not None and rswt <= temp:
            return "green"
        if temp < 100:
            return "gray"
        return "white"

    def layer(
        heights: list[float],
        bases: list[float],
        temps: list[float],
        show_text: list[bool],
    ) -> dict[str, Any]:
        return {
            "y": [float(h) for h in heights],
            "base": [float(b) for b in bases],
            "color": [temp_rgba(float(t)) for t in temps],
            "text": [str(int(t)) if show else "" for t, show in zip(temps, show_text, strict=True)],
            "textColor": [text_color(float(t), i) for i, t in enumerate(temps)],
            "temp": [float(t) for t in temps],
        }

    n = params.num_layers
    top_h = [float(x) for x in sp_thermocline1]
    mid_h = [float(b - a) for a, b in zip(sp_thermocline1, sp_thermocline2, strict=True)]
    bot_h = [float(n - x) for x in sp_thermocline2]
    top_base = [float(n - x) for x in sp_thermocline1]
    mid_base = [float(n - x) for x in sp_thermocline2]
    bot_base = [0.0] * len(sp_time)
    width_ms = [
        params.timestep_duration_hours[min(t, params.horizon - 1)] * 0.9 * 3_600_000
        for t in range(len(sp_time))
    ]

    rswt_vals = [float(v) for v in sp_rswt_penalty[:-1]]
    unmet_vals = [float(v) for v in sp_unmet_load_penalty[:-1]]
    stab_vals = [float(v) for v in sp_stability_penalty[:-1]]
    short_vals = [float(v) for v in sp_short_cycle_penalty[:-1]]
    sp_time_mid = [
        step_starts[t] + timedelta(hours=params.timestep_duration_hours[t] / 2.0)
        for t in range(params.horizon)
    ]
    terminal_vals = [0.0] * len(sp_time_mid)
    if terminal_vals and params.terminal_cost_enabled:
        terminal_vals[-1] = float(terminal_cost)

    penalty_series: list[dict[str, Any]] = []
    stack = [0.0] * len(sp_time_mid)

    def push_penalty(name: str, color: str, values: list[float]) -> None:
        nonlocal stack
        penalty_series.append({
            "name": name,
            "color": color,
            "y": values,
            "base": list(stack),
        })
        stack = [b + v for b, v in zip(stack, values, strict=True)]

    if params.rswt_penalty_enabled:
        push_penalty("RSWT penalty", "rgba(255,127,14,0.7)", rswt_vals)
    if params.unmet_load_penalty_enabled:
        push_penalty("Unmet load penalty", "rgba(214,39,40,0.7)", unmet_vals)
    if params.stability_penalty_enabled:
        push_penalty("Stability penalty", "rgba(148,103,189,0.7)", stab_vals)
    if params.short_cycle_penalty_enabled:
        push_penalty("Short-cycle penalty", "rgba(23,190,207,0.7)", short_vals)
    if params.terminal_cost_enabled:
        push_penalty(
            f"Terminal cost ({terminal_cost_pct:.0f}% of max)",
            "rgba(44,160,44,0.7)",
            terminal_vals,
        )

    per_series_max: list[float] = []
    if params.rswt_penalty_enabled:
        per_series_max.append(max(rswt_vals, default=0.0))
    if params.unmet_load_penalty_enabled:
        per_series_max.append(max(unmet_vals, default=0.0))
    if params.stability_penalty_enabled:
        per_series_max.append(max(stab_vals, default=0.0))
    if params.short_cycle_penalty_enabled:
        per_series_max.append(max(short_vals, default=0.0))
    if params.terminal_cost_enabled:
        per_series_max.append(float(terminal_cost))
    max_stack = 0.0
    for i in range(len(sp_time_mid)):
        total = 0.0
        if params.rswt_penalty_enabled:
            total += rswt_vals[i]
        if params.unmet_load_penalty_enabled:
            total += unmet_vals[i]
        if params.stability_penalty_enabled:
            total += stab_vals[i]
        if params.short_cycle_penalty_enabled:
            total += short_vals[i]
        if params.terminal_cost_enabled:
            total += terminal_vals[i]
        max_stack = max(max_stack, total)
    max_penalty = max(max(per_series_max, default=0.0), max_stack)
    hp_max = max(sp_hp_heat_out_kw, default=0.0)

    def iso(dt: datetime) -> str:
        return dt.strftime("%Y-%m-%dT%H:%M:%S")

    return {
        "siteId": params.site_id,
        "subtitle": f"{step_starts[0].strftime('%b %d, %Y %H:%M %Z')} — ${round(float(initial_node.pathcost), 2)}",
        "numLayers": n,
        "power": {
            "time": [iso(t) for t in sp_time],
            "hpKw": [float(v) for v in sp_hp_heat_out_kw],
            "loadKw": load_kw,
            "priceUsdMwh": prices,
            "priceNormalizedUsdMwh": normalized_prices,
            "thermalPriceUsdMwh": thermal_prices,
            "thermalLmpUsdMwh": thermal_lmps,
            "thermalOverlayUsdMwh": thermal_overlay,
            "thermalOverlayScaledUsdMwh": thermal_overlay_scaled,
            "yRange": [-0.5, 1.5 * hp_max] if hp_max > 0 else None,
        },
        "storage": {
            "time": [iso(t) for t in sp_time],
            "widthMs": width_ms,
            "layers": [
                layer(bot_h, bot_base, sp_bottom_temp, [x != n for x in sp_thermocline2]),
                layer(mid_h, mid_base, sp_middle_temp, [h > 1 for h in mid_h]),
                layer(top_h, top_base, sp_top_temp, [True] * len(sp_time)),
            ],
            "soc": [float(v) for v in sp_soc],
        },
        "penalty": {
            "time": [iso(t) for t in sp_time_mid],
            "widthMs": [h * 0.9 * 3_600_000 for h in params.timestep_duration_hours],
            "series": penalty_series,
            "yRange": [0, max_penalty * 1.3] if max_penalty > 0 else None,
        },
    }


def plot_graph_results(
    graph: HpGraph,
    *,
    show: bool = True,
    save_as: str | None = None,
) -> None:
    import matplotlib
    if not show:
        matplotlib.use("Agg", force=True)
    import matplotlib.pyplot as plt
    import matplotlib.dates as mdates
    from matplotlib.colors import Normalize

    asset = _graph_asset(graph)
    params = asset.params
    initial_node = _initial_node(graph)
    step_starts = _step_start_datetimes(params)
    # One timestamp per node on the path (initial through terminal) == horizon + 1.
    sp_time: list[datetime] = step_starts

    sp_top_temp: list[float] = []
    sp_middle_temp: list[float] = []
    sp_bottom_temp: list[float] = []
    sp_thermocline1: list[int] = []
    sp_thermocline2: list[int] = []
    sp_hp_heat_out_kw: list[float] = []
    sp_stored_energy: list[float] = []
    sp_rswt_penalty: list[float] = []
    sp_unmet_load_penalty: list[float] = []
    sp_stability_penalty: list[float] = []
    sp_short_cycle_penalty: list[float] = []
    sp_comfort_cost: list[float] = []
    sp_house_kw: list[float] = []
    deficit_on = params.deficit_enabled
    levels = asset.get_deficit_levels_kwh()
    # The deficit the plan leaves the house in, before splitting into the graph's levels.
    sp_deficit: list[float] = [params.initial_deficit_kwh]

    path_nodes, path_edges = _path_nodes_and_edges(graph, initial_node)

    for i, node in enumerate(path_nodes):
        if i == len(path_edges):
            if path_edges:
                last_edge = path_edges[-1]
                t = last_edge.tail.time_step
                dt = params.timestep_duration_hours[t]
                sp_hp_heat_out_kw.append(_hp_heat_out_kwh(asset, last_edge.tail.state, last_edge.action, t) / dt)
            sp_rswt_penalty.append(0.0)
            sp_unmet_load_penalty.append(0.0)
            sp_stability_penalty.append(0.0)
            sp_short_cycle_penalty.append(0.0)
            sp_comfort_cost.append(0.0)
        else:
            edge = path_edges[i]
            t = node.time_step
            dt = params.timestep_duration_hours[t]
            next_state = path_nodes[i + 1].state
            heat_out = _hp_heat_out_kwh(asset, node.state, edge.action, t)
            sp_hp_heat_out_kw.append(heat_out / dt)
            sp_rswt_penalty.append(asset.rswt_penalty(node.state, next_state, edge.action, t))
            sp_unmet_load_penalty.append(
                asset.unmet_load_penalty(node.state, next_state, edge.action, t)
            )
            hp_kwh_el = asset.elec_used_kwh(node.state, edge.action, t)
            sp_stability_penalty.append(asset.stability_penalty(t, hp_kwh_el))
            sp_short_cycle_penalty.append(
                asset.short_cycle_penalty(node.state, edge.action, t, node.mode, node.deficit)
            )
            if deficit_on:
                sp_unmet_load_penalty[-1] += asset.clipped_heat_cost(node.deficit, edge.action, t)
                sp_comfort_cost.append(asset.comfort_cost(node.deficit, edge.action, t))
                house = edge.action.house_heat_kwh
                house = params.load_kwh[t] if house is None else house
                sp_house_kw.append(house / dt)
                next_d = sp_deficit[-1] + params.load_kwh[t] - house
                sp_deficit.append(min(max(next_d, 0.0), levels[-1]))
            else:
                sp_comfort_cost.append(0.0)

        st = node.state
        sp_top_temp.append(st.top_temp)
        sp_middle_temp.append(st.middle_temp)
        sp_bottom_temp.append(st.bottom_temp)
        sp_thermocline1.append(st.thermocline1)
        sp_thermocline2.append(st.thermocline2)
        sp_stored_energy.append(st.energy)

    sp_soc = [
        (e - asset.min_state_energy) / (asset.max_state_energy - asset.min_state_energy) * 100
        for e in sp_stored_energy
    ]
    terminal_node = path_nodes[-1]
    terminal_cost = asset.terminal_node_cost(terminal_node.state) + asset.terminal_deficit_cost(terminal_node.deficit)
    terminal_cost_full = asset.terminal_cost_full()
    terminal_cost_pct = (
        100.0 * terminal_cost / terminal_cost_full if terminal_cost_full > 0 else 0.0
    )

    load_kw = [
        params.load_kwh[t] / params.timestep_duration_hours[t]
        for t in range(params.horizon)
    ]
    thermal_prices, thermal_lmps, thermal_overlay, normalized_prices = _thermal_and_normalized_prices(
        params,
        _path_lwt_for_cop(path_nodes, path_edges, asset),
    )
    thermal_overlay_scaled = _overlay_scaled_to_thermal_range(thermal_prices, thermal_overlay)

    start_dt = step_starts[0]
    title_start = start_dt.strftime("%b %d, %Y %H:%M %Z")
    total_cost_str = f"${round(initial_node.pathcost, 2)}"
    if deficit_on:
        fig, ax = plt.subplots(
            4, 1, sharex=True, figsize=(12, 10), gridspec_kw={"height_ratios": [3, 3, 2, 2]}
        )
    else:
        fig, ax = plt.subplots(3, 1, sharex=True, figsize=(12, 8), gridspec_kw={"height_ratios": [3, 3, 2]})

    _highlight_high_elec_price(ax[0], sp_time, list(params.elec_price_mwh))

    ax[0].step(sp_time, sp_hp_heat_out_kw, where="post", color="tab:blue", alpha=0.6, label="HP")
    ax[0].step(sp_time[:-1], load_kw, where="post", color="tab:red", alpha=0.6, label="Load")
    if deficit_on:
        ax[0].step(sp_time[:-1], sp_house_kw, where="post", color="tab:green", alpha=0.8, label="House")
    ax[0].legend(loc="upper left")
    ax[0].set_ylabel("Heating power [kW]")
    if max(sp_hp_heat_out_kw) > 0:
        ax[0].set_ylim([-0.5, 1.5 * max(sp_hp_heat_out_kw)])
    ax0_price = ax[0].twinx()
    if thermal_overlay_scaled:
        ax0_price.step(
            sp_time[:-1],
            thermal_overlay_scaled,
            where="post",
            color="dimgray",
            alpha=0.75,
            label="Thermal overlay (scaled)",
        )
    ax0_price.step(
        sp_time[:-1],
        thermal_prices,
        where="post",
        color="gray",
        alpha=0.6,
        linestyle="--",
        label="Thermal price",
    )
    ax0_price.step(
        sp_time[:-1],
        normalized_prices,
        where="post",
        color="gray",
        alpha=0.6,
        linestyle="--",
        label="Electricity price (normalized)",
    )
    ax0_price.legend(loc="upper right")
    ax0_price.set_ylabel("Thermal price [$/MWh_th]")

    norm = Normalize(vmin=60, vmax=180)
    cmap = matplotlib.colormaps["Reds"]
    tank_top_colors = [cmap(norm(x)) for x in sp_top_temp]
    tank_middle_colors = [cmap(norm(x)) for x in sp_middle_temp]
    tank_bottom_colors = [cmap(norm(x)) for x in sp_bottom_temp]

    th1_rev = [params.num_layers - x for x in sp_thermocline1]
    th2_rev = [params.num_layers - x for x in sp_thermocline2]

    bar_width_days = [
        timedelta(hours=params.timestep_duration_hours[min(t, params.horizon - 1)]) * 0.9
        for t in range(len(sp_time))
    ]

    bars_top = ax[1].bar(
        sp_time,
        sp_thermocline1,
        bottom=th1_rev,
        color=tank_top_colors,
        alpha=0.7,
        width=bar_width_days,
        align="edge",
    )
    bars_middle = ax[1].bar(
        sp_time,
        [y - x for x, y in zip(sp_thermocline1, sp_thermocline2)],
        bottom=th2_rev,
        color=tank_middle_colors,
        alpha=0.7,
        width=bar_width_days,
        align="edge",
    )
    bars_bottom = ax[1].bar(
        sp_time, th2_rev, bottom=0, color=tank_bottom_colors, alpha=0.7, width=bar_width_days, align="edge"
    )
    ax[1].set_ylabel("Storage state")
    ax[1].set_ylim([0, params.num_layers])
    ax[1].set_yticks([])

    for i, bar in enumerate(bars_top):
        height = bar.get_height()
        bar_color = "white"
        if i < len(params.rswt_f) and params.rswt_f[i] <= sp_top_temp[i]:
            bar_color = "green"
        elif sp_top_temp[i] < 100:
            bar_color = "gray"
        ax[1].text(
            bar.get_x() + bar.get_width() / 2,
            bar.get_y() + height / 2,
            f"{int(sp_top_temp[i])}",
            ha="center",
            va="center",
            color=bar_color,
            fontsize=6,
        )
    for i, bar in enumerate(bars_middle):
        height = bar.get_height()
        bar_color = "white"
        if i < len(params.rswt_f) and params.rswt_f[i] <= sp_middle_temp[i]:
            bar_color = "green"
        elif sp_middle_temp[i] < 100:
            bar_color = "gray"
        if height > 1:
            ax[1].text(
                bar.get_x() + bar.get_width() / 2,
                bar.get_y() + height / 2,
                f"{int(sp_middle_temp[i])}",
                ha="center",
                va="center",
                color=bar_color,
                fontsize=6,
            )
    for i, bar in enumerate(bars_bottom):
        height = bar.get_height()
        bar_color = "white"
        if i < len(params.rswt_f) and params.rswt_f[i] <= sp_bottom_temp[i]:
            bar_color = "green"
        elif sp_bottom_temp[i] < 100:
            bar_color = "gray"
        if sp_thermocline2[i] == params.num_layers:
            continue
        ax[1].text(
            bar.get_x() + bar.get_width() / 2,
            bar.get_y() + height / 2,
            f"{int(sp_bottom_temp[i])}",
            ha="center",
            va="center",
            color=bar_color,
            fontsize=6,
        )

    ax1_soc = ax[1].twinx()
    soc_time = step_starts[: len(sp_soc)]
    ax1_soc.plot(soc_time, sp_soc, color="black", alpha=0.4, label="SoC")
    ax1_soc.set_ylabel("State of charge [%]")
    ax1_soc.set_ylim([-1, 101])

    sp_time_mid = [
        step_starts[t]
        + timedelta(hours=params.timestep_duration_hours[t] / 2.0)
        for t in range(params.horizon)
    ]
    bar_width_penalty_days = [timedelta(hours=params.timestep_duration_hours[t]) * 0.9 for t in range(params.horizon)]
    rswt_vals = sp_rswt_penalty[:-1]
    unmet_vals = sp_unmet_load_penalty[:-1]
    stab_vals = sp_stability_penalty[:-1]
    short_vals = sp_short_cycle_penalty[:-1]
    comfort_vals = sp_comfort_cost[:-1]
    terminal_vals = [0.0] * len(sp_time_mid)
    if terminal_vals and params.terminal_cost_enabled:
        terminal_vals[-1] = terminal_cost

    stack_bottom = [0.0] * len(sp_time_mid)
    if params.rswt_penalty_enabled:
        ax[2].bar(
            sp_time_mid,
            rswt_vals,
            bottom=stack_bottom,
            width=bar_width_penalty_days,
            color="tab:orange",
            alpha=0.7,
            label="RSWT penalty",
        )
        stack_bottom = [b + v for b, v in zip(stack_bottom, rswt_vals)]
    if params.unmet_load_penalty_enabled:
        ax[2].bar(
            sp_time_mid,
            unmet_vals,
            bottom=stack_bottom,
            width=bar_width_penalty_days,
            color="tab:red",
            alpha=0.7,
            label="Unmet load penalty",
        )
        stack_bottom = [b + v for b, v in zip(stack_bottom, unmet_vals)]
    if params.stability_penalty_enabled:
        ax[2].bar(
            sp_time_mid,
            stab_vals,
            bottom=stack_bottom,
            width=bar_width_penalty_days,
            color="tab:purple",
            alpha=0.7,
            label="Stability penalty",
        )
        stack_bottom = [b + v for b, v in zip(stack_bottom, stab_vals)]
    if params.short_cycle_penalty_enabled:
        ax[2].bar(
            sp_time_mid,
            short_vals,
            bottom=stack_bottom,
            width=bar_width_penalty_days,
            color="tab:cyan",
            alpha=0.7,
            label="Short-cycle penalty",
        )
        stack_bottom = [b + v for b, v in zip(stack_bottom, short_vals)]
    if deficit_on:
        ax[2].bar(
            sp_time_mid,
            comfort_vals,
            bottom=stack_bottom,
            width=bar_width_penalty_days,
            color="tab:olive",
            alpha=0.7,
            label="Comfort cost",
        )
        stack_bottom = [b + v for b, v in zip(stack_bottom, comfort_vals)]
    if params.terminal_cost_enabled:
        ax[2].bar(
            sp_time_mid,
            terminal_vals,
            bottom=stack_bottom,
            width=bar_width_penalty_days,
            color="tab:green",
            alpha=0.7,
            label=f"Terminal cost ({terminal_cost_pct:.0f}% of max)",
        )

    if deficit_on:
        ax[3].plot(sp_time[: len(sp_deficit)], sp_deficit, color="tab:green", marker="o", markersize=3, label="Deficit")
        node_levels = [levels[n.deficit] for n in path_nodes]
        ax[3].plot(
            sp_time[: len(node_levels)], node_levels, color="gray", linestyle="none", marker="_", label="Graph level"
        )
        ax[3].axhline(levels[-1], color="tab:red", linestyle="--", alpha=0.6, label="D max")
        ax[3].set_ylabel("House deficit [kWh]")
        ax[3].set_ylim([-0.2, levels[-1] * 1.15 + 0.1])
        ax[3].legend(loc="upper right", fontsize=8)
    ax[-1].set_xlabel("Time (America/New_York)")
    ax[2].set_ylabel("Penalty [$]")
    ax[2].legend(loc="upper right", fontsize=8)

    per_series_max: list[float] = []
    if params.rswt_penalty_enabled:
        per_series_max.append(max(rswt_vals, default=0.0))
    if params.unmet_load_penalty_enabled:
        per_series_max.append(max(unmet_vals, default=0.0))
    if params.stability_penalty_enabled:
        per_series_max.append(max(stab_vals, default=0.0))
    if params.short_cycle_penalty_enabled:
        per_series_max.append(max(short_vals, default=0.0))
    if deficit_on:
        per_series_max.append(max(comfort_vals, default=0.0))
    if params.terminal_cost_enabled:
        per_series_max.append(terminal_cost)

    max_stack = 0.0
    for i in range(len(sp_time_mid)):
        total = 0.0
        if params.rswt_penalty_enabled:
            total += rswt_vals[i]
        if params.unmet_load_penalty_enabled:
            total += unmet_vals[i]
        if params.stability_penalty_enabled:
            total += stab_vals[i]
        if params.short_cycle_penalty_enabled:
            total += short_vals[i]
        if deficit_on:
            total += comfort_vals[i]
        if params.terminal_cost_enabled:
            total += terminal_vals[i]
        max_stack = max(max_stack, total)

    max_penalty = max(max(per_series_max, default=0.0), max_stack)
    if max_penalty > 0:
        ax[2].set_ylim([0, max_penalty * 1.3])

    for a in ax:
        a.xaxis.set_major_formatter(mdates.DateFormatter("%H:%M", tz=_AMERICA_NEW_YORK))
        a.xaxis.set_major_locator(mdates.AutoDateLocator())
    plt.tight_layout(rect=(0.0, 0.0, 1.0, 0.92))
    fig.text(
        0.5,
        0.98,
        params.site_id,
        ha="center",
        va="top",
        fontsize=11,
        fontweight="bold",
        transform=fig.transFigure,
    )
    fig.text(
        0.5,
        0.945,
        f"{title_start} — {total_cost_str}",
        ha="center",
        va="top",
        fontsize=10,
        transform=fig.transFigure,
    )
    if save_as is not None:
        plt.savefig(save_as, dpi=130)
    if show:
        plt.show()
    else:
        plt.close()
