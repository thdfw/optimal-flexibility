//! Sema: https://schemas.electricity.works/types/flo.recommendation/003

use serde::{Deserialize, Serialize};

use super::super::base::{sema_literal, SemaError, SemaType};
use super::super::enums::market_price_unit::MarketPriceUnit;
use super::super::enums::market_quantity_unit::MarketQuantityUnit;
use super::super::property_format::GitCommit;
use super::super::property_format::LeftRightDot;
use super::super::property_format::NonEmptyString;
use super::super::property_format::UTCMilliseconds;
use super::super::types::flo_optimal_path::FloOptimalPath;
use super::super::types::flo_path_penalties_bruce::FloPathPenaltiesBruce;
use super::super::types::flo_tank_store_path::FloTankStorePath;
use super::super::types::price_quantity_unitless::PriceQuantityUnitless;

sema_literal!(FloRecommendationTypeName, "flo.recommendation");
sema_literal!(FloRecommendationVersion, "003");

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FloRecommendation {
    #[serde(rename = "TypeName", default)]
    pub type_name: FloRecommendationTypeName,
    #[serde(rename = "Version", default)]
    pub version: FloRecommendationVersion,
    #[serde(rename = "BidderAlias")]
    pub bidder_alias: LeftRightDot,
    #[serde(rename = "PqPairs")]
    pub pq_pairs: Vec<PriceQuantityUnitless>,
    #[serde(rename = "PriceUnit")]
    pub price_unit: MarketPriceUnit,
    #[serde(rename = "QuantityUnit")]
    pub quantity_unit: MarketQuantityUnit,
    #[serde(rename = "OptimalPathList")]
    pub optimal_path_list: Vec<FloOptimalPath>,
    #[serde(
        rename = "StoreStateList",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub store_state_list: Option<Vec<FloTankStorePath>>,
    #[serde(
        rename = "PathPenaltiesList",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub path_penalties_list: Option<Vec<FloPathPenaltiesBruce>>,
    #[serde(rename = "FloName")]
    pub flo_name: LeftRightDot,
    #[serde(rename = "FloRepo")]
    pub flo_repo: NonEmptyString,
    #[serde(rename = "FloGitCommit")]
    pub flo_git_commit: GitCommit,
    #[serde(rename = "CreatedMs")]
    pub created_ms: UTCMilliseconds,
}

impl FloRecommendation {
    /// Axiom 1: AtLeastOnePair
    /// PqPairs SHALL have at least one element.
    fn check_axiom_1(&self) -> Result<(), SemaError> {
        if self.pq_pairs.is_empty() {
            return Err(SemaError::invalid(
                "Axiom 1 (AtLeastOnePair) failed: PqPairs must not be empty.",
            ));
        }
        Ok(())
    }

    /// Axiom 2: PathPerPair
    /// OptimalPathList SHALL have the same length as PqPairs.
    fn check_axiom_2(&self) -> Result<(), SemaError> {
        if self.optimal_path_list.len() != self.pq_pairs.len() {
            return Err(SemaError::invalid(format!(
                "Axiom 2 (PathPerPair) failed: OptimalPathList ({}) and PqPairs ({}) must have the same length.",
                self.optimal_path_list.len(),
                self.pq_pairs.len()
            )));
        }
        Ok(())
    }

    /// Axiom 3: FirstStepIsTheBid
    /// For every i, the first element of OptimalPathList[i].HpAvgWList SHALL equal
    /// PqPairs[i].QuantityX1000 expressed in watts: as is when QuantityUnit is AvgkW, times 1000
    /// when it is AvgMW.
    fn check_axiom_3(&self) -> Result<(), SemaError> {
        let to_watts: i128 = if self.quantity_unit.value() == "AvgMW" {
            1000
        } else {
            1
        };
        for (i, (pair, path)) in self
            .pq_pairs
            .iter()
            .zip(&self.optimal_path_list)
            .enumerate()
        {
            let Some(first) = path.hp_avg_w_list.first() else {
                return Err(SemaError::invalid(format!(
                    "Axiom 3 (FirstStepIsTheBid) failed: OptimalPathList[{i}] has no steps."
                )));
            };
            let bid_watts = i128::from(pair.quantity_x1000) * to_watts;
            if i128::from(*first) != bid_watts {
                return Err(SemaError::invalid(format!(
                    "Axiom 3 (FirstStepIsTheBid) failed: OptimalPathList[{i}].HpAvgWList[0] ({first} W) must \
                     equal PqPairs[{i}].QuantityX1000 ({bid_watts} W)."
                )));
            }
        }
        Ok(())
    }

