//! Sema: https://schemas.electricity.works/enums/market.price.unit/000

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::super::base::SemaError;

#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum MarketPriceUnit {
    #[default]
    USDPerMWh,
}

impl MarketPriceUnit {
    pub const ENUM_NAME: &'static str = "market.price.unit";
    pub const ENUM_VERSION: Option<&'static str> = Some("000");
    pub const VALUES: &'static [&'static str] = &["USDPerMWh"];

    pub fn value(self) -> &'static str {
        match self {
            MarketPriceUnit::USDPerMWh => "USDPerMWh",
        }
    }

    /// The member with this value; a value this version does not know decodes to the
    /// default, when the enum has one.
    pub fn from_value(value: &str) -> Result<Self, SemaError> {
        match value {
            "USDPerMWh" => Ok(MarketPriceUnit::USDPerMWh),
            _ => Ok(MarketPriceUnit::USDPerMWh),
        }
    }
}

impl fmt::Display for MarketPriceUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.value())
    }
}

impl Serialize for MarketPriceUnit {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.value())
    }
}

impl<'de> Deserialize<'de> for MarketPriceUnit {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        MarketPriceUnit::from_value(&value).map_err(serde::de::Error::custom)
    }
}
