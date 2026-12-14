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
//! reverse direction ([`to_value`]) uses a small crate-local
//! serializer: the engine's own serializer parses dotted keys
//! into nested paths and drops empty containers, both of which
//! violate the neutral-tree contract (literal keys, lossless
//! round-trip), so serialization stays a wrapper duty (ADR-33
//! duty 4) while deserialization correctness remains the
//! engine's.

use std::any::type_name;
use std::collections::BTreeMap;
use std::fmt;

use serde_core::de::DeserializeOwned;
use serde_core::ser::{
    self, Serialize, SerializeMap, SerializeSeq, SerializeStruct, SerializeStructVariant,
    SerializeTuple, SerializeTupleStruct, SerializeTupleVariant, Serializer,
};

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

    fn serializer_error() -> Self {
        Self {
            message: "value could not be converted to the neutral tree".to_owned(),
        }
    }
}

impl fmt::Display for DeserializeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for DeserializeError {}

impl ser::Error for DeserializeError {
    fn custom<T: fmt::Display>(message: T) -> Self {
        Self {
            message: message.to_string(),
        }
    }
}

/// Converts a plain serde value into the neutral tree.
///
/// The crate-local serializer preserves literal map keys (a
/// quoted `"a.b"` stays one segment, per the neutral contract)
/// and empty containers, both of which the engine serializer
/// would reshape or drop; see the module docs.
pub fn to_value<T>(value: &T) -> Result<Value, DeserializeError>
where
    T: Serialize,
{
    value
        .serialize(NeutralSerializer)
        .map_err(|_| DeserializeError::conversion_error::<T>())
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

/// Serializer to the neutral tree for [`to_value`]. Preserves
/// literal map keys and empty containers; integer kinds beyond
/// `i64` are rejected, never truncated.
struct NeutralSerializer;

struct SeqSerializer {
    items: Vec<Value>,
}

struct MapSerializer {
    entries: BTreeMap<String, Value>,
    pending_key: Option<String>,
}

struct TupleVariantSerializer {
    variant: String,
    items: Vec<Value>,
}

struct StructVariantSerializer {
    variant: String,
    entries: BTreeMap<String, Value>,
}

fn out_of_range() -> DeserializeError {
    DeserializeError::serializer_error()
}

impl Serializer for NeutralSerializer {
    type Ok = Value;
    type Error = DeserializeError;
    type SerializeSeq = SeqSerializer;
    type SerializeTuple = SeqSerializer;
    type SerializeTupleStruct = SeqSerializer;
    type SerializeTupleVariant = TupleVariantSerializer;
    type SerializeMap = MapSerializer;
    type SerializeStruct = MapSerializer;
    type SerializeStructVariant = StructVariantSerializer;

    fn serialize_bool(self, value: bool) -> Result<Value, DeserializeError> {
        Ok(Value::Bool(value))
    }

    fn serialize_i8(self, value: i8) -> Result<Value, DeserializeError> {
        Ok(Value::Int(i64::from(value)))
    }

    fn serialize_i16(self, value: i16) -> Result<Value, DeserializeError> {
        Ok(Value::Int(i64::from(value)))
    }

    fn serialize_i32(self, value: i32) -> Result<Value, DeserializeError> {
        Ok(Value::Int(i64::from(value)))
    }

    fn serialize_i64(self, value: i64) -> Result<Value, DeserializeError> {
        Ok(Value::Int(value))
    }

    fn serialize_i128(self, value: i128) -> Result<Value, DeserializeError> {
        i64::try_from(value)
            .map(Value::Int)
            .map_err(|_| out_of_range())
    }

    fn serialize_u8(self, value: u8) -> Result<Value, DeserializeError> {
        Ok(Value::Int(i64::from(value)))
    }

    fn serialize_u16(self, value: u16) -> Result<Value, DeserializeError> {
        Ok(Value::Int(i64::from(value)))
    }

    fn serialize_u32(self, value: u32) -> Result<Value, DeserializeError> {
        Ok(Value::Int(i64::from(value)))
    }

    fn serialize_u64(self, value: u64) -> Result<Value, DeserializeError> {
        i64::try_from(value)
            .map(Value::Int)
            .map_err(|_| out_of_range())
    }

    fn serialize_u128(self, value: u128) -> Result<Value, DeserializeError> {
        i64::try_from(value)
            .map(Value::Int)
            .map_err(|_| out_of_range())
    }

    fn serialize_f32(self, value: f32) -> Result<Value, DeserializeError> {
        Ok(Value::Float(f64::from(value)))
    }

    fn serialize_f64(self, value: f64) -> Result<Value, DeserializeError> {
        Ok(Value::Float(value))
    }

    fn serialize_char(self, value: char) -> Result<Value, DeserializeError> {
        Ok(Value::String(value.to_string()))
    }

    fn serialize_str(self, value: &str) -> Result<Value, DeserializeError> {
        Ok(Value::String(value.to_owned()))
    }

    fn serialize_bytes(self, value: &[u8]) -> Result<Value, DeserializeError> {
        Ok(Value::Array(
            value
                .iter()
                .map(|byte| Value::Int(i64::from(*byte)))
                .collect(),
        ))
    }

    fn serialize_none(self) -> Result<Value, DeserializeError> {
        Ok(Value::Null)
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<Value, DeserializeError> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<Value, DeserializeError> {
        Ok(Value::Null)
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Result<Value, DeserializeError> {
        Ok(Value::Null)
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        variant: &'static str,
    ) -> Result<Value, DeserializeError> {
        Ok(Value::String(variant.to_owned()))
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<Value, DeserializeError> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _variant_index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<Value, DeserializeError> {
        let payload = value.serialize(NeutralSerializer)?;
        Ok(Value::Table(BTreeMap::from([(
            variant.to_owned(),
            payload,
        )])))
    }

    fn serialize_seq(self, len: Option<usize>) -> Result<SeqSerializer, DeserializeError> {
        Ok(SeqSerializer {
            items: Vec::with_capacity(len.unwrap_or(0)),
        })
    }

    fn serialize_tuple(self, len: usize) -> Result<SeqSerializer, DeserializeError> {
        self.serialize_seq(Some(len))
    }

    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        len: usize,
    ) -> Result<SeqSerializer, DeserializeError> {
        self.serialize_seq(Some(len))
    }

    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<TupleVariantSerializer, DeserializeError> {
        Ok(TupleVariantSerializer {
            variant: variant.to_owned(),
            items: Vec::with_capacity(len),
        })
    }

    fn serialize_map(self, _len: Option<usize>) -> Result<MapSerializer, DeserializeError> {
        Ok(MapSerializer {
            entries: BTreeMap::new(),
            pending_key: None,
        })
    }

    fn serialize_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<MapSerializer, DeserializeError> {
        self.serialize_map(None)
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        variant: &'static str,
        _len: usize,
    ) -> Result<StructVariantSerializer, DeserializeError> {
        Ok(StructVariantSerializer {
            variant: variant.to_owned(),
            entries: BTreeMap::new(),
        })
    }

    fn is_human_readable(&self) -> bool {
        true
    }
}

impl SerializeSeq for SeqSerializer {
    type Ok = Value;
    type Error = DeserializeError;

    fn serialize_element<T: Serialize + ?Sized>(
        &mut self,
        value: &T,
    ) -> Result<(), DeserializeError> {
        self.items.push(value.serialize(NeutralSerializer)?);
        Ok(())
    }

    fn end(self) -> Result<Value, DeserializeError> {
        Ok(Value::Array(self.items))
    }
}

impl SerializeTuple for SeqSerializer {
    type Ok = Value;
    type Error = DeserializeError;

    fn serialize_element<T: Serialize + ?Sized>(
        &mut self,
        value: &T,
    ) -> Result<(), DeserializeError> {
        SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<Value, DeserializeError> {
        Ok(Value::Array(self.items))
    }
}

impl SerializeTupleStruct for SeqSerializer {
    type Ok = Value;
    type Error = DeserializeError;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        value: &T,
    ) -> Result<(), DeserializeError> {
        SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<Value, DeserializeError> {
        Ok(Value::Array(self.items))
    }
}

impl SerializeTupleVariant for TupleVariantSerializer {
    type Ok = Value;
    type Error = DeserializeError;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        value: &T,
    ) -> Result<(), DeserializeError> {
        self.items.push(value.serialize(NeutralSerializer)?);
        Ok(())
    }

    fn end(mut self) -> Result<Value, DeserializeError> {
        Ok(Value::Table(BTreeMap::from([(
            std::mem::take(&mut self.variant),
            Value::Array(std::mem::take(&mut self.items)),
        )])))
    }
}

fn insert_entry(
    entries: &mut BTreeMap<String, Value>,
    pending_key: &mut Option<String>,
    value: Value,
) -> Result<(), DeserializeError> {
    let key = pending_key
        .take()
        .ok_or_else(DeserializeError::serializer_error)?;
    entries.insert(key, value);
    Ok(())
}

impl SerializeMap for MapSerializer {
    type Ok = Value;
    type Error = DeserializeError;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), DeserializeError> {
        self.pending_key = Some(key.serialize(MapKeySerializer)?);
        Ok(())
    }

    fn serialize_value<T: Serialize + ?Sized>(
        &mut self,
        value: &T,
    ) -> Result<(), DeserializeError> {
        let value = value.serialize(NeutralSerializer)?;
        insert_entry(&mut self.entries, &mut self.pending_key, value)
    }

    fn end(self) -> Result<Value, DeserializeError> {
        Ok(Value::Table(self.entries))
    }
}

impl SerializeStruct for MapSerializer {
    type Ok = Value;
    type Error = DeserializeError;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), DeserializeError> {
        let value = value.serialize(NeutralSerializer)?;
        self.entries.insert(key.to_owned(), value);
        Ok(())
    }

    fn end(self) -> Result<Value, DeserializeError> {
        Ok(Value::Table(self.entries))
    }
}

impl SerializeStructVariant for StructVariantSerializer {
    type Ok = Value;
    type Error = DeserializeError;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), DeserializeError> {
        let value = value.serialize(NeutralSerializer)?;
        self.entries.insert(key.to_owned(), value);
        Ok(())
    }

    fn end(mut self) -> Result<Value, DeserializeError> {
        Ok(Value::Table(BTreeMap::from([(
            std::mem::take(&mut self.variant),
            Value::Table(std::mem::take(&mut self.entries)),
        )])))
    }
}