    /// Axiom 4: PairsDescend
    /// a. PriceX1000 SHALL strictly decrease along PqPairs.
    /// b. QuantityX1000 SHALL NOT decrease along PqPairs.
    fn check_axiom_4(&self) -> Result<(), SemaError> {
        for pair in self.pq_pairs.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if b.price_x1000 >= a.price_x1000 {
                return Err(SemaError::invalid(format!(
                    "Axiom 4 (PairsDescend) clause a failed: PriceX1000 must strictly decrease along PqPairs; \
                     got {} then {}.",
                    a.price_x1000, b.price_x1000
                )));
            }
            if b.quantity_x1000 < a.quantity_x1000 {
                return Err(SemaError::invalid(format!(
                    "Axiom 4 (PairsDescend) clause b failed: QuantityX1000 must not decrease along PqPairs; \
                     got {} then {}.",
                    a.quantity_x1000, b.quantity_x1000
                )));
            }
        }
        Ok(())
    }

    /// Axiom 5: PathsStartTogether
    /// Every path's StartUnixS SHALL equal the first path's StartUnixS, the slot start of the
    /// request answered.
    fn check_axiom_5(&self) -> Result<(), SemaError> {
        let Some(first) = self.optimal_path_list.first() else {
            return Ok(());
        };
        let slot_start = *first.start_unix_s;
        for (i, path) in self.optimal_path_list.iter().enumerate().skip(1) {
            if *path.start_unix_s != slot_start {
                return Err(SemaError::invalid(format!(
                    "Axiom 5 (PathsStartTogether) failed: OptimalPathList[{i}].StartUnixS ({}) must equal \
                     OptimalPathList[0].StartUnixS ({slot_start}).",
                    *path.start_unix_s
                )));
            }
        }
        Ok(())
    }

    /// Axiom 6: StoreStatePerPath
    /// When present, StoreStateList SHALL have the same length as OptimalPathList, and each
    /// element's step lists SHALL have the length of the path at the same index.
    fn check_axiom_6(&self) -> Result<(), SemaError> {
        let Some(store_state_list) = &self.store_state_list else {
            return Ok(());
        };
        if store_state_list.len() != self.optimal_path_list.len() {
            return Err(SemaError::invalid(format!(
                "Axiom 6 (StoreStatePerPath) failed: StoreStateList ({}) and OptimalPathList ({}) must have the \
                 same length.",
                store_state_list.len(),
                self.optimal_path_list.len()
            )));
        }
        for (i, (word, path)) in store_state_list
            .iter()
            .zip(&self.optimal_path_list)
            .enumerate()
        {
            let n = path.step_duration_minutes.len();
            if word.top_f_list.len() != n {
                return Err(SemaError::invalid(format!(
                    "Axiom 6 (StoreStatePerPath) failed: StoreStateList[{i}] has {} steps; OptimalPathList[{i}] \
                     has {n}.",
                    word.top_f_list.len()
                )));
            }
        }
        Ok(())
    }

    /// Axiom 7: PenaltiesPerPath
    /// When present, PathPenaltiesList SHALL have the same length as OptimalPathList, and each
    /// element's penalty lists SHALL have the length of the path at the same index.
    fn check_axiom_7(&self) -> Result<(), SemaError> {
        let Some(path_penalties_list) = &self.path_penalties_list else {
            return Ok(());
        };
        if path_penalties_list.len() != self.optimal_path_list.len() {
            return Err(SemaError::invalid(format!(
                "Axiom 7 (PenaltiesPerPath) failed: PathPenaltiesList ({}) and OptimalPathList ({}) must have \
                 the same length.",
                path_penalties_list.len(),
                self.optimal_path_list.len()
            )));
        }
        for (i, (word, path)) in path_penalties_list
            .iter()
            .zip(&self.optimal_path_list)
            .enumerate()
        {
            let n = path.step_duration_minutes.len();
            if word.rswt_penalty_usd_list.len() != n {
                return Err(SemaError::invalid(format!(
                    "Axiom 7 (PenaltiesPerPath) failed: PathPenaltiesList[{i}] has {} steps; \
                     OptimalPathList[{i}] has {n}.",
                    word.rswt_penalty_usd_list.len()
                )));
            }
        }
        Ok(())
    }

    /// This word at its latest version: itself.
    pub fn to_latest(&self) -> Result<Self, SemaError> {
        Ok(self.clone())
    }
}

impl SemaType for FloRecommendation {
    const TYPE_NAME: &'static str = "flo.recommendation";
    const VERSION: Option<&'static str> = Some("003");
    const FIELD_NAMES: &'static [&'static str] = &[
        "TypeName",
        "Version",
        "BidderAlias",
        "PqPairs",
        "PriceUnit",
        "QuantityUnit",
        "OptimalPathList",
        "StoreStateList",
        "PathPenaltiesList",
        "FloName",
        "FloRepo",
        "FloGitCommit",
        "CreatedMs",
    ];

    fn validate(&self) -> Result<(), SemaError> {
        for item in self.pq_pairs.iter() {
            item.validate()?;
        }
        for item in self.optimal_path_list.iter() {
            item.validate()?;
        }
        if let Some(value) = &self.store_state_list {
            for item in value.iter() {
                item.validate()?;
            }
        }
        if let Some(value) = &self.path_penalties_list {
            for item in value.iter() {
                item.validate()?;
            }
        }
        self.check_axiom_1()?;
        self.check_axiom_2()?;
        self.check_axiom_3()?;
        self.check_axiom_4()?;
        self.check_axiom_5()?;
        self.check_axiom_6()?;
        self.check_axiom_7()?;
        Ok(())
    }
}

impl FloRecommendation {
    /// The field names as the Python runtime spells them.
    pub const FIELD_SNAKE_NAMES: &'static [&'static str] = &[
        "type_name",
        "version",
        "bidder_alias",
        "pq_pairs",
        "price_unit",
        "quantity_unit",
        "optimal_path_list",
        "store_state_list",
        "path_penalties_list",
        "flo_name",
        "flo_repo",
        "flo_git_commit",
        "created_ms",
    ];
}
