//! Decode any word of this snapshot by its `TypeName` and `Version`.

use serde_json::{Map, Value};

use super::base::{pascal_to_snake, recursively_pascal, SemaError, SemaType};
use super::types::flo_optimal_path::FloOptimalPath;
use super::types::flo_params::FloParams;
use super::types::flo_path_penalties_bruce::FloPathPenaltiesBruce;
use super::types::flo_recommendation::FloRecommendation;
use super::types::flo_rerun_request::FloRerunRequest;
use super::types::flo_tank_store_path::FloTankStorePath;
use super::types::flo_tuning_alice::FloTuningAlice;
use super::types::flo_tuning_bruce::FloTuningBruce;
use super::types::old_versions::flo_params_001::FloParams001;
use super::types::old_versions::flo_params_002::FloParams002;
use super::types::old_versions::flo_params_003::FloParams003;
use super::types::old_versions::flo_params_004::FloParams004;
use super::types::old_versions::flo_rerun_request_000::FloRerunRequest000;
use super::types::old_versions::flo_rerun_request_001::FloRerunRequest001;
use super::types::old_versions::flo_rerun_request_002::FloRerunRequest002;
use super::types::old_versions::flo_tuning_bruce_001::FloTuningBruce001;
use super::types::old_versions::flo_tuning_bruce_002::FloTuningBruce002;
use super::types::price_quantity_unitless::PriceQuantityUnitless;

/// A decoded word: one variant per type version in the snapshot.
#[derive(Clone, Debug, PartialEq)]
pub enum SemaWord {
    FloOptimalPath(Box<FloOptimalPath>),
    FloParams001(Box<FloParams001>),
    FloParams002(Box<FloParams002>),
    FloParams003(Box<FloParams003>),
    FloParams004(Box<FloParams004>),
    FloParams(Box<FloParams>),
    FloPathPenaltiesBruce(Box<FloPathPenaltiesBruce>),
    FloRecommendation(Box<FloRecommendation>),
    FloRerunRequest000(Box<FloRerunRequest000>),
    FloRerunRequest001(Box<FloRerunRequest001>),
    FloRerunRequest002(Box<FloRerunRequest002>),
    FloRerunRequest(Box<FloRerunRequest>),
    FloTankStorePath(Box<FloTankStorePath>),
    FloTuningAlice(Box<FloTuningAlice>),
    FloTuningBruce001(Box<FloTuningBruce001>),
    FloTuningBruce002(Box<FloTuningBruce002>),
    FloTuningBruce(Box<FloTuningBruce>),
    PriceQuantityUnitless(Box<PriceQuantityUnitless>),
}

