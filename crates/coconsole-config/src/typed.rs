//! Typed extraction over the neutral tree (07.02, #103), built on
//! the ADR-33 approved engine construction instead of a hand-rolled
//! serde bridge: `config` 0.15.27 owns deserialization correctness
//! (ADR-33 rationale), this module owns the wrapper duties that
//! touch the neutral tree — stamped conversion of each document
//! value (duty 1 shape), uniform `try_deserialize` retrieval
//! (duty 7), and diagnostics rebuilt redacted from path, expected
//! type, and origin with engine error text discarded (duty 3).
//!
//! A consumer declares a plain serializable struct (07.03) and
//! derives serde's `Serialize`/`Deserialize` on it as usual. The
//! strict unknown-field mode is the consumer's own
//! `#[serde(deny_unknown_fields)]` declaration, which the engine
//! deserializer honors; by default unknown fields are ignored,
//! and extraction never mutates the [`SourceDocument`], so the
//! preserved document keeps them for the store substages
//! (07.16/07.17). Compiled defaults interact the serde way: a
//! container `#[serde(default)]` fills missing fields from the
//! struct's `Default` impl (the one the 07.03 derive generates
//! from `#[config(default = ...)]`), and `Option` fields are
//! absent-as-`None`.
//!
//! Retrieval is root-uniform (duty 7): rebuilt errors name the
//! retrieval root and the expected type, never a value. The
//! struct-to-tree direction reuses the engine's own serializer
//! (`Config::try_from`) and converts its cache back to the
//! neutral tree.

use std::any::type_name;
use std::collections::BTreeMap;
use std::fmt;

use serde_core::de::DeserializeOwned;
use serde_core::ser::Serialize;

use crate::source::{SourceDocument, Value};

/// A typed-extraction failure, rebuilt redacted (ADR-33 duty 3):
/// it names the retrieval root, the expected type, and the leaf
/// origin when there is one — never the offending value and never
/// upstream engine text.
///
/// `Display` is implemented manually, with this note as its
/// recorded reason (`references/coding-standard.md` §5): the
/// optional origin suffix must render only when present, and
/// keeping the single format site here makes this module the one
/// place an auditor reads to verify duty-3 redaction.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeserializeError {
    message: String,
}

impl DeserializeError {
    fn type_error<T>(origin: Option<String>) -> Self {
        let where_from = origin.map_or_else(String::new, |origin| format!(" (from {origin})"));
        Self {
            message: format!(
                "configuration value at '<root>' is not a {}{where_from}",
                type_name::<T>()
            ),
        }
    }

    fn conversion_error<T>() -> Self {
        Self {
            message: format!(
                "value of type {} could not be converted to the neutral tree",
                type_name::<T>()
            ),
        }
    }
}

impl fmt::Display for DeserializeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for DeserializeError {}

/// Converts a plain serde value into the neutral tree, through
/// the engine's own serializer (`Config::try_from`).
pub fn to_value<T>(value: &T) -> Result<Value, DeserializeError>
where
    T: Serialize,
{
    let built =
        config::Config::try_from(value).map_err(|_| DeserializeError::conversion_error::<T>())?;
    neutral_from_engine(&built.cache).ok_or_else(|| DeserializeError::conversion_error::<T>())
}

/// Extracts a plain serde value from a neutral value, through
/// the engine's uniform typed retrieval (ADR-33 duty 7).
pub fn from_value<T>(value: Value) -> Result<T, DeserializeError>
where
    T: DeserializeOwned,
{
    engine_from_neutral(&value, None)
        .try_deserialize::<T>()
        .map_err(|_| DeserializeError::type_error::<T>(None))
}

/// Extracts a typed config struct from a loaded source document.
///
/// The document is borrowed and left untouched, unknown fields and
/// all: the preserved document is the store's editing surface
/// (07.16/07.17), and extraction is only a typed view over it.
/// Each converted value is stamped with the document's origin
/// (duty 1 shape), which the rebuilt diagnostic may name.
pub fn from_document<T>(document: &SourceDocument) -> Result<T, DeserializeError>
where
    T: DeserializeOwned,
{
    let origin = document.origin().to_string();
    let root = engine_from_neutral(&Value::Table(document.root().clone()), Some(&origin));
    root.try_deserialize::<T>()
        .map_err(|_| DeserializeError::type_error::<T>(Some(origin)))
}

