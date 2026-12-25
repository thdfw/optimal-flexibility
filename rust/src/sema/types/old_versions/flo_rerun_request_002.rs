//! Sema: https://schemas.electricity.works/types/flo.rerun.request/002

use serde::{Deserialize, Serialize};

use super::super::super::base::{sema_literal, SemaError, SemaType};
use super::super::super::property_format::NonNegativeInt;
use super::super::super::types::flo_rerun_request::FloRerunRequest;
use super::super::super::types::old_versions::flo_params_001::FloParams001;
use super::super::super::types::old_versions::flo_params_002::FloParams002;
use super::super::super::types::old_versions::flo_params_003::FloParams003;
use super::super::super::types::old_versions::flo_params_004::FloParams004;
use serde_json::Value;

sema_literal!(FloRerunRequest002TypeName, "flo.rerun.request");
sema_literal!(FloRerunRequest002Version, "002");

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FloRerunRequest002Params {
    FloParams001(Box<FloParams001>),
    FloParams002(Box<FloParams002>),
    FloParams003(Box<FloParams003>),
    FloParams004(Box<FloParams004>),
}

impl FloRerunRequest002Params {
    pub fn validate(&self) -> Result<(), SemaError> {
        match self {
            FloRerunRequest002Params::FloParams001(word) => word.validate(),
            FloRerunRequest002Params::FloParams002(word) => word.validate(),
            FloRerunRequest002Params::FloParams003(word) => word.validate(),
            FloRerunRequest002Params::FloParams004(word) => word.validate(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FloRerunRequest002 {
    #[serde(rename = "TypeName", default)]
    pub type_name: FloRerunRequest002TypeName,
    #[serde(rename = "Version", default)]
    pub version: FloRerunRequest002Version,
    #[serde(rename = "Params")]
    pub params: FloRerunRequest002Params,
    #[serde(rename = "HpForcedOnSteps")]
    pub hp_forced_on_steps: Vec<NonNegativeInt>,
    #[serde(rename = "HpForcedOffSteps")]
    pub hp_forced_off_steps: Vec<NonNegativeInt>,
}

impl FloRerunRequest002 {
    /// Axiom 1: ForcedStepsWithinHorizon
    /// Each element of HpForcedOnSteps and HpForcedOffSteps SHALL be an integer in the half-open
    /// range from 0 up to but not including the length of Params.StepDurationMinutes.
    fn check_axiom_1(&self) -> Result<(), SemaError> {
        let horizon = self.params_step_count() as i64;
        for (name, steps) in [
            ("hp_forced_on_steps", &self.hp_forced_on_steps),
            ("hp_forced_off_steps", &self.hp_forced_off_steps),
        ] {
            let out_of_range: Vec<i64> = steps
                .iter()
                .map(|s| **s)
                .filter(|s| !(0 <= *s && *s < horizon))
                .collect();
            if !out_of_range.is_empty() {
                return Err(SemaError::invalid(format!(
                    "Axiom 1 (ForcedStepsWithinHorizon) failed: {name} must be in [0, {horizon}), got {out_of_range:?}."
                )));
            }
        }
        Ok(())
    }

    /// Axiom 2: ForcedOnOffDisjoint
    /// No step index SHALL appear in both HpForcedOnSteps and HpForcedOffSteps.
    fn check_axiom_2(&self) -> Result<(), SemaError> {
        let off: Vec<i64> = self.hp_forced_off_steps.iter().map(|s| **s).collect();
        let mut both: Vec<i64> = self
            .hp_forced_on_steps
            .iter()
            .map(|s| **s)
            .filter(|s| off.contains(s))
            .collect();
        both.sort_unstable();
        both.dedup();
        if !both.is_empty() {
            return Err(SemaError::invalid(format!(
                "Axiom 2 (ForcedOnOffDisjoint) failed: steps cannot be forced both on and off: {both:?}."
            )));
        }
        Ok(())
    }

    /// The number of steps in the wrapped params, whichever version they are.
    fn params_step_count(&self) -> usize {
        match &self.params {
            FloRerunRequest002Params::FloParams001(params) => params.step_duration_minutes.len(),
            FloRerunRequest002Params::FloParams002(params) => params.step_duration_minutes.len(),
            FloRerunRequest002Params::FloParams003(params) => params.step_duration_minutes.len(),
            FloRerunRequest002Params::FloParams004(params) => params.step_duration_minutes.len(),
        }
    }

    /// - Params: flo.params 005 joins the union; a 004 is lifted to 005
    pub fn upgrade(&self) -> Result<FloRerunRequest, SemaError> {
        let mut data = self.to_dict();
        if let FloRerunRequest002Params::FloParams004(params) = &self.params {
            data.insert("Params".into(), Value::Object(params.upgrade()?.to_dict()));
        }
        data.insert("Version".into(), Value::from("003"));
        FloRerunRequest::from_dict(&Value::Object(data))
    }

    /// This word upgraded step by step to flo.rerun.request 003.
    pub fn to_latest(&self) -> Result<FloRerunRequest, SemaError> {
        self.upgrade()?.to_latest()
    }
}

impl SemaType for FloRerunRequest002 {
    const TYPE_NAME: &'static str = "flo.rerun.request";
    const VERSION: Option<&'static str> = Some("002");
    const FIELD_NAMES: &'static [&'static str] = &[
        "TypeName",
        "Version",
        "Params",
        "HpForcedOnSteps",
        "HpForcedOffSteps",
    ];

    fn validate(&self) -> Result<(), SemaError> {
        self.params.validate()?;
        self.check_axiom_1()?;
        self.check_axiom_2()?;
        Ok(())
    }
}

impl FloRerunRequest002 {
    /// The field names as the Python runtime spells them.
    pub const FIELD_SNAKE_NAMES: &'static [&'static str] = &[
        "type_name",
        "version",
        "params",
        "hp_forced_on_steps",
        "hp_forced_off_steps",
    ];
}
