//! Sema: https://schemas.electricity.works/types/flo.tank.store.path/000

use serde::{Deserialize, Serialize};

use super::super::base::{sema_literal, SemaError, SemaType};
use super::super::property_format::PositiveInt;

sema_literal!(FloTankStorePathTypeName, "flo.tank.store.path");
sema_literal!(FloTankStorePathVersion, "000");

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FloTankStorePath {
    #[serde(rename = "TypeName", default)]
    pub type_name: FloTankStorePathTypeName,
    #[serde(rename = "Version", default)]
    pub version: FloTankStorePathVersion,
    #[serde(rename = "StoreLayers")]
    pub store_layers: PositiveInt,
    #[serde(rename = "TopFList")]
    pub top_f_list: Vec<i64>,
    #[serde(rename = "MiddleFList")]
    pub middle_f_list: Vec<i64>,
    #[serde(rename = "BottomFList")]
    pub bottom_f_list: Vec<i64>,
    #[serde(rename = "Thermocline1List")]
    pub thermocline1_list: Vec<PositiveInt>,
    #[serde(rename = "Thermocline2List")]
    pub thermocline2_list: Vec<PositiveInt>,
    #[serde(rename = "EmptyStoreWh")]
    pub empty_store_wh: i64,
    #[serde(rename = "FullStoreWh")]
    pub full_store_wh: i64,
}

impl FloTankStorePath {
    /// Axiom 1: StepListLengths
    /// TopFList, MiddleFList, BottomFList, Thermocline1List and Thermocline2List SHALL have the
    /// same length.
    fn check_axiom_1(&self) -> Result<(), SemaError> {
        let n = self.top_f_list.len();
        let lists = [
            ("MiddleFList", self.middle_f_list.len()),
            ("BottomFList", self.bottom_f_list.len()),
            ("Thermocline1List", self.thermocline1_list.len()),
            ("Thermocline2List", self.thermocline2_list.len()),
        ];
        for (name, len) in lists {
            if len != n {
                return Err(SemaError::invalid(format!(
                    "Axiom 1 (StepListLengths) failed: {name} ({len}) must have the length of TopFList ({n})."
                )));
            }
        }
        Ok(())
    }

    /// Axiom 2: ThermoclinesWithinTheStore
    /// For every step, Thermocline1List[i] SHALL be at most Thermocline2List[i], and
    /// Thermocline2List[i] SHALL be at most StoreLayers.
    fn check_axiom_2(&self) -> Result<(), SemaError> {
        let store_layers = *self.store_layers;
        for (i, (t1, t2)) in self
            .thermocline1_list
            .iter()
            .zip(&self.thermocline2_list)
            .enumerate()
        {
            let (t1, t2) = (**t1, **t2);
            if t1 > t2 || t2 > store_layers {
                return Err(SemaError::invalid(format!(
                    "Axiom 2 (ThermoclinesWithinTheStore) failed: step {i} has Thermocline1 {t1}, Thermocline2 \
                     {t2}, StoreLayers {store_layers}; Thermocline1 must be at most Thermocline2, at most StoreLayers."
                )));
            }
        }
        Ok(())
    }

    /// Axiom 3: EmptyBelowFull
    /// EmptyStoreWh SHALL be less than FullStoreWh.
    fn check_axiom_3(&self) -> Result<(), SemaError> {
        if self.empty_store_wh >= self.full_store_wh {
            return Err(SemaError::invalid(format!(
                "Axiom 3 (EmptyBelowFull) failed: EmptyStoreWh ({}) must be less than FullStoreWh ({}).",
                self.empty_store_wh, self.full_store_wh
            )));
        }
        Ok(())
    }

    /// This word at its latest version: itself.
    pub fn to_latest(&self) -> Result<Self, SemaError> {
        Ok(self.clone())
    }
}

impl SemaType for FloTankStorePath {
    const TYPE_NAME: &'static str = "flo.tank.store.path";
    const VERSION: Option<&'static str> = Some("000");
    const FIELD_NAMES: &'static [&'static str] = &[
        "TypeName",
        "Version",
        "StoreLayers",
        "TopFList",
        "MiddleFList",
        "BottomFList",
        "Thermocline1List",
        "Thermocline2List",
        "EmptyStoreWh",
        "FullStoreWh",
    ];

    fn validate(&self) -> Result<(), SemaError> {
        self.check_axiom_1()?;
        self.check_axiom_2()?;
        self.check_axiom_3()?;
        Ok(())
    }
}

impl FloTankStorePath {
    /// The field names as the Python runtime spells them.
    pub const FIELD_SNAKE_NAMES: &'static [&'static str] = &[
        "type_name",
        "version",
        "store_layers",
        "top_f_list",
        "middle_f_list",
        "bottom_f_list",
        "thermocline1_list",
        "thermocline2_list",
        "empty_store_wh",
        "full_store_wh",
    ];
}
