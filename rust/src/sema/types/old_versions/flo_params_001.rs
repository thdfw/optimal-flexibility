//! Sema: https://schemas.electricity.works/types/flo.params/001

use serde::{Deserialize, Serialize};

use super::super::super::base::float_repr;
use super::super::super::base::{sema_literal, SemaError, SemaType};
use super::super::super::enums::seasonal_storage_mode::SeasonalStorageMode;
use super::super::super::property_format::LeftRightDot;
use super::super::super::property_format::PositiveInt;
use super::super::super::property_format::UTCMilliseconds;
use super::super::super::property_format::UTCSeconds;
use super::super::super::property_format::UUID4Str;
use super::super::super::types::flo_optimal_path::FloOptimalPath;
use super::super::super::types::flo_params::FloParams;
use super::super::super::types::flo_tuning_alice::FloTuningAlice;
use super::super::super::types::old_versions::flo_params_002::FloParams002;
use super::super::super::types::old_versions::flo_tuning_bruce_001::FloTuningBruce001;

sema_literal!(FloParams001TypeName, "flo.params");
sema_literal!(FloParams001Version, "001");

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FloParams001Tuning {
    FloTuningAlice(Box<FloTuningAlice>),
    FloTuningBruce001(Box<FloTuningBruce001>),
}