impl SemaWord {
    pub fn type_name(&self) -> &'static str {
        match self {
            SemaWord::FloOptimalPath(_) => FloOptimalPath::TYPE_NAME,
            SemaWord::FloParams001(_) => FloParams001::TYPE_NAME,
            SemaWord::FloParams002(_) => FloParams002::TYPE_NAME,
            SemaWord::FloParams003(_) => FloParams003::TYPE_NAME,
            SemaWord::FloParams004(_) => FloParams004::TYPE_NAME,
            SemaWord::FloParams(_) => FloParams::TYPE_NAME,
            SemaWord::FloPathPenaltiesBruce(_) => FloPathPenaltiesBruce::TYPE_NAME,
            SemaWord::FloRecommendation(_) => FloRecommendation::TYPE_NAME,
            SemaWord::FloRerunRequest000(_) => FloRerunRequest000::TYPE_NAME,
            SemaWord::FloRerunRequest001(_) => FloRerunRequest001::TYPE_NAME,
            SemaWord::FloRerunRequest002(_) => FloRerunRequest002::TYPE_NAME,
            SemaWord::FloRerunRequest(_) => FloRerunRequest::TYPE_NAME,
            SemaWord::FloTankStorePath(_) => FloTankStorePath::TYPE_NAME,
            SemaWord::FloTuningAlice(_) => FloTuningAlice::TYPE_NAME,
            SemaWord::FloTuningBruce001(_) => FloTuningBruce001::TYPE_NAME,
            SemaWord::FloTuningBruce002(_) => FloTuningBruce002::TYPE_NAME,
            SemaWord::FloTuningBruce(_) => FloTuningBruce::TYPE_NAME,
            SemaWord::PriceQuantityUnitless(_) => PriceQuantityUnitless::TYPE_NAME,
        }
    }

    pub fn version(&self) -> Option<&'static str> {
        match self {
            SemaWord::FloOptimalPath(_) => FloOptimalPath::VERSION,
            SemaWord::FloParams001(_) => FloParams001::VERSION,
            SemaWord::FloParams002(_) => FloParams002::VERSION,
            SemaWord::FloParams003(_) => FloParams003::VERSION,
            SemaWord::FloParams004(_) => FloParams004::VERSION,
            SemaWord::FloParams(_) => FloParams::VERSION,
            SemaWord::FloPathPenaltiesBruce(_) => FloPathPenaltiesBruce::VERSION,
            SemaWord::FloRecommendation(_) => FloRecommendation::VERSION,
            SemaWord::FloRerunRequest000(_) => FloRerunRequest000::VERSION,
            SemaWord::FloRerunRequest001(_) => FloRerunRequest001::VERSION,
            SemaWord::FloRerunRequest002(_) => FloRerunRequest002::VERSION,
            SemaWord::FloRerunRequest(_) => FloRerunRequest::VERSION,
            SemaWord::FloTankStorePath(_) => FloTankStorePath::VERSION,
            SemaWord::FloTuningAlice(_) => FloTuningAlice::VERSION,
            SemaWord::FloTuningBruce001(_) => FloTuningBruce001::VERSION,
            SemaWord::FloTuningBruce002(_) => FloTuningBruce002::VERSION,
            SemaWord::FloTuningBruce(_) => FloTuningBruce::VERSION,
            SemaWord::PriceQuantityUnitless(_) => PriceQuantityUnitless::VERSION,
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        match self {
            SemaWord::FloOptimalPath(word) => word.to_bytes(),
            SemaWord::FloParams001(word) => word.to_bytes(),
            SemaWord::FloParams002(word) => word.to_bytes(),
            SemaWord::FloParams003(word) => word.to_bytes(),
            SemaWord::FloParams004(word) => word.to_bytes(),
            SemaWord::FloParams(word) => word.to_bytes(),
            SemaWord::FloPathPenaltiesBruce(word) => word.to_bytes(),
            SemaWord::FloRecommendation(word) => word.to_bytes(),
            SemaWord::FloRerunRequest000(word) => word.to_bytes(),
            SemaWord::FloRerunRequest001(word) => word.to_bytes(),
            SemaWord::FloRerunRequest002(word) => word.to_bytes(),
            SemaWord::FloRerunRequest(word) => word.to_bytes(),
            SemaWord::FloTankStorePath(word) => word.to_bytes(),
            SemaWord::FloTuningAlice(word) => word.to_bytes(),
            SemaWord::FloTuningBruce001(word) => word.to_bytes(),
            SemaWord::FloTuningBruce002(word) => word.to_bytes(),
            SemaWord::FloTuningBruce(word) => word.to_bytes(),
            SemaWord::PriceQuantityUnitless(word) => word.to_bytes(),
        }
    }

    pub fn to_dict(&self) -> Map<String, Value> {
        match self {
            SemaWord::FloOptimalPath(word) => word.to_dict(),
            SemaWord::FloParams001(word) => word.to_dict(),
            SemaWord::FloParams002(word) => word.to_dict(),
            SemaWord::FloParams003(word) => word.to_dict(),
            SemaWord::FloParams004(word) => word.to_dict(),
            SemaWord::FloParams(word) => word.to_dict(),
            SemaWord::FloPathPenaltiesBruce(word) => word.to_dict(),
            SemaWord::FloRecommendation(word) => word.to_dict(),
            SemaWord::FloRerunRequest000(word) => word.to_dict(),
            SemaWord::FloRerunRequest001(word) => word.to_dict(),
            SemaWord::FloRerunRequest002(word) => word.to_dict(),
            SemaWord::FloRerunRequest(word) => word.to_dict(),
            SemaWord::FloTankStorePath(word) => word.to_dict(),
            SemaWord::FloTuningAlice(word) => word.to_dict(),
            SemaWord::FloTuningBruce001(word) => word.to_dict(),
            SemaWord::FloTuningBruce002(word) => word.to_dict(),
            SemaWord::FloTuningBruce(word) => word.to_dict(),
            SemaWord::PriceQuantityUnitless(word) => word.to_dict(),
        }
    }

    /// This word upgraded to its type's latest version in the snapshot.
    pub fn to_latest(self) -> Result<SemaWord, SemaError> {
        match self {
            SemaWord::FloOptimalPath(word) => Ok(SemaWord::FloOptimalPath(word)),
            SemaWord::FloParams001(word) => Ok(word.to_latest()?.into()),
            SemaWord::FloParams002(word) => Ok(word.to_latest()?.into()),
            SemaWord::FloParams003(word) => Ok(word.to_latest()?.into()),
            SemaWord::FloParams004(word) => Ok(word.to_latest()?.into()),
            SemaWord::FloParams(word) => Ok(SemaWord::FloParams(word)),
            SemaWord::FloPathPenaltiesBruce(word) => Ok(SemaWord::FloPathPenaltiesBruce(word)),
            SemaWord::FloRecommendation(word) => Ok(SemaWord::FloRecommendation(word)),
            SemaWord::FloRerunRequest000(word) => Ok(word.to_latest()?.into()),
            SemaWord::FloRerunRequest001(word) => Ok(word.to_latest()?.into()),
            SemaWord::FloRerunRequest002(word) => Ok(word.to_latest()?.into()),
            SemaWord::FloRerunRequest(word) => Ok(SemaWord::FloRerunRequest(word)),
            SemaWord::FloTankStorePath(word) => Ok(SemaWord::FloTankStorePath(word)),
            SemaWord::FloTuningAlice(word) => Ok(SemaWord::FloTuningAlice(word)),
            SemaWord::FloTuningBruce001(word) => Ok(word.to_latest()?.into()),
            SemaWord::FloTuningBruce002(word) => Ok(word.to_latest()?.into()),
            SemaWord::FloTuningBruce(word) => Ok(SemaWord::FloTuningBruce(word)),
            SemaWord::PriceQuantityUnitless(word) => Ok(SemaWord::PriceQuantityUnitless(word)),
        }
    }

    /// The word a dict names, at its own version; `None` when the snapshot has no such
    /// type version.
    fn decode_at(
        type_name: &str,
        version: Option<&str>,
        data: &Value,
    ) -> Option<Result<SemaWord, SemaError>> {
        match (type_name, version) {
            ("flo.optimal.path", Some("000")) => {
                Some(FloOptimalPath::from_dict(data).map(SemaWord::from))
            }
            ("flo.params", Some("001")) => Some(FloParams001::from_dict(data).map(SemaWord::from)),
            ("flo.params", Some("002")) => Some(FloParams002::from_dict(data).map(SemaWord::from)),
            ("flo.params", Some("003")) => Some(FloParams003::from_dict(data).map(SemaWord::from)),
            ("flo.params", Some("004")) => Some(FloParams004::from_dict(data).map(SemaWord::from)),
            ("flo.params", Some("005")) => Some(FloParams::from_dict(data).map(SemaWord::from)),
            ("flo.path.penalties.bruce", Some("002")) => {
                Some(FloPathPenaltiesBruce::from_dict(data).map(SemaWord::from))
            }
            ("flo.recommendation", Some("003")) => {
                Some(FloRecommendation::from_dict(data).map(SemaWord::from))
            }
            ("flo.rerun.request", Some("000")) => {
                Some(FloRerunRequest000::from_dict(data).map(SemaWord::from))
            }
            ("flo.rerun.request", Some("001")) => {
                Some(FloRerunRequest001::from_dict(data).map(SemaWord::from))
            }
            ("flo.rerun.request", Some("002")) => {
                Some(FloRerunRequest002::from_dict(data).map(SemaWord::from))
            }
            ("flo.rerun.request", Some("003")) => {
                Some(FloRerunRequest::from_dict(data).map(SemaWord::from))
            }
            ("flo.tank.store.path", Some("000")) => {
                Some(FloTankStorePath::from_dict(data).map(SemaWord::from))
            }
            ("flo.tuning.alice", Some("000")) => {
                Some(FloTuningAlice::from_dict(data).map(SemaWord::from))
            }
            ("flo.tuning.bruce", Some("001")) => {
                Some(FloTuningBruce001::from_dict(data).map(SemaWord::from))
            }
            ("flo.tuning.bruce", Some("002")) => {
                Some(FloTuningBruce002::from_dict(data).map(SemaWord::from))
            }
            ("flo.tuning.bruce", Some("003")) => {
                Some(FloTuningBruce::from_dict(data).map(SemaWord::from))
            }
            ("price.quantity.unitless", Some("001")) => {
                Some(PriceQuantityUnitless::from_dict(data).map(SemaWord::from))
            }
            _ => None,
        }
    }
}

