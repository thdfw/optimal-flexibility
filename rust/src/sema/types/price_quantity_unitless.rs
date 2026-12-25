//! Sema: https://schemas.electricity.works/types/price.quantity.unitless/001

use serde::{Deserialize, Serialize};

use super::super::base::{sema_literal, SemaError, SemaType};

sema_literal!(PriceQuantityUnitlessTypeName, "price.quantity.unitless");
sema_literal!(PriceQuantityUnitlessVersion, "001");

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PriceQuantityUnitless {
    #[serde(rename = "TypeName", default)]
    pub type_name: PriceQuantityUnitlessTypeName,
    #[serde(rename = "Version", default)]
    pub version: PriceQuantityUnitlessVersion,
    #[serde(rename = "PriceX1000")]
    pub price_x1000: i64,
    #[serde(rename = "QuantityX1000")]
    pub quantity_x1000: i64,
}

impl PriceQuantityUnitless {
    /// This word at its latest version: itself.
    pub fn to_latest(&self) -> Result<Self, SemaError> {
        Ok(self.clone())
    }
}

impl SemaType for PriceQuantityUnitless {
    const TYPE_NAME: &'static str = "price.quantity.unitless";
    const VERSION: Option<&'static str> = Some("001");
    const FIELD_NAMES: &'static [&'static str] =
        &["TypeName", "Version", "PriceX1000", "QuantityX1000"];

    fn validate(&self) -> Result<(), SemaError> {
        Ok(())
    }
}

impl PriceQuantityUnitless {
    /// The field names as the Python runtime spells them.
    pub const FIELD_SNAKE_NAMES: &'static [&'static str] =
        &["type_name", "version", "price_x1000", "quantity_x1000"];
}
