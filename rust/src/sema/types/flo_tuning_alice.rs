//! Sema: https://schemas.electricity.works/types/flo.tuning.alice/000

use serde::{Deserialize, Serialize};

use super::super::base::{sema_literal, SemaError, SemaType};

sema_literal!(FloTuningAliceTypeName, "flo.tuning.alice");
sema_literal!(FloTuningAliceVersion, "000");

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FloTuningAlice {
    #[serde(rename = "TypeName", default)]
    pub type_name: FloTuningAliceTypeName,
    #[serde(rename = "Version", default)]
    pub version: FloTuningAliceVersion,
}

impl FloTuningAlice {
    /// This word at its latest version: itself.
    pub fn to_latest(&self) -> Result<Self, SemaError> {
        Ok(self.clone())
    }
}

impl SemaType for FloTuningAlice {
    const TYPE_NAME: &'static str = "flo.tuning.alice";
    const VERSION: Option<&'static str> = Some("000");
    const FIELD_NAMES: &'static [&'static str] = &["TypeName", "Version"];

    fn validate(&self) -> Result<(), SemaError> {
        Ok(())
    }
}

impl FloTuningAlice {
    /// The field names as the Python runtime spells them.
    pub const FIELD_SNAKE_NAMES: &'static [&'static str] = &["type_name", "version"];
}