impl From<FloOptimalPath> for SemaWord {
    fn from(word: FloOptimalPath) -> Self {
        SemaWord::FloOptimalPath(Box::new(word))
    }
}

impl TryFrom<SemaWord> for FloOptimalPath {
    type Error = SemaError;
    fn try_from(word: SemaWord) -> Result<Self, SemaError> {
        match word {
            SemaWord::FloOptimalPath(word) => Ok(*word),
            other => Err(SemaError::invalid(format!(
                "decoded {}, expected FloOptimalPath",
                other.variant_name()
            ))),
        }
    }
}

impl From<FloParams001> for SemaWord {
    fn from(word: FloParams001) -> Self {
        SemaWord::FloParams001(Box::new(word))
    }
}

impl TryFrom<SemaWord> for FloParams001 {
    type Error = SemaError;
    fn try_from(word: SemaWord) -> Result<Self, SemaError> {
        match word {
            SemaWord::FloParams001(word) => Ok(*word),
            other => Err(SemaError::invalid(format!(
                "decoded {}, expected FloParams001",
                other.variant_name()
            ))),
        }
    }
}

impl From<FloParams002> for SemaWord {
    fn from(word: FloParams002) -> Self {
        SemaWord::FloParams002(Box::new(word))
    }
}

impl TryFrom<SemaWord> for FloParams002 {
    type Error = SemaError;
    fn try_from(word: SemaWord) -> Result<Self, SemaError> {
        match word {
            SemaWord::FloParams002(word) => Ok(*word),
            other => Err(SemaError::invalid(format!(
                "decoded {}, expected FloParams002",
                other.variant_name()
            ))),
        }
    }
}