impl FloParams001Tuning {
    pub fn validate(&self) -> Result<(), SemaError> {
        match self {
            FloParams001Tuning::FloTuningAlice(word) => word.validate(),
            FloParams001Tuning::FloTuningBruce001(word) => word.validate(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FloParams001 {
    #[serde(rename = "TypeName", default)]
    pub type_name: FloParams001TypeName,
    #[serde(rename = "Version", default)]
    pub version: FloParams001Version,
    #[serde(rename = "GNodeAlias")]
    pub g_node_alias: LeftRightDot,
    #[serde(rename = "CreatedMs")]
    pub created_ms: UTCMilliseconds,
    #[serde(rename = "StartUnixS")]
    pub start_unix_s: UTCSeconds,
    #[serde(rename = "StepDurationMinutes")]
    pub step_duration_minutes: Vec<PositiveInt>,
    #[serde(rename = "LmpUsdMwhList")]
    pub lmp_usd_mwh_list: Vec<f64>,
    #[serde(rename = "DistUsdMwhList")]
    pub dist_usd_mwh_list: Vec<f64>,
    #[serde(rename = "OatFList")]
    pub oat_f_list: Vec<f64>,
    #[serde(rename = "LoadKwhList")]
    pub load_kwh_list: Vec<f64>,
    #[serde(rename = "RswtFList")]
    pub rswt_f_list: Vec<f64>,
    #[serde(rename = "WeatherForecastId")]
    pub weather_forecast_id: UUID4Str,
    #[serde(rename = "SeasonalStorageMode")]
    pub seasonal_storage_mode: SeasonalStorageMode,
    #[serde(rename = "TanksModeled")]
    pub tanks_modeled: PositiveInt,
    #[serde(rename = "GallonsPerTank")]
    pub gallons_per_tank: PositiveInt,
    #[serde(rename = "TempSensorsPerTank")]
    pub temp_sensors_per_tank: PositiveInt,
    #[serde(rename = "MaxTankTempF")]
    pub max_tank_temp_f: f64,
    #[serde(rename = "InitialTopTempF")]
    pub initial_top_temp_f: f64,
    #[serde(rename = "InitialMiddleTempF")]
    pub initial_middle_temp_f: f64,
    #[serde(rename = "InitialBottomTempF")]
    pub initial_bottom_temp_f: f64,
    #[serde(rename = "InitialThermocline1")]
    pub initial_thermocline1: PositiveInt,
    #[serde(rename = "InitialThermocline2")]
    pub initial_thermocline2: PositiveInt,
    #[serde(rename = "HpCurrentlyOn")]
    pub hp_currently_on: bool,
    #[serde(rename = "HpMaxKwEl")]
    pub hp_max_kw_el: f64,
    #[serde(rename = "HpTurnOnMinutes")]
    pub hp_turn_on_minutes: PositiveInt,
    #[serde(rename = "CopIntercept")]
    pub cop_intercept: f64,
    #[serde(rename = "CopOatCoeff")]
    pub cop_oat_coeff: f64,
    #[serde(rename = "CopLwtCoeff")]
    pub cop_lwt_coeff: f64,
    #[serde(rename = "CopMin")]
    pub cop_min: f64,
    #[serde(rename = "CopMinOatF")]
    pub cop_min_oat_f: f64,
    #[serde(rename = "PriceMaxUsdMwh")]
    pub price_max_usd_mwh: f64,
    #[serde(rename = "PriceMinUsdMwh")]
    pub price_min_usd_mwh: f64,
    #[serde(
        rename = "PreviousOptimalPath",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub previous_optimal_path: Option<FloOptimalPath>,
    #[serde(
        rename = "PreviousEstimateElecUsdMwhNow",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub previous_estimate_elec_usd_mwh_now: Option<f64>,
    #[serde(rename = "Tuning")]
    pub tuning: FloParams001Tuning,
}

impl FloParams001 {
    /// Axiom 1: StepListLengths
    /// StepDurationMinutes, LmpUsdMwhList, DistUsdMwhList, OatFList, LoadKwhList and RswtFList SHALL be non-empty and of the same length.
    fn check_axiom_1(&self) -> Result<(), SemaError> {
        let lengths = [
            ("StepDurationMinutes", self.step_duration_minutes.len()),
            ("LmpUsdMwhList", self.lmp_usd_mwh_list.len()),
            ("DistUsdMwhList", self.dist_usd_mwh_list.len()),
            ("OatFList", self.oat_f_list.len()),
            ("LoadKwhList", self.load_kwh_list.len()),
            ("RswtFList", self.rswt_f_list.len()),
        ];
        let all_equal = lengths.iter().all(|(_, n)| *n == lengths[0].1);
        if !all_equal || lengths[0].1 == 0 {
            let shown: Vec<String> = lengths
                .iter()
                .map(|(name, n)| format!("'{name}': {n}"))
                .collect();
            return Err(SemaError::invalid(format!(
                "Axiom 1 (StepListLengths) failed: the per-step lists must be non-empty and of one length; got {}{}{}.",
                "{",
                shown.join(", "),
                "}"
            )));
        }
        Ok(())
    }

    /// Axiom 2: ThermoclinesWithinTheStore
    /// InitialThermocline1 SHALL be at most InitialThermocline2, and InitialThermocline2 SHALL be
    /// at most TempSensorsPerTank times TanksModeled.
    fn check_axiom_2(&self) -> Result<(), SemaError> {
        let top = *self.temp_sensors_per_tank * *self.tanks_modeled;
        let (t1, t2) = (*self.initial_thermocline1, *self.initial_thermocline2);
        if !(t1 <= t2 && t2 <= top) {
            return Err(SemaError::invalid(format!(
                "Axiom 2 (ThermoclinesWithinTheStore) failed: need InitialThermocline1 ({t1}) <= \
                 InitialThermocline2 ({t2}) <= TempSensorsPerTank * TanksModeled ({top})."
            )));
        }
        Ok(())
    }

    /// Axiom 3: BufferIsOneTank
    /// If SeasonalStorageMode is BufferOnly, TanksModeled SHALL be 1.
    fn check_axiom_3(&self) -> Result<(), SemaError> {
        if self.seasonal_storage_mode.value() == "BufferOnly" && *self.tanks_modeled != 1 {
            return Err(SemaError::invalid(format!(
                "Axiom 3 (BufferIsOneTank) failed: BufferOnly models one tank; got TanksModeled {}.",
                *self.tanks_modeled
            )));
        }
        Ok(())
    }

    /// Axiom 4: PriceBounds
    /// PriceMinUsdMwh SHALL be less than PriceMaxUsdMwh.
    fn check_axiom_4(&self) -> Result<(), SemaError> {
        if self.price_min_usd_mwh.partial_cmp(&self.price_max_usd_mwh)
            != Some(std::cmp::Ordering::Less)
        {
            return Err(SemaError::invalid(format!(
                "Axiom 4 (PriceBounds) failed: PriceMinUsdMwh ({}) must be less than PriceMaxUsdMwh ({}).",
                float_repr(self.price_min_usd_mwh),
                float_repr(self.price_max_usd_mwh)
            )));
        }
        Ok(())
    }

    /// Axiom 5: PreviousRunTogether
    /// PreviousOptimalPath and PreviousEstimateElecUsdMwhNow SHALL be both present or both
    /// absent.
    fn check_axiom_5(&self) -> Result<(), SemaError> {
        if self.previous_optimal_path.is_none() != self.previous_estimate_elec_usd_mwh_now.is_none()
        {
            return Err(SemaError::invalid(
                "Axiom 5 (PreviousRunTogether) failed: PreviousOptimalPath and \
                 PreviousEstimateElecUsdMwhNow must be both present or both absent.",
            ));
        }
        Ok(())
    }

    /// - PriceUsdMwhList: add, in place of LmpUsdMwhList and DistUsdMwhList
    /// - PriceForecastId: add
    pub fn upgrade(&self) -> Result<FloParams002, SemaError> {
        Err(SemaError::upgrade_requires_context(
            "FloParams001 cannot be upgraded to FloParams002 without context: \
             v002 adds the required PriceForecastId, the identity of the price forecast the price list was read \
             from, which a v001 message does not state and which SHALL NOT be fabricated.",
        ))
    }

    /// This word upgraded step by step to flo.params 005.
    pub fn to_latest(&self) -> Result<FloParams, SemaError> {
        self.upgrade()?.to_latest()
    }
}

impl SemaType for FloParams001 {
    const TYPE_NAME: &'static str = "flo.params";
    const VERSION: Option<&'static str> = Some("001");
    const FIELD_NAMES: &'static [&'static str] = &[
        "TypeName",
        "Version",
        "GNodeAlias",
        "CreatedMs",
        "StartUnixS",
        "StepDurationMinutes",
        "LmpUsdMwhList",
        "DistUsdMwhList",
        "OatFList",
        "LoadKwhList",
        "RswtFList",
        "WeatherForecastId",
        "SeasonalStorageMode",
        "TanksModeled",
        "GallonsPerTank",
        "TempSensorsPerTank",
        "MaxTankTempF",
        "InitialTopTempF",
        "InitialMiddleTempF",
        "InitialBottomTempF",
        "InitialThermocline1",
        "InitialThermocline2",
        "HpCurrentlyOn",
        "HpMaxKwEl",
        "HpTurnOnMinutes",
        "CopIntercept",
        "CopOatCoeff",
        "CopLwtCoeff",
        "CopMin",
        "CopMinOatF",
        "PriceMaxUsdMwh",
        "PriceMinUsdMwh",
        "PreviousOptimalPath",
        "PreviousEstimateElecUsdMwhNow",
        "Tuning",
    ];

    fn validate(&self) -> Result<(), SemaError> {
        if let Some(value) = &self.previous_optimal_path {
            value.validate()?;
        }
        self.tuning.validate()?;
        self.check_axiom_1()?;
        self.check_axiom_2()?;
        self.check_axiom_3()?;
        self.check_axiom_4()?;
        self.check_axiom_5()?;
        Ok(())
    }
}

impl FloParams001 {
    /// The field names as the Python runtime spells them.
    pub const FIELD_SNAKE_NAMES: &'static [&'static str] = &[
        "type_name",
        "version",
        "g_node_alias",
        "created_ms",
        "start_unix_s",
        "step_duration_minutes",
        "lmp_usd_mwh_list",
        "dist_usd_mwh_list",
        "oat_f_list",
        "load_kwh_list",
        "rswt_f_list",
        "weather_forecast_id",
        "seasonal_storage_mode",
        "tanks_modeled",
        "gallons_per_tank",
        "temp_sensors_per_tank",
        "max_tank_temp_f",
        "initial_top_temp_f",
        "initial_middle_temp_f",
        "initial_bottom_temp_f",
        "initial_thermocline1",
        "initial_thermocline2",
        "hp_currently_on",
        "hp_max_kw_el",
        "hp_turn_on_minutes",
        "cop_intercept",
        "cop_oat_coeff",
        "cop_lwt_coeff",
        "cop_min",
        "cop_min_oat_f",
        "price_max_usd_mwh",
        "price_min_usd_mwh",
        "previous_optimal_path",
        "previous_estimate_elec_usd_mwh_now",
        "tuning",
    ];
}
