//! Sema: https://schemas.electricity.works/types/flo.tuning.bruce/002

use serde::{Deserialize, Serialize};

use super::super::super::base::float_list_repr;
use super::super::super::base::{sema_literal, SemaError, SemaType};
use super::super::super::property_format::NonNegativeInt;
use super::super::super::property_format::PositiveInt;
use super::super::super::types::flo_tuning_bruce::FloTuningBruce;
use serde_json::Map;
use serde_json::Value;

sema_literal!(FloTuningBruce002TypeName, "flo.tuning.bruce");
sema_literal!(FloTuningBruce002Version, "002");

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FloTuningBruce002 {
    #[serde(rename = "TypeName", default)]
    pub type_name: FloTuningBruce002TypeName,
    #[serde(rename = "Version", default)]
    pub version: FloTuningBruce002Version,
    #[serde(rename = "NumLayers")]
    pub num_layers: PositiveInt,
    #[serde(rename = "StorageLossesPercent")]
    pub storage_losses_percent: f64,
    #[serde(rename = "HpMinKwEl")]
    pub hp_min_kw_el: f64,
    #[serde(rename = "HpMaxKwTh")]
    pub hp_max_kw_th: f64,
    #[serde(rename = "MaxLoadKwTh")]
    pub max_load_kw_th: f64,
    #[serde(rename = "HpConstantLiftF")]
    pub hp_constant_lift_f: f64,
    #[serde(rename = "LoadBucketUpperKwhList")]
    pub load_bucket_upper_kwh_list: Vec<f64>,
    #[serde(rename = "RwtInterceptByBucketList")]
    pub rwt_intercept_by_bucket_list: Vec<f64>,
    #[serde(rename = "RwtSlopeByBucketList")]
    pub rwt_slope_by_bucket_list: Vec<f64>,
    #[serde(rename = "RwtMinF")]
    pub rwt_min_f: f64,
    #[serde(rename = "RswtPenaltyEnabled")]
    pub rswt_penalty_enabled: bool,
    #[serde(rename = "RswtPenaltyWeight")]
    pub rswt_penalty_weight: f64,
    #[serde(rename = "RswtPenaltyDecay")]
    pub rswt_penalty_decay: f64,
    #[serde(rename = "RswtPenaltyExponentRate")]
    pub rswt_penalty_exponent_rate: f64,
    #[serde(rename = "RswtPenaltyDecayMaxHour")]
    pub rswt_penalty_decay_max_hour: NonNegativeInt,
    #[serde(rename = "UnmetLoadPenaltyEnabled")]
    pub unmet_load_penalty_enabled: bool,
    #[serde(rename = "UnmetLoadPenaltyWeight")]
    pub unmet_load_penalty_weight: f64,
    #[serde(rename = "ShortCyclePenaltyEnabled")]
    pub short_cycle_penalty_enabled: bool,
    #[serde(rename = "ShortCyclePenaltyWeight")]
    pub short_cycle_penalty_weight: f64,
    #[serde(rename = "StabilityPenaltyEnabled")]
    pub stability_penalty_enabled: bool,
    #[serde(rename = "StabilityPenaltyWeight")]
    pub stability_penalty_weight: f64,
    #[serde(rename = "StabilityPenaltyDecay")]
    pub stability_penalty_decay: f64,
    #[serde(rename = "StabilityPenaltyThresholdKwh")]
    pub stability_penalty_threshold_kwh: f64,
    #[serde(rename = "StabilityPenaltyThresholdPriceMwh")]
    pub stability_penalty_threshold_price_mwh: f64,
    #[serde(rename = "StabilityPenaltyHorizonHours")]
    pub stability_penalty_horizon_hours: NonNegativeInt,
    #[serde(rename = "TerminalCostEnabled")]
    pub terminal_cost_enabled: bool,
    #[serde(rename = "TerminalCostEndWindowHours")]
    pub terminal_cost_end_window_hours: NonNegativeInt,
}

impl FloTuningBruce002 {
    /// Axiom 1: OneLinePerBucket
    /// RwtInterceptByBucketList and RwtSlopeByBucketList SHALL each have exactly one more
    /// element than LoadBucketUpperKwhList.
    fn check_axiom_1(&self) -> Result<(), SemaError> {
        let n = self.load_bucket_upper_kwh_list.len() + 1;
        if self.rwt_intercept_by_bucket_list.len() != n || self.rwt_slope_by_bucket_list.len() != n
        {
            return Err(SemaError::invalid(format!(
                "Axiom 1 (OneLinePerBucket) failed: RwtInterceptByBucketList ({}) and RwtSlopeByBucketList \
                 ({}) must each have {n} elements, one more than LoadBucketUpperKwhList.",
                self.rwt_intercept_by_bucket_list.len(),
                self.rwt_slope_by_bucket_list.len()
            )));
        }
        Ok(())
    }