impl From<FloParams003> for SemaWord {
    fn from(word: FloParams003) -> Self {
        SemaWord::FloParams003(Box::new(word))
    }
}

impl TryFrom<SemaWord> for FloParams003 {
    type Error = SemaError;
    fn try_from(word: SemaWord) -> Result<Self, SemaError> {
        match word {
            SemaWord::FloParams003(word) => Ok(*word),
            other => Err(SemaError::invalid(format!(
                "decoded {}, expected FloParams003",
                other.variant_name()
            ))),
        }
    }
}

impl From<FloParams004> for SemaWord {
    fn from(word: FloParams004) -> Self {
        SemaWord::FloParams004(Box::new(word))
    }
}

impl TryFrom<SemaWord> for FloParams004 {
    type Error = SemaError;
    fn try_from(word: SemaWord) -> Result<Self, SemaError> {
        match word {
            SemaWord::FloParams004(word) => Ok(*word),
            other => Err(SemaError::invalid(format!(
                "decoded {}, expected FloParams004",
                other.variant_name()
            ))),
        }
    }
}

impl From<FloParams> for SemaWord {
    fn from(word: FloParams) -> Self {
        SemaWord::FloParams(Box::new(word))
    }
}

impl TryFrom<SemaWord> for FloParams {
    type Error = SemaError;
    fn try_from(word: SemaWord) -> Result<Self, SemaError> {
        match word {
            SemaWord::FloParams(word) => Ok(*word),
            other => Err(SemaError::invalid(format!(
                "decoded {}, expected FloParams",
                other.variant_name()
            ))),
        }
    }
}