/// Converts a neutral value to an engine value stamped with
/// `origin` when given. Keys stay as written: retrieval runs
/// directly on the converted value, so no engine path grammar
/// ever parses them (canonicalization is the merge layer's duty
/// in 07.11, not extraction's).
fn engine_from_neutral(value: &Value, origin: Option<&String>) -> config::Value {
    let kind = match value {
        Value::Null => config::ValueKind::Nil,
        Value::Bool(flag) => config::ValueKind::Boolean(*flag),
        Value::Int(number) => config::ValueKind::I64(*number),
        Value::Float(number) => config::ValueKind::Float(*number),
        Value::String(text) => config::ValueKind::String(text.clone()),
        Value::Array(items) => config::ValueKind::Array(
            items
                .iter()
                .map(|item| engine_from_neutral(item, origin))
                .collect(),
        ),
        Value::Table(table) => config::ValueKind::Table(
            table
                .iter()
                .map(|(key, item)| (key.clone(), engine_from_neutral(item, origin)))
                .collect(),
        ),
    };
    config::Value::new(origin, kind)
}

/// Converts an engine value back to the neutral tree. `None` for
/// integer kinds the neutral `i64` cannot hold exactly (reachable
/// only from engine-serialized `u128`/`i128` extremes); the caller
/// rejects the conversion rather than corrupting the value.
fn neutral_from_engine(value: &config::Value) -> Option<Value> {
    let converted = match &value.kind {
        config::ValueKind::Nil => Value::Null,
        config::ValueKind::Boolean(flag) => Value::Bool(*flag),
        config::ValueKind::I64(number) => Value::Int(*number),
        config::ValueKind::I128(number) => Value::Int(i64::try_from(*number).ok()?),
        config::ValueKind::U64(number) => Value::Int(i64::try_from(*number).ok()?),
        config::ValueKind::U128(number) => Value::Int(i64::try_from(*number).ok()?),
        config::ValueKind::Float(number) => Value::Float(*number),
        config::ValueKind::String(text) => Value::String(text.clone()),
        config::ValueKind::Array(items) => Value::Array(
            items
                .iter()
                .map(neutral_from_engine)
                .collect::<Option<_>>()?,
        ),
        config::ValueKind::Table(table) => Value::Table(
            table
                .iter()
                .map(|(key, item)| Some((key.clone(), neutral_from_engine(item)?)))
                .collect::<Option<BTreeMap<_, _>>>()?,
        ),
    };
    Some(converted)
}

#[cfg(test)]
mod tests {
    use super::{DeserializeError, from_value, to_value};
    use crate::source::Value;

    #[test]
    fn integer_overflow_error_names_expected_type_without_digits() {
        let error = from_value::<u16>(Value::Int(70_000)).expect_err("u16 overflow");
        let shown = error.to_string();
        assert!(shown.contains("u16"), "error was: {shown}");
        assert!(!shown.contains("70000"), "error leaked digits: {shown}");
    }

    #[test]
    fn serialize_side_integer_beyond_i64_is_rejected_not_truncated() {
        let error = to_value(&u128::MAX).expect_err("u128 max exceeds the neutral i64");
        assert!(
            !error
                .to_string()
                .contains("340282366920938463463374607431768211455"),
            "error leaked the value: {error}"
        );
    }

    #[test]
    fn deserialize_error_is_a_std_error_without_a_value_source() {
        fn assert_error<T: std::error::Error>() {}
        assert_error::<DeserializeError>();
        let error = from_value::<u16>(Value::String("secret".to_owned())).expect_err("type");
        assert!(std::error::Error::source(&error).is_none());
        assert!(
            !format!("{error:?}").contains("secret"),
            "error was: {error:?}"
        );
    }
}
