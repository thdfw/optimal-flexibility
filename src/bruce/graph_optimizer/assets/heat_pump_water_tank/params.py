from typing import Self

from pydantic import Field, model_validator

from ..base import Params

NET_HEAT_TO_STORE_MIN_DISCHARGE_KWH = 0.25


class HeatPumpWaterTankParams(Params):
    horizon: int = 48
    
    # Storage
    num_layers: int = 27
    storage_volume_gallons: float = 360
    storage_losses_percent: float = 0.5
    max_tank_temp_f: float = 160

    # Heat pump
    hp_min_kw_elec: float = 0
    hp_max_kw_elec: float = 9.66
    hp_turn_on_minutes: int = 12
    hp_constant_lift_f: float = 20
    cop_intercept: float = 2.731
    cop_lwt_minus_oat_coeff: float = -0.007403

    # Distribution system: RWT vs SWT per load bucket ([0, u0), [u0, u1), …, [last, inf) kWh)
    load_bucket_upper_kwh: list[float] = []
    rwt_intercept_by_bucket: list[float] = [49.463]
    rwt_slope_by_bucket: list[float] = [0.427]
    rwt_min: float = 50

    # Action range (storage change)
    hp_max_kw_th: float = 25
    max_load_kw_th: float = 20
    heat_pump_mode_tracking_enabled: bool = True

    # RSWT penalty
    rswt_penalty_enabled: bool = True
    rswt_penalty_weight: float = 0.075
    rswt_penalty_decay: float = 0.9
    rswt_penalty_exponent_rate: float = 0.05
    rswt_penalty_decay_max_hour: int = 12

    # House thermal mass (see docs/house_thermal_mass.md). Everything here is in heat pump
    # thermal kWh, like load_kwh: the caller converts from distribution kWh (times rho).
    # Constant heat call (chc) regression: SWT - RWT = chc_delta_t_intercept_f
    # + chc_delta_t_swt_coeff * SWT, at chc_mass_flow_kg_h. That mass flow is the distribution's
    # times rho, so that the chc heat is in heat pump thermal kWh.
    deficit_enabled: bool = False
    chc_delta_t_intercept_f: float | None = None
    chc_delta_t_swt_coeff: float | None = None
    chc_mass_flow_kg_h: float | None = None
    deficit_max_kwh: float | None = None
    deficit_step_kwh: float = 1.0
    # Comfort cost per hour: max heat price * (deficit_holding_cost_weight * D
    # + comfort_cost_weight * D^2 / deficit_max_kwh). The linear term keeps the house a buffer
    # rather than storage the FLO plans on: borrowing a kWh for h hours costs
    # h * deficit_holding_cost_weight times the max heat price. The quadratic term keeps a
    # margin below deficit_max_kwh: holding one more kWh at the max for an hour costs
    # 2 * comfort_cost_weight more.
    deficit_holding_cost_weight: float = 0.1
    comfort_cost_weight: float = 0.1

    # Unmet load penalty
    unmet_load_penalty_enabled: bool = True
    unmet_load_penalty_weight: float = 10.0

    # Short-cycle penalty (from-off fill-to-full below this step's max power)
    short_cycle_penalty_enabled: bool = False
    short_cycle_penalty_weight: float = 6.0

    # Plan stability penalty
    stability_penalty_enabled: bool = True
    stability_penalty_weight: float = 0.5
    stability_penalty_decay: float = 0.75
    stability_penalty_threshold_kwh: float = 10.0
    stability_penalty_threshold_price_mwh: float = 15.0
    stability_penalty_horizon_hours: int = 20
    previous_plan_hp_kwh_el_list: list[float] | None = None
    previous_estimate_storage_kwh_now: float | None = None
    previous_estimate_elec_price_mwh_now: float | None = None

    # Terminal cost
    terminal_cost_enabled: bool = True
    terminal_cost_end_window_hours: int = 24

    # Initial state
    hp_currently_on: bool = True
    initial_top_temp: float = 160
    initial_middle_temp: float = 160
    initial_bottom_temp: float = 100
    initial_thermocline1: int = 9
    initial_thermocline2: int = 9
    initial_deficit_kwh: float = 0

    # Forecasts
    rswt_f: list[float]
    load_kwh: list[float]
    oat_f: list[float]
    # Locational marginal price only. Empty when the caller has only the total price.
    lmp_usd_mwh: list[float] = Field(default_factory=list)

    # 0-based time steps where the heat pump must run (on) or stay off (off).
    hp_forced_on_steps: list[int] = Field(default_factory=list)
    hp_forced_off_steps: list[int] = Field(default_factory=list)

    @model_validator(mode="after")
    def _validate_load_rwt_buckets(self) -> Self:
        n = len(self.load_bucket_upper_kwh) + 1
        if len(self.rwt_intercept_by_bucket) != n or len(self.rwt_slope_by_bucket) != n:
            raise ValueError(
                "rwt_intercept_by_bucket and rwt_slope_by_bucket length must be "
                f"len(load_bucket_upper_kwh) + 1 ({n})"
            )
        if any(
            self.load_bucket_upper_kwh[i] <= self.load_bucket_upper_kwh[i - 1]
            for i in range(1, len(self.load_bucket_upper_kwh))
        ):
            raise ValueError("load_bucket_upper_kwh must be strictly increasing")
        if any(u <= 0 for u in self.load_bucket_upper_kwh):
            raise ValueError("load_bucket_upper_kwh entries must be positive")
        return self

    @model_validator(mode="after")
    def _validate_lmp_usd_mwh(self) -> Self:
        if self.lmp_usd_mwh and len(self.lmp_usd_mwh) != self.horizon:
            raise ValueError(
                f"lmp_usd_mwh length ({len(self.lmp_usd_mwh)}) must equal horizon ({self.horizon})"
            )
        return self

    @model_validator(mode="after")
    def _validate_hp_forced_steps(self) -> Self:
        for name in ("hp_forced_on_steps", "hp_forced_off_steps"):
            out_of_range = [s for s in getattr(self, name) if not 0 <= s < self.horizon]
            if out_of_range:
                raise ValueError(f"{name} must be in [0, horizon) ([0, {self.horizon})), got {out_of_range}")
        both = sorted(set(self.hp_forced_on_steps) & set(self.hp_forced_off_steps))
        if both:
            raise ValueError(f"Time steps cannot be forced both on and off: {both}")
        return self

    @model_validator(mode="after")
    def _validate_initial_thermoclines(self) -> Self:
        th1 = self.initial_thermocline1
        th2 = self.initial_thermocline2
        n = self.num_layers
        if n < 1:
            raise ValueError("num_layers must be at least 1")
        if not (1 <= th1 <= n):
            raise ValueError(f"initial_thermocline1 must be in [1, num_layers] ([1, {n}]), got {th1}")
        if not (1 <= th2 <= n):
            raise ValueError(f"initial_thermocline2 must be in [1, num_layers] ([1, {n}]), got {th2}")
        if th2 < th1:
            raise ValueError(f"initial_thermocline2 ({th2}) must be >= initial_thermocline1 ({th1})")
        return self

    @model_validator(mode="after")
    def _validate_deficit(self) -> Self:
        if self.initial_deficit_kwh < 0:
            raise ValueError(f"initial_deficit_kwh must be >= 0, got {self.initial_deficit_kwh}")
        if self.deficit_step_kwh <= 0:
            raise ValueError(f"deficit_step_kwh must be positive, got {self.deficit_step_kwh}")
        if self.comfort_cost_weight < 0:
            raise ValueError(f"comfort_cost_weight must be >= 0, got {self.comfort_cost_weight}")
        if self.deficit_holding_cost_weight < 0:
            raise ValueError(f"deficit_holding_cost_weight must be >= 0, got {self.deficit_holding_cost_weight}")
        if not self.deficit_enabled:
            return self
        required = ("chc_delta_t_intercept_f", "chc_delta_t_swt_coeff", "chc_mass_flow_kg_h", "deficit_max_kwh")
        missing = [name for name in required if getattr(self, name) is None]
        if missing:
            raise ValueError(f"deficit_enabled requires {missing}")
        for name in ("chc_mass_flow_kg_h", "deficit_max_kwh"):
            if getattr(self, name) <= 0:
                raise ValueError(f"{name} must be positive, got {getattr(self, name)}")
        return self

    def chc_heat_kwh(self, swt_f: float, hours: float) -> float:
        """Heat the house takes in constant heat call at ``swt_f`` over ``hours``, in heat pump
        thermal kWh (``chc_mass_flow_kg_h`` carries rho)."""
        intercept, coeff, mass_flow = self.chc_delta_t_intercept_f, self.chc_delta_t_swt_coeff, self.chc_mass_flow_kg_h
        if intercept is None or coeff is None or mass_flow is None:
            raise ValueError("chc_heat_kwh requires the chc parameters")
        delta_t_f = max(0.0, intercept + coeff * swt_f)
        # 4.184 kJ/kg/K as the scada's heating_curve.rswt_f, so that the chc heat at its RSWT is its load.
        return mass_flow * hours * 4.184 / 3600 * delta_t_f * 5 / 9

    def delta_T(self, swt: float) -> float:
        return self.hp_constant_lift_f

    def rwt(self, swt_f: float, bucket: int = 0) -> float:
        intercept = self.rwt_intercept_by_bucket[bucket]
        slope = self.rwt_slope_by_bucket[bucket]
        predicted_rwt_f = intercept + slope * swt_f
        if self.rwt_min > swt_f:
            return swt_f
        return max(self.rwt_min, min(predicted_rwt_f, swt_f))

    def COP(self, oat: float, lwt: float) -> float:
        return self.cop_intercept + self.cop_lwt_minus_oat_coeff * max(0, lwt - oat)

    def validate_bid_params_update(self, updated: Params) -> None:
        if not isinstance(updated, HeatPumpWaterTankParams):
            raise TypeError(f"expected HeatPumpWaterTankParams, got {type(updated).__name__}")
        allowed_fields = frozenset({
            "initial_top_temp",
            "initial_middle_temp",
            "initial_bottom_temp",
            "initial_thermocline1",
            "initial_thermocline2",
            "initial_deficit_kwh",
            "hp_currently_on",
        })
        old_dict = self.model_dump()
        new_dict = updated.model_dump()
        disallowed_diffs: dict[str, tuple[object, object]] = {}
        for key, old_val in old_dict.items():
            new_val = new_dict.get(key)
            if old_val != new_val and key not in allowed_fields:
                disallowed_diffs[key] = (old_val, new_val)
        if disallowed_diffs:
            diff_msg = "\n".join(
                f"  {key}: {before} → {after}" for key, (before, after) in disallowed_diffs.items()
            )
            raise ValueError(f"Disallowed params update for bid generation:\n{diff_msg}")