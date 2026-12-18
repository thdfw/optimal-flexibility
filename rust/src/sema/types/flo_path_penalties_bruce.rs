//! Sema: https://schemas.electricity.works/types/flo.path.penalties.bruce/002

use serde::{Deserialize, Serialize};

use super::super::base::float_repr;
use super::super::base::{sema_literal, SemaError, SemaType};
use serde_json::Map;
use serde_json::Value;

sema_literal!(FloPathPenaltiesBruceTypeName, "flo.path.penalties.bruce");
sema_literal!(FloPathPenaltiesBruceVersion, "002");

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FloPathPenaltiesBruce {
    #[serde(rename = "TypeName", default)]
    pub type_name: FloPathPenaltiesBruceTypeName,
    #[serde(rename = "Version", default)]
    pub version: FloPathPenaltiesBruceVersion,
    #[serde(rename = "RswtPenaltyUsdList")]
    pub rswt_penalty_usd_list: Vec<f64>,
    #[serde(rename = "StabilityPenaltyUsdList")]
    pub stability_penalty_usd_list: Vec<f64>,
    #[serde(rename = "ShortCyclePenaltyUsdList")]
    pub short_cycle_penalty_usd_list: Vec<f64>,
    #[serde(rename = "TerminalCostUsd")]
    pub terminal_cost_usd: f64,
    #[serde(rename = "TerminalCostEmptyStoreUsd")]
    pub terminal_cost_empty_store_usd: f64,
    #[serde(rename = "PathCostUsd")]
    pub path_cost_usd: f64,
    #[serde(rename = "Experimental")]
    pub experimental: Map<String, Value>,
}

impl FloPathPenaltiesBruce {
    /// Axiom 1: PenaltyListLengths
    /// RswtPenaltyUsdList, StabilityPenaltyUsdList and ShortCyclePenaltyUsdList SHALL have the
    /// same length.
    fn check_axiom_1(&self) -> Result<(), SemaError> {
        let n = self.rswt_penalty_usd_list.len();
        if self.stability_penalty_usd_list.len() != n
            || self.short_cycle_penalty_usd_list.len() != n
        {
            return Err(SemaError::invalid(format!(
                "Axiom 1 (PenaltyListLengths) failed: RswtPenaltyUsdList ({n}), StabilityPenaltyUsdList ({}) \
                 and ShortCyclePenaltyUsdList ({}) must have the same length.",
                self.stability_penalty_usd_list.len(),
                self.short_cycle_penalty_usd_list.len()
            )));
        }
        Ok(())
    }

    /// Axiom 2: TerminalCostBound
    /// TerminalCostUsd SHALL be at most TerminalCostEmptyStoreUsd.
    fn check_axiom_2(&self) -> Result<(), SemaError> {
        if self.terminal_cost_usd > self.terminal_cost_empty_store_usd {
            return Err(SemaError::invalid(format!(
                "Axiom 2 (TerminalCostBound) failed: TerminalCostUsd ({}) must be at most \
                 TerminalCostEmptyStoreUsd ({}).",
                float_repr(self.terminal_cost_usd),
                float_repr(self.terminal_cost_empty_store_usd)
            )));
        }
        Ok(())
    }

    /// This word at its latest version: itself.
    pub fn to_latest(&self) -> Result<Self, SemaError> {
        Ok(self.clone())
    }
}

impl SemaType for FloPathPenaltiesBruce {
    const TYPE_NAME: &'static str = "flo.path.penalties.bruce";
    const VERSION: Option<&'static str> = Some("002");
    const FIELD_NAMES: &'static [&'static str] = &[
        "TypeName",
        "Version",
        "RswtPenaltyUsdList",
        "StabilityPenaltyUsdList",
        "ShortCyclePenaltyUsdList",
        "TerminalCostUsd",
        "TerminalCostEmptyStoreUsd",
        "PathCostUsd",
        "Experimental",
    ];

    fn validate(&self) -> Result<(), SemaError> {
        self.check_axiom_1()?;
        self.check_axiom_2()?;
        Ok(())
    }
}

impl FloPathPenaltiesBruce {
    /// The field names as the Python runtime spells them.
    pub const FIELD_SNAKE_NAMES: &'static [&'static str] = &[
        "type_name",
        "version",
        "rswt_penalty_usd_list",
        "stability_penalty_usd_list",
        "short_cycle_penalty_usd_list",
        "terminal_cost_usd",
        "terminal_cost_empty_store_usd",
        "path_cost_usd",
        "experimental",
    ];
}