    /// Axiom 2: BucketsAscend
    /// LoadBucketUpperKwhList SHALL be positive and strictly increasing.
    fn check_axiom_2(&self) -> Result<(), SemaError> {
        let bounds = &self.load_bucket_upper_kwh_list;
        if bounds.iter().any(|b| *b <= 0.0) || bounds.windows(2).any(|w| w[1] <= w[0]) {
            return Err(SemaError::invalid(format!(
                "Axiom 2 (BucketsAscend) failed: LoadBucketUpperKwhList must be positive and strictly \
                 increasing; got {}.",
                float_list_repr(bounds)
            )));
        }
        Ok(())
    }

    /// - Experimental: add, an open container for knobs under tuning
    /// - UnmetLoadPenaltyEnabled, UnmetLoadPenaltyWeight: move into Experimental
    pub fn upgrade(&self) -> Result<FloTuningBruce, SemaError> {
        let mut data = self.to_dict();
        let mut experimental = Map::new();
        for key in ["UnmetLoadPenaltyEnabled", "UnmetLoadPenaltyWeight"] {
            experimental.insert(key.into(), data.shift_remove(key).unwrap_or(Value::Null));
        }
        data.insert("Experimental".into(), Value::Object(experimental));
        data.insert("Version".into(), Value::from("003"));
        FloTuningBruce::from_dict(&Value::Object(data))
    }

    /// This word upgraded step by step to flo.tuning.bruce 003.
    pub fn to_latest(&self) -> Result<FloTuningBruce, SemaError> {
        self.upgrade()?.to_latest()
    }
}

impl SemaType for FloTuningBruce002 {
    const TYPE_NAME: &'static str = "flo.tuning.bruce";
    const VERSION: Option<&'static str> = Some("002");
    const FIELD_NAMES: &'static [&'static str] = &[
        "TypeName",
        "Version",
        "NumLayers",
        "StorageLossesPercent",
        "HpMinKwEl",
        "HpMaxKwTh",
        "MaxLoadKwTh",
        "HpConstantLiftF",
        "LoadBucketUpperKwhList",
        "RwtInterceptByBucketList",
        "RwtSlopeByBucketList",
        "RwtMinF",
        "RswtPenaltyEnabled",
        "RswtPenaltyWeight",
        "RswtPenaltyDecay",
        "RswtPenaltyExponentRate",
        "RswtPenaltyDecayMaxHour",
        "UnmetLoadPenaltyEnabled",
        "UnmetLoadPenaltyWeight",
        "ShortCyclePenaltyEnabled",
        "ShortCyclePenaltyWeight",
        "StabilityPenaltyEnabled",
        "StabilityPenaltyWeight",
        "StabilityPenaltyDecay",
        "StabilityPenaltyThresholdKwh",
        "StabilityPenaltyThresholdPriceMwh",
        "StabilityPenaltyHorizonHours",
        "TerminalCostEnabled",
        "TerminalCostEndWindowHours",
    ];

    fn validate(&self) -> Result<(), SemaError> {
        self.check_axiom_1()?;
        self.check_axiom_2()?;
        Ok(())
    }
}

impl FloTuningBruce002 {
    /// The field names as the Python runtime spells them.
    pub const FIELD_SNAKE_NAMES: &'static [&'static str] = &[
        "type_name",
        "version",
        "num_layers",
        "storage_losses_percent",
        "hp_min_kw_el",
        "hp_max_kw_th",
        "max_load_kw_th",
        "hp_constant_lift_f",
        "load_bucket_upper_kwh_list",
        "rwt_intercept_by_bucket_list",
        "rwt_slope_by_bucket_list",
        "rwt_min_f",
        "rswt_penalty_enabled",
        "rswt_penalty_weight",
        "rswt_penalty_decay",
        "rswt_penalty_exponent_rate",
        "rswt_penalty_decay_max_hour",
        "unmet_load_penalty_enabled",
        "unmet_load_penalty_weight",
        "short_cycle_penalty_enabled",
        "short_cycle_penalty_weight",
        "stability_penalty_enabled",
        "stability_penalty_weight",
        "stability_penalty_decay",
        "stability_penalty_threshold_kwh",
        "stability_penalty_threshold_price_mwh",
        "stability_penalty_horizon_hours",
        "terminal_cost_enabled",
        "terminal_cost_end_window_hours",
    ];
}
