//! Sema: https://schemas.electricity.works/enums/gw1.seasonal.storage.mode/000

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::super::base::SemaError;

#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum SeasonalStorageMode {
    #[default]
    AllTanks,
    BufferOnly,
}

impl SeasonalStorageMode {
    pub const ENUM_NAME: &'static str = "gw1.seasonal.storage.mode";
    pub const ENUM_VERSION: Option<&'static str> = Some("000");
    pub const VALUES: &'static [&'static str] = &["AllTanks", "BufferOnly"];

    pub fn value(self) -> &'static str {
        match self {
            SeasonalStorageMode::AllTanks => "AllTanks",
            SeasonalStorageMode::BufferOnly => "BufferOnly",
        }
    }

    /// The member with this value; a value this version does not know decodes to the
    /// default, when the enum has one.
    pub fn from_value(value: &str) -> Result<Self, SemaError> {
        match value {
            "AllTanks" => Ok(SeasonalStorageMode::AllTanks),
            "BufferOnly" => Ok(SeasonalStorageMode::BufferOnly),
            _ => Ok(SeasonalStorageMode::AllTanks),
        }
    }
}

impl fmt::Display for SeasonalStorageMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.value())
    }
}

impl Serialize for SeasonalStorageMode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.value())
    }
}

impl<'de> Deserialize<'de> for SeasonalStorageMode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        SeasonalStorageMode::from_value(&value).map_err(serde::de::Error::custom)
    }
}