impl From<FloPathPenaltiesBruce> for SemaWord {
    fn from(word: FloPathPenaltiesBruce) -> Self {
        SemaWord::FloPathPenaltiesBruce(Box::new(word))
    }
}

impl TryFrom<SemaWord> for FloPathPenaltiesBruce {
    type Error = SemaError;
    fn try_from(word: SemaWord) -> Result<Self, SemaError> {
        match word {
            SemaWord::FloPathPenaltiesBruce(word) => Ok(*word),
            other => Err(SemaError::invalid(format!(
                "decoded {}, expected FloPathPenaltiesBruce",
                other.variant_name()
            ))),
        }
    }
}

impl From<FloRecommendation> for SemaWord {
    fn from(word: FloRecommendation) -> Self {
        SemaWord::FloRecommendation(Box::new(word))
    }
}

impl TryFrom<SemaWord> for FloRecommendation {
    type Error = SemaError;
    fn try_from(word: SemaWord) -> Result<Self, SemaError> {
        match word {
            SemaWord::FloRecommendation(word) => Ok(*word),
            other => Err(SemaError::invalid(format!(
                "decoded {}, expected FloRecommendation",
                other.variant_name()
            ))),
        }
    }
}

impl From<FloRerunRequest000> for SemaWord {
    fn from(word: FloRerunRequest000) -> Self {
        SemaWord::FloRerunRequest000(Box::new(word))
    }
}

impl TryFrom<SemaWord> for FloRerunRequest000 {
    type Error = SemaError;
    fn try_from(word: SemaWord) -> Result<Self, SemaError> {
        match word {
            SemaWord::FloRerunRequest000(word) => Ok(*word),
            other => Err(SemaError::invalid(format!(
                "decoded {}, expected FloRerunRequest000",
                other.variant_name()
            ))),
        }
    }
}

impl From<FloRerunRequest001> for SemaWord {
    fn from(word: FloRerunRequest001) -> Self {
        SemaWord::FloRerunRequest001(Box::new(word))
    }
}

impl TryFrom<SemaWord> for FloRerunRequest001 {
    type Error = SemaError;
    fn try_from(word: SemaWord) -> Result<Self, SemaError> {
        match word {
            SemaWord::FloRerunRequest001(word) => Ok(*word),
            other => Err(SemaError::invalid(format!(
                "decoded {}, expected FloRerunRequest001",
                other.variant_name()
            ))),
        }
    }
}

impl From<FloRerunRequest002> for SemaWord {
    fn from(word: FloRerunRequest002) -> Self {
        SemaWord::FloRerunRequest002(Box::new(word))
    }
}

impl TryFrom<SemaWord> for FloRerunRequest002 {
    type Error = SemaError;
    fn try_from(word: SemaWord) -> Result<Self, SemaError> {
        match word {
            SemaWord::FloRerunRequest002(word) => Ok(*word),
            other => Err(SemaError::invalid(format!(
                "decoded {}, expected FloRerunRequest002",
                other.variant_name()
            ))),
        }
    }
}

impl From<FloRerunRequest> for SemaWord {
    fn from(word: FloRerunRequest) -> Self {
        SemaWord::FloRerunRequest(Box::new(word))
    }
}

impl TryFrom<SemaWord> for FloRerunRequest {
    type Error = SemaError;
    fn try_from(word: SemaWord) -> Result<Self, SemaError> {
        match word {
            SemaWord::FloRerunRequest(word) => Ok(*word),
            other => Err(SemaError::invalid(format!(
                "decoded {}, expected FloRerunRequest",
                other.variant_name()
            ))),
        }
    }
}

