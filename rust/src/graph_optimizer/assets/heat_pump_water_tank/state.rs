//! A tank of three temperature bands split by two thermoclines, counted in layers from the top.

use std::fmt;

use super::params::HeatPumpWaterTankParams;
use crate::graph_optimizer::assets::base::State;
use crate::numerics::energy_kwh;
use crate::py::float_repr;

pub fn compute_energy(
    top_temp: f64,
    middle_temp: f64,
    bottom_temp: f64,
    thermocline1: i64,
    thermocline2: i64,
    params: &HeatPumpWaterTankParams,
) -> f64 {
    energy_kwh(
        top_temp,
        middle_temp,
        bottom_temp,
        thermocline1 as i32,
        thermocline2 as i32,
        params.num_layers as i32,
        params.storage_volume_gallons,
    )
}

#[derive(Clone, Debug, PartialEq)]
pub struct HeatPumpWaterTankState {
    pub index: i64,
    pub top_temp: f64,
    pub middle_temp: f64,
    pub bottom_temp: f64,
    pub thermocline1: i64,
    pub thermocline2: i64,
    pub energy: f64,
}

impl HeatPumpWaterTankState {
    pub fn build(
        top_temp: f64,
        middle_temp: f64,
        bottom_temp: f64,
        thermocline1: i64,
        thermocline2: i64,
        params: &HeatPumpWaterTankParams,
        index: i64,
    ) -> Self {
        Self {
            index,
            top_temp,
            middle_temp,
            bottom_temp,
            thermocline1,
            thermocline2,
            energy: compute_energy(top_temp, middle_temp, bottom_temp, thermocline1, thermocline2, params),
        }
    }
}

impl State for HeatPumpWaterTankState {
    fn index(&self) -> i64 {
        self.index
    }
}

impl fmt::Display for HeatPumpWaterTankState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "index={} top_temp={} middle_temp={} bottom_temp={} thermocline1={} thermocline2={} energy={}",
            self.index,
            float_repr(self.top_temp),
            float_repr(self.middle_temp),
            float_repr(self.bottom_temp),
            self.thermocline1,
            self.thermocline2,
            float_repr(self.energy)
        )
    }
}
