//! Net heat into the store over one step, on a 0.1 kWh grid.

use std::fmt;

use crate::graph_optimizer::assets::base::Action;
use crate::py::float_repr;

#[derive(Clone, Debug, PartialEq)]
pub struct HeatPumpWaterTankAction {
    pub index: usize,
    pub heat_to_store_kwh: f64,
    /// Heat the house takes in this step, in heat pump thermal kWh. `None`: the load forecast.
    /// Set per edge when the house deficit is on (see `docs/house_thermal_mass.md`).
    pub house_heat_kwh: Option<f64>,
}

impl Action for HeatPumpWaterTankAction {
    fn index(&self) -> usize {
        self.index
    }
}

impl fmt::Display for HeatPumpWaterTankAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "index={} heat_to_store_kwh={} house_heat_kwh={}",
            self.index,
            float_repr(self.heat_to_store_kwh),
            self.house_heat_kwh.map_or("None".into(), float_repr)
        )
    }
}