impl From<FloTankStorePath> for SemaWord {
    fn from(word: FloTankStorePath) -> Self {
        SemaWord::FloTankStorePath(Box::new(word))
    }
}

impl TryFrom<SemaWord> for FloTankStorePath {
    type Error = SemaError;
    fn try_from(word: SemaWord) -> Result<Self, SemaError> {
        match word {
            SemaWord::FloTankStorePath(word) => Ok(*word),
            other => Err(SemaError::invalid(format!(
                "decoded {}, expected FloTankStorePath",
                other.variant_name()
            ))),
        }
    }
}

impl From<FloTuningAlice> for SemaWord {
    fn from(word: FloTuningAlice) -> Self {
        SemaWord::FloTuningAlice(Box::new(word))
    }
}

impl TryFrom<SemaWord> for FloTuningAlice {
    type Error = SemaError;
    fn try_from(word: SemaWord) -> Result<Self, SemaError> {
        match word {
            SemaWord::FloTuningAlice(word) => Ok(*word),
            other => Err(SemaError::invalid(format!(
                "decoded {}, expected FloTuningAlice",
                other.variant_name()
            ))),
        }
    }
}

impl From<FloTuningBruce001> for SemaWord {
    fn from(word: FloTuningBruce001) -> Self {
        SemaWord::FloTuningBruce001(Box::new(word))
    }
}

impl TryFrom<SemaWord> for FloTuningBruce001 {
    type Error = SemaError;
    fn try_from(word: SemaWord) -> Result<Self, SemaError> {
        match word {
            SemaWord::FloTuningBruce001(word) => Ok(*word),
            other => Err(SemaError::invalid(format!(
                "decoded {}, expected FloTuningBruce001",
                other.variant_name()
            ))),
        }
    }
}

impl From<FloTuningBruce002> for SemaWord {
    fn from(word: FloTuningBruce002) -> Self {
        SemaWord::FloTuningBruce002(Box::new(word))
    }
}

impl TryFrom<SemaWord> for FloTuningBruce002 {
    type Error = SemaError;
    fn try_from(word: SemaWord) -> Result<Self, SemaError> {
        match word {
            SemaWord::FloTuningBruce002(word) => Ok(*word),
            other => Err(SemaError::invalid(format!(
                "decoded {}, expected FloTuningBruce002",
                other.variant_name()
            ))),
        }
    }
}

impl From<FloTuningBruce> for SemaWord {
    fn from(word: FloTuningBruce) -> Self {
        SemaWord::FloTuningBruce(Box::new(word))
    }
}

impl TryFrom<SemaWord> for FloTuningBruce {
    type Error = SemaError;
    fn try_from(word: SemaWord) -> Result<Self, SemaError> {
        match word {
            SemaWord::FloTuningBruce(word) => Ok(*word),
            other => Err(SemaError::invalid(format!(
                "decoded {}, expected FloTuningBruce",
                other.variant_name()
            ))),
        }
    }
}

impl From<PriceQuantityUnitless> for SemaWord {
    fn from(word: PriceQuantityUnitless) -> Self {
        SemaWord::PriceQuantityUnitless(Box::new(word))
    }
}

impl TryFrom<SemaWord> for PriceQuantityUnitless {
    type Error = SemaError;
    fn try_from(word: SemaWord) -> Result<Self, SemaError> {
        match word {
            SemaWord::PriceQuantityUnitless(word) => Ok(*word),
            other => Err(SemaError::invalid(format!(
                "decoded {}, expected PriceQuantityUnitless",
                other.variant_name()
            ))),
        }
    }
}

