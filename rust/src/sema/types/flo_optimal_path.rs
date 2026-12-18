//! Sema: https://schemas.electricity.works/types/flo.optimal.path/000

use serde::{Deserialize, Serialize};

use super::super::base::{sema_literal, SemaError, SemaType};
use super::super::property_format::PositiveInt;
use super::super::property_format::UTCSeconds;

sema_literal!(FloOptimalPathTypeName, "flo.optimal.path");
sema_literal!(FloOptimalPathVersion, "000");

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FloOptimalPath {
    #[serde(rename = "TypeName", default)]
    pub type_name: FloOptimalPathTypeName,
    #[serde(rename = "Version", default)]
    pub version: FloOptimalPathVersion,
    #[serde(rename = "StartUnixS")]
    pub start_unix_s: UTCSeconds,
    #[serde(rename = "StepDurationMinutes")]
    pub step_duration_minutes: Vec<PositiveInt>,
    #[serde(rename = "HpAvgWList")]
    pub hp_avg_w_list: Vec<i64>,
    #[serde(rename = "StoreWhList")]
    pub store_wh_list: Vec<i64>,
}

impl FloOptimalPath {
    /// Axiom 1: StepListLengths
    /// StepDurationMinutes, HpAvgWList and StoreWhList SHALL have the same length.
    fn check_axiom_1(&self) -> Result<(), SemaError> {
        let n = self.step_duration_minutes.len();
        if self.hp_avg_w_list.len() != n || self.store_wh_list.len() != n {
            return Err(SemaError::invalid(format!(
                "Axiom 1 (StepListLengths) failed: StepDurationMinutes ({n}), HpAvgWList ({}) and StoreWhList \
                 ({}) must have the same length.",
                self.hp_avg_w_list.len(),
                self.store_wh_list.len()
            )));
        }
        Ok(())
    }

    /// This word at its latest version: itself.
    pub fn to_latest(&self) -> Result<Self, SemaError> {
        Ok(self.clone())
    }
}

impl SemaType for FloOptimalPath {
    const TYPE_NAME: &'static str = "flo.optimal.path";
    const VERSION: Option<&'static str> = Some("000");
    const FIELD_NAMES: &'static [&'static str] = &[
        "TypeName",
        "Version",
        "StartUnixS",
        "StepDurationMinutes",
        "HpAvgWList",
        "StoreWhList",
    ];

    fn validate(&self) -> Result<(), SemaError> {
        self.check_axiom_1()?;
        Ok(())
    }
}

impl FloOptimalPath {
    /// The field names as the Python runtime spells them.
    pub const FIELD_SNAKE_NAMES: &'static [&'static str] = &[
        "type_name",
        "version",
        "start_unix_s",
        "step_duration_minutes",
        "hp_avg_w_list",
        "store_wh_list",
    ];
}
