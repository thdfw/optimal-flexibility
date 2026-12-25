//! The params a heat-pump-and-tank transition matrix depends on.

use super::params::{HeatPumpWaterTankParams, NET_HEAT_TO_STORE_MIN_DISCHARGE_KWH};
use crate::graph_optimizer::assets::base::TransitionMatrixParams;
use crate::py::float_repr;

#[derive(Clone, Debug)]
pub struct HeatPumpWaterTankTransitionMatrixParams {
    pub num_layers: i64,
    pub storage_volume_gallons: f64,
    pub hp_constant_lift_f: f64,
    pub load_bucket_upper_kwh: Vec<f64>,
    pub rwt_intercept_by_bucket: Vec<f64>,
    pub rwt_slope_by_bucket: Vec<f64>,
    pub rwt_min: f64,
    pub max_load_kw_th: f64,
    pub hp_max_kw_th: f64,
    pub max_timestep_duration_hours: f64,
    pub net_heat_to_store_min_discharge_kwh: f64,
}

impl HeatPumpWaterTankTransitionMatrixParams {
    pub fn from_asset_params(params: &HeatPumpWaterTankParams) -> Self {
        Self {
            num_layers: params.num_layers,
            storage_volume_gallons: params.storage_volume_gallons,
            hp_constant_lift_f: params.hp_constant_lift_f,
            load_bucket_upper_kwh: params.load_bucket_upper_kwh.clone(),
            rwt_intercept_by_bucket: params.rwt_intercept_by_bucket.clone(),
            rwt_slope_by_bucket: params.rwt_slope_by_bucket.clone(),
            rwt_min: params.rwt_min,
            max_load_kw_th: params.max_load_kw_th,
            hp_max_kw_th: params.hp_max_kw_th,
            max_timestep_duration_hours: params
                .timestep_duration_hours
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, crate::py::max),
            net_heat_to_store_min_discharge_kwh: NET_HEAT_TO_STORE_MIN_DISCHARGE_KWH,
        }
    }
}

fn list(values: &[f64]) -> String {
    format!(
        "[{}]",
        values.iter().map(|v| float_repr(*v)).collect::<Vec<_>>().join(",")
    )
}

impl TransitionMatrixParams for HeatPumpWaterTankTransitionMatrixParams {
    fn sorted_compact_json(&self) -> String {
        let mut fields = [
            ("num_layers", self.num_layers.to_string()),
            ("storage_volume_gallons", float_repr(self.storage_volume_gallons)),
            ("hp_constant_lift_f", float_repr(self.hp_constant_lift_f)),
            ("load_bucket_upper_kwh", list(&self.load_bucket_upper_kwh)),
            ("rwt_intercept_by_bucket", list(&self.rwt_intercept_by_bucket)),
            ("rwt_slope_by_bucket", list(&self.rwt_slope_by_bucket)),
            ("rwt_min", float_repr(self.rwt_min)),
            ("max_load_kw_th", float_repr(self.max_load_kw_th)),
            ("hp_max_kw_th", float_repr(self.hp_max_kw_th)),
            (
                "max_timestep_duration_hours",
                float_repr(self.max_timestep_duration_hours),
            ),
            (
                "net_heat_to_store_min_discharge_kwh",
                float_repr(self.net_heat_to_store_min_discharge_kwh),
            ),
        ];
        fields.sort_by(|a, b| a.0.cmp(b.0));
        let body: Vec<String> = fields.iter().map(|(k, v)| format!("\"{k}\":{v}")).collect();
        format!("{{{}}}", body.join(","))
    }
}