impl SemaWord {
    fn variant_name(&self) -> &'static str {
        match self {
            SemaWord::FloOptimalPath(_) => "FloOptimalPath",
            SemaWord::FloParams001(_) => "FloParams001",
            SemaWord::FloParams002(_) => "FloParams002",
            SemaWord::FloParams003(_) => "FloParams003",
            SemaWord::FloParams004(_) => "FloParams004",
            SemaWord::FloParams(_) => "FloParams",
            SemaWord::FloPathPenaltiesBruce(_) => "FloPathPenaltiesBruce",
            SemaWord::FloRecommendation(_) => "FloRecommendation",
            SemaWord::FloRerunRequest000(_) => "FloRerunRequest000",
            SemaWord::FloRerunRequest001(_) => "FloRerunRequest001",
            SemaWord::FloRerunRequest002(_) => "FloRerunRequest002",
            SemaWord::FloRerunRequest(_) => "FloRerunRequest",
            SemaWord::FloTankStorePath(_) => "FloTankStorePath",
            SemaWord::FloTuningAlice(_) => "FloTuningAlice",
            SemaWord::FloTuningBruce001(_) => "FloTuningBruce001",
            SemaWord::FloTuningBruce002(_) => "FloTuningBruce002",
            SemaWord::FloTuningBruce(_) => "FloTuningBruce",
            SemaWord::PriceQuantityUnitless(_) => "PriceQuantityUnitless",
        }
    }
}

/// The latest version of each type in the snapshot, by `TypeName`; `None` when the type
/// is not in the snapshot.
pub fn current_version(type_name: &str) -> Option<Option<&'static str>> {
    match type_name {
        "flo.optimal.path" => Some(Some("000")),
        "flo.params" => Some(Some("005")),
        "flo.path.penalties.bruce" => Some(Some("002")),
        "flo.recommendation" => Some(Some("003")),
        "flo.rerun.request" => Some(Some("003")),
        "flo.tank.store.path" => Some(Some("000")),
        "flo.tuning.alice" => Some(Some("000")),
        "flo.tuning.bruce" => Some(Some("003")),
        "price.quantity.unitless" => Some(Some("001")),
        _ => None,
    }
}

/// The latest version's wire and Python field names, by `TypeName`.
fn current_field_names(type_name: &str) -> (&'static [&'static str], &'static [&'static str]) {
    match type_name {
        "flo.optimal.path" => (
            FloOptimalPath::FIELD_NAMES,
            FloOptimalPath::FIELD_SNAKE_NAMES,
        ),
        "flo.params" => (FloParams::FIELD_NAMES, FloParams::FIELD_SNAKE_NAMES),
        "flo.path.penalties.bruce" => (
            FloPathPenaltiesBruce::FIELD_NAMES,
            FloPathPenaltiesBruce::FIELD_SNAKE_NAMES,
        ),
        "flo.recommendation" => (
            FloRecommendation::FIELD_NAMES,
            FloRecommendation::FIELD_SNAKE_NAMES,
        ),
        "flo.rerun.request" => (
            FloRerunRequest::FIELD_NAMES,
            FloRerunRequest::FIELD_SNAKE_NAMES,
        ),
        "flo.tank.store.path" => (
            FloTankStorePath::FIELD_NAMES,
            FloTankStorePath::FIELD_SNAKE_NAMES,
        ),
        "flo.tuning.alice" => (
            FloTuningAlice::FIELD_NAMES,
            FloTuningAlice::FIELD_SNAKE_NAMES,
        ),
        "flo.tuning.bruce" => (
            FloTuningBruce::FIELD_NAMES,
            FloTuningBruce::FIELD_SNAKE_NAMES,
        ),
        "price.quantity.unitless" => (
            PriceQuantityUnitless::FIELD_NAMES,
            PriceQuantityUnitless::FIELD_SNAKE_NAMES,
        ),
        _ => (&[], &[]),
    }
}

/// A best-effort decode of a version this snapshot does not hold. Not a valid word: never
/// use it for control logic.
#[derive(Clone, Debug, PartialEq)]
pub struct DegradedSemaType {
    pub type_name: String,
    pub version: Option<Value>,
    pub raw: Map<String, Value>,
    pub known_fields: Map<String, Value>,
    pub unknown_fields: Map<String, Value>,
}