/// Map keys are names, never values: string spellings pass through
/// literally (dots included), integers and booleans use their
/// plain spelling, and everything else is rejected statically.
struct MapKeySerializer;

macro_rules! key_spelling {
    ($name:ident, $ty:ty) => {
        fn $name(self, value: $ty) -> Result<String, DeserializeError> {
            Ok(value.to_string())
        }
    };
}

macro_rules! key_unsupported {
    ($name:ident $(, $arg:ident: $ty:ty)*) => {
        fn $name(self $(, $arg: $ty)*) -> Result<String, DeserializeError> {
            Err(DeserializeError::serializer_error())
        }
    };
}

macro_rules! key_unsupported_compound {
    ($name:ident $(, $arg:ident: $ty:ty)*) => {
        fn $name(self $(, $arg: $ty)*) -> Result<ser::Impossible<String, DeserializeError>, DeserializeError> {
            Err(DeserializeError::serializer_error())
        }
    };
}

impl Serializer for MapKeySerializer {
    type Ok = String;
    type Error = DeserializeError;
    type SerializeSeq = ser::Impossible<String, DeserializeError>;
    type SerializeTuple = ser::Impossible<String, DeserializeError>;
    type SerializeTupleStruct = ser::Impossible<String, DeserializeError>;
    type SerializeTupleVariant = ser::Impossible<String, DeserializeError>;
    type SerializeMap = ser::Impossible<String, DeserializeError>;
    type SerializeStruct = ser::Impossible<String, DeserializeError>;
    type SerializeStructVariant = ser::Impossible<String, DeserializeError>;

