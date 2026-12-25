import time
import pandas as pd

from bruce.graph_optimizer.assets.heat_pump_water_tank import (
    HeatPumpWaterTankAsset,
    HeatPumpWaterTankParams,
    plot_graph_results,
)
from bruce.graph_optimizer import Graph, get_logger, plot_bid, setup_logging

setup_logging()
logger = get_logger("main")

# Temporary: example input data
LMP = [28.14, 28.53, 46.38, 44.84, 44.8, 32.94, 39.68, 32.07, 30.07, 27.95, 29.87, 35.63, 45.63, 50.21, 54.74, 55.89, 46.9, 40.9, 33.31, 25.57, 27.12, 26.18, 24.94, 24.54, 28.14, 28.53, 46.38, 44.84, 44.8, 32.94, 39.68, 32.07, 30.07, 27.95, 29.87, 35.63, 45.63, 50.21, 54.74, 55.89, 46.9, 40.9, 33.31, 25.57, 27.12, 26.18, 24.94, 24.54]
DIST = [50.13, 50.13, 487.63, 487.63, 487.63, 487.63, 487.63, 54.98, 54.98, 54.98, 54.98, 487.63, 487.63, 487.63, 487.63, 50.13, 50.13, 50.13, 50.13, 50.13, 50.13, 50.13, 50.13, 50.13, 50.13, 50.13, 487.63, 487.63, 487.63, 487.63, 487.63, 54.98, 54.98, 54.98, 54.98, 487.63, 487.63, 487.63, 487.63, 50.13, 50.13, 50.13, 50.13, 50.13, 50.13, 50.13, 50.13, 50.13]
input_data = {
    'elec_price_mwh': [lmp+dist for lmp, dist in zip(LMP, DIST)],
    'rswt_f': [120]*len(LMP),
    'load_kwh': [4]*len(LMP),
    'oat_f': [30]*len(LMP)
}
df = pd.DataFrame(input_data)
TIMES_LONGER = 1
df = pd.concat([df]*TIMES_LONGER, ignore_index=True)

# df = pd.read_csv('data/input_data.csv')

horizon_timesteps = 48*TIMES_LONGER

# House thermal mass (docs/house_thermal_mass.md). Placeholder chc regression (Beech, in °F);
# the mass flow (the distribution's times rho) is chosen so that the chc heat at the RSWT equals the
# load, as the scada's RSWT does.
DEFICIT = True
CHC_INTERCEPT_F, CHC_SWT_COEFF = -24.556, 0.305
chc_delta_t_c = (CHC_INTERCEPT_F + CHC_SWT_COEFF * input_data['rswt_f'][0]) * 5 / 9
DEFICIT_PARAMS = dict(
    deficit_enabled=True,
    chc_delta_t_intercept_f=CHC_INTERCEPT_F,
    chc_delta_t_swt_coeff=CHC_SWT_COEFF,
    chc_mass_flow_kg_h=input_data['load_kwh'][0] * 3600 / (4.184 * chc_delta_t_c),
    deficit_max_kwh=4.0,
    deficit_step_kwh=1.0,
    initial_deficit_kwh=0.0,
    comfort_cost_weight=0.1,
    deficit_holding_cost_weight=0.1,
) if DEFICIT else {}
timestep_duration_hours = [1.0] * horizon_timesteps

params = HeatPumpWaterTankParams(
    horizon=horizon_timesteps,
    start_unix_s=int(time.time()),
    site_id="local.dev",
    timestep_duration_hours=timestep_duration_hours,
    elec_price_mwh=df['elec_price_mwh'].tolist()[:horizon_timesteps],
    lmp_usd_mwh=LMP[:horizon_timesteps],
    rswt_f = df['rswt_f'].tolist()[:horizon_timesteps],
    load_kwh = df['load_kwh'].tolist()[:horizon_timesteps],
    oat_f = df['oat_f'].tolist()[:horizon_timesteps],
    # hp_forced_off_steps = [2,3,4,5,6]
    **DEFICIT_PARAMS,
)
asset = HeatPumpWaterTankAsset(params)
graph = Graph(asset)
graph.find_shortest_path()
plot_graph_results(graph)

# forecast_price = params.elec_price_mwh[0]
# pq_pairs = graph.generate_bid(forecast_price_mwh=forecast_price)
# plot_bid(pq_pairs, forecast_price)