/// A decode's result: a word, or in degraded mode a best-effort reading.
#[derive(Clone, Debug, PartialEq)]
pub enum Decoded {
    Word(SemaWord),
    Degraded(Box<DegradedSemaType>),
}

/// Strict refuses what the snapshot cannot decode; degraded reads it best-effort.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Strict,
    Degraded,
}

fn type_name_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Decodes the words of this snapshot.
#[derive(Clone, Copy, Debug, Default)]
pub struct SemaCodec;

impl SemaCodec {
    /// The word `data` names: at its own version, or at the latest when `auto_upgrade`.
    pub fn from_dict(
        &self,
        data: &Value,
        mode: Mode,
        auto_upgrade: bool,
    ) -> Result<Decoded, SemaError> {
        let Value::Object(map) = data else {
            return Err(SemaError::invalid("Input must be dict"));
        };
        let Some(type_name_value) = map.get("TypeName") else {
            return Err(SemaError::invalid("Missing TypeName"));
        };
        if !recursively_pascal(data) {
            return Err(SemaError::invalid("Input must be PascalCase"));
        }
        let type_name = type_name_text(type_name_value);
        let version_value = map.get("Version");
        let version = version_value.and_then(Value::as_str);

        let Some(current) = current_version(&type_name).filter(|_| type_name_value.is_string())
        else {
            if mode == Mode::Degraded {
                return Ok(Decoded::Degraded(Box::new(DegradedSemaType {
                    type_name,
                    version: version_value.cloned(),
                    raw: map.clone(),
                    known_fields: Map::new(),
                    unknown_fields: map.clone(),
                })));
            }
            return Err(SemaError::invalid(format!("Unknown type {type_name}")));
        };

        let version_is_string = version_value.is_none_or(Value::is_string);
        if version_is_string && version == current {
            if let Some(word) = SemaWord::decode_at(&type_name, version, data) {
                return word.map(Decoded::Word);
            }
        }
        if version_is_string && version.is_some() {
            if let Some(word) = SemaWord::decode_at(&type_name, version, data) {
                let word = word?;
                return Ok(Decoded::Word(if auto_upgrade {
                    word.to_latest()?
                } else {
                    word
                }));
            }
        }

        if mode == Mode::Strict {
            let shown = version_value.map_or("None".to_string(), type_name_text);
            return Err(SemaError::invalid(format!(
                "Unsupported version {shown} for {type_name}"
            )));
        }

        let (wire_names, snake_names) = current_field_names(&type_name);
        let valid = |key: &str| wire_names.contains(&key) || snake_names.contains(&key);
        let mut known_fields = Map::new();
        let mut unknown_fields = Map::new();
        for (key, value) in map {
            if valid(key) || valid(&pascal_to_snake(key)) {
                known_fields.insert(key.clone(), value.clone());
            } else {
                unknown_fields.insert(key.clone(), value.clone());
            }
        }
        Ok(Decoded::Degraded(Box::new(DegradedSemaType {
            type_name,
            version: version_value.cloned(),
            raw: map.clone(),
            known_fields,
            unknown_fields,
        })))
    }

    /// `from_dict` in strict mode, narrowed to the word `T`.
    pub fn from_dict_as<T>(&self, data: &Value, auto_upgrade: bool) -> Result<T, SemaError>
    where
        T: TryFrom<SemaWord, Error = SemaError>,
    {
        match self.from_dict(data, Mode::Strict, auto_upgrade)? {
            Decoded::Word(word) => T::try_from(word),
            Decoded::Degraded(_) => unreachable!("strict mode never degrades"),
        }
    }

    /// The word in `data`, upgraded to its latest version.
    pub fn from_bytes(&self, data: &[u8], mode: Mode) -> Result<Decoded, SemaError> {
        let value: Value = serde_json::from_slice(data)
            .map_err(|e| SemaError::invalid(format!("Invalid JSON: {e}")))?;
        self.from_dict(&value, mode, true)
    }

    pub fn to_bytes<T: SemaType>(&self, msg: &T) -> Vec<u8> {
        msg.to_bytes()
    }
}