    key_spelling!(serialize_bool, bool);
    key_spelling!(serialize_i8, i8);
    key_spelling!(serialize_i16, i16);
    key_spelling!(serialize_i32, i32);
    key_spelling!(serialize_i64, i64);
    key_spelling!(serialize_u8, u8);
    key_spelling!(serialize_u16, u16);
    key_spelling!(serialize_u32, u32);
    key_spelling!(serialize_u64, u64);
    key_spelling!(serialize_char, char);

    fn serialize_f32(self, _value: f32) -> Result<String, DeserializeError> {
        Err(DeserializeError::serializer_error())
    }

    fn serialize_f64(self, _value: f64) -> Result<String, DeserializeError> {
        Err(DeserializeError::serializer_error())
    }

    fn serialize_str(self, value: &str) -> Result<String, DeserializeError> {
        Ok(value.to_owned())
    }

    fn serialize_bytes(self, _value: &[u8]) -> Result<String, DeserializeError> {
        Err(DeserializeError::serializer_error())
    }

    fn serialize_none(self) -> Result<String, DeserializeError> {
        Err(DeserializeError::serializer_error())
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<String, DeserializeError> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<String, DeserializeError> {
        Err(DeserializeError::serializer_error())
    }

    key_unsupported!(serialize_unit_struct, _name: &'static str);
    key_unsupported!(
        serialize_unit_variant,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str
    );

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _value: &T,
    ) -> Result<String, DeserializeError> {
        Err(DeserializeError::serializer_error())
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        _value: &T,
    ) -> Result<String, DeserializeError> {
        Err(DeserializeError::serializer_error())
    }

    key_unsupported_compound!(serialize_seq, _len: Option<usize>);
    key_unsupported_compound!(serialize_tuple, _len: usize);
    key_unsupported_compound!(serialize_tuple_struct, _name: &'static str, _len: usize);
    key_unsupported_compound!(
        serialize_tuple_variant,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        _len: usize
    );
    key_unsupported_compound!(serialize_map, _len: Option<usize>);
    key_unsupported_compound!(serialize_struct, _name: &'static str, _len: usize);
    key_unsupported_compound!(
        serialize_struct_variant,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        _len: usize
    );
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
        // A `u64` field reaches the checked narrowing in the
        // serializer (`serialize_u64` stores the full value), so
        // this fails if the narrowing ever degrades to truncation.
        let too_big = i64::MAX as u64 + 1;
        let error = to_value(&too_big).expect_err("u64 beyond i64::MAX");
        assert!(
            !error.to_string().contains(&too_big.to_string()),
            "error leaked the value: {error}"
        );
        assert_eq!(
            to_value(&(i64::MAX as u64)).expect("i64::MAX as u64 fits"),
            Value::Int(i64::MAX)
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
