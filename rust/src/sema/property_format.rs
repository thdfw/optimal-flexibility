//! Property formats: each a newtype over its JSON primitive that validates on decode.

#[allow(unused_imports)]
use std::fmt;
#[allow(unused_imports)]
use std::ops::Deref;

use super::base::SemaError;

/// A format over a JSON integer, validated by `$check`.
#[allow(unused_macros)]
macro_rules! int_format {
    ($name:ident, $check:ident) => {
        #[derive(
            Clone,
            Copy,
            Debug,
            PartialEq,
            Eq,
            Hash,
            PartialOrd,
            Ord,
            serde::Serialize,
            serde::Deserialize,
        )]
        #[serde(try_from = "i64", into = "i64")]
        pub struct $name(i64);

        impl $name {
            pub fn new(value: i64) -> Result<Self, SemaError> {
                $check(value).map($name)
            }

            pub fn get(self) -> i64 {
                self.0
            }
        }

        impl TryFrom<i64> for $name {
            type Error = SemaError;
            fn try_from(value: i64) -> Result<Self, SemaError> {
                $name::new(value)
            }
        }

        impl From<$name> for i64 {
            fn from(value: $name) -> i64 {
                value.0
            }
        }

        impl Deref for $name {
            type Target = i64;
            fn deref(&self) -> &i64 {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }
    };
}

/// A format over a JSON string, validated by `$check`.
#[allow(unused_macros)]
macro_rules! str_format {
    ($name:ident, $check:ident) => {
        #[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl $name {
            pub fn new(value: impl Into<String>) -> Result<Self, SemaError> {
                $check(value.into()).map($name)
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = SemaError;
            fn try_from(value: String) -> Result<Self, SemaError> {
                $name::new(value)
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> String {
                value.0
            }
        }

        impl Deref for $name {
            type Target = str;
            fn deref(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }
    };
}

// The support below serves whichever formats a snapshot holds; a snapshot without the
// formats that use one leaves it unused.

/// Unix seconds of 2000-01-01 and 3000-01-01, UTC.
#[allow(dead_code)]
const JAN_1_2000_S: i64 = 946_684_800;
#[allow(dead_code)]
const JAN_1_3000_S: i64 = 32_503_680_000;

#[allow(dead_code)]
fn is_lower_hex(c: char) -> bool {
    c.is_ascii_digit() || ('a'..='f').contains(&c)
}

/// `^[0-9a-f]{40}(-dirty)?$`: a 40-character lowercase git hash, optionally suffixed -dirty.
fn is_git_commit(v: String) -> Result<String, SemaError> {
    let hash = v.strip_suffix("-dirty").unwrap_or(&v);
    if hash.chars().count() == 40 && hash.chars().all(is_lower_hex) {
        return Ok(v);
    }
    Err(SemaError::invalid(format!(
        "<{v}>: Fails git.commit format (a 40-character lowercase git hash, optionally suffixed -dirty)."
    )))
}

str_format!(GitCommit, is_git_commit);

/// `^[a-z][a-z0-9]*(\.[a-z0-9]+)*$`: lowercase alphanumeric words joined by dots, the first
/// starting with a letter.
fn is_left_right_dot(v: String) -> Result<String, SemaError> {
    let mut words = v.split('.');
    let first = words.next().unwrap_or("");
    let first_ok = first.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && first
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    let rest_ok = words.all(|w| {
        !w.is_empty()
            && w.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    });
    if first_ok && rest_ok {
        return Ok(v);
    }
    Err(SemaError::invalid(format!(
        "<{v}>: Fails LeftRightDot format."
    )))
}

str_format!(LeftRightDot, is_left_right_dot);

/// At least one character.
fn is_non_empty_string(v: String) -> Result<String, SemaError> {
    if v.is_empty() {
        return Err(SemaError::invalid(
            "String should have at least 1 character",
        ));
    }
    Ok(v)
}

str_format!(NonEmptyString, is_non_empty_string);

/// An integer at least zero.
fn is_non_negative_int(v: i64) -> Result<i64, SemaError> {
    if v < 0 {
        return Err(SemaError::invalid(
            "Input should be greater than or equal to 0",
        ));
    }
    Ok(v)
}

int_format!(NonNegativeInt, is_non_negative_int);

/// An integer above zero.
fn is_positive_int(v: i64) -> Result<i64, SemaError> {
    if v <= 0 {
        return Err(SemaError::invalid(format!("{v} must be positive")));
    }
    Ok(v)
}

int_format!(PositiveInt, is_positive_int);

/// Unix milliseconds from 2000-01-01 to 3000-01-01, UTC.
fn is_utc_milliseconds(v: i64) -> Result<i64, SemaError> {
    if v < JAN_1_2000_S * 1000 {
        return Err(SemaError::invalid(format!("{v} must be after Jan 1 2000")));
    }
    if v > JAN_1_3000_S * 1000 {
        return Err(SemaError::invalid(format!("{v} must be before Jan 1 3000")));
    }
    Ok(v)
}

int_format!(UTCMilliseconds, is_utc_milliseconds);

/// Unix seconds from 2000-01-01 to 3000-01-01, UTC.
fn is_utc_seconds(v: i64) -> Result<i64, SemaError> {
    if v < JAN_1_2000_S {
        return Err(SemaError::invalid(format!(
            "{v}: Fails UTCSeconds format! Must be after Jan 1 2000"
        )));
    }
    if v > JAN_1_3000_S {
        return Err(SemaError::invalid(format!(
            "{v}: Fails UTCSeconds format! Must be before Jan 1 3000"
        )));
    }
    Ok(v)
}

int_format!(UTCSeconds, is_utc_seconds);

/// `^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$`: a lowercase
/// version-4 UUID in canonical text form.
fn is_uuid4_str(v: String) -> Result<String, SemaError> {
    let groups: Vec<&str> = v.split('-').collect();
    let lengths_ok = groups.len() == 5 && groups.iter().map(|g| g.len()).eq([8, 4, 4, 4, 12]);
    let hex_ok = groups.iter().all(|g| g.chars().all(is_lower_hex));
    let version_ok = lengths_ok && groups[2].starts_with('4');
    let variant_ok = lengths_ok && groups[3].starts_with(['8', '9', 'a', 'b']);
    if lengths_ok && hex_ok && version_ok && variant_ok {
        return Ok(v);
    }
    Err(SemaError::invalid(format!(
        "<{v}>: Fails uuid4.str format."
    )))
}

str_format!(UUID4Str, is_uuid4_str);
