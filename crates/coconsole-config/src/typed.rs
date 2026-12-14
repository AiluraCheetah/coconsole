//! Typed extraction over the neutral tree (07.02, #103).
//!
//! A consumer declares a plain serializable struct (07.03) and
//! derives serde's `Serialize`/`Deserialize` on it as usual; this
//! module is the crate-side bridge that converts between those
//! structs and the format-neutral [`Value`] tree produced by source
//! adapters (07.04), so merge, validation, and provenance layers
//! never see a file format's types.
//!
//! Unknown fields follow the decided split: extraction ignores them
//! by default (forward compatibility), and a consumer opts into
//! strict rejection with serde's own `#[serde(deny_unknown_fields)]`
//! declaration. Extraction borrows the [`SourceDocument`] and never
//! mutates it, so unknown fields stay in the preserved document the
//! store substages (07.16/07.17) edit — loading drops nothing.
//!
//! Failures are [`DeserializeError`]s, redacted by construction like
//! [`ConfigError`](crate::ConfigError): kind words only, never the
//! offending value, so a mistyped `#[secret]`-classified field
//! cannot leak through a diagnostic. Value errors name the field
//! path (`db.port`); missing/unknown/duplicate field errors name the
//! field and, for unknown fields, the expected field list. Compiled
//! defaults interact the serde way: a container `#[serde(default)]`
//! fills missing fields from the struct's `Default` impl — the one
//! the 07.03 derive generates from `#[config(default = ...)]` —
//! while `Option` fields are absent-as-`None` at the type level.

use std::collections::BTreeMap;
use std::fmt;

use serde_core::de::{
    self, Deserialize, DeserializeOwned, Deserializer, EnumAccess, MapAccess, SeqAccess,
    Unexpected, VariantAccess, Visitor,
};
use serde_core::ser::{
    self, Serialize, SerializeMap, SerializeSeq, SerializeStruct, SerializeStructVariant,
    SerializeTuple, SerializeTupleStruct, SerializeTupleVariant, Serializer,
};

use crate::source::{SourceDocument, Value};

/// A typed-extraction failure over the neutral tree, redacted by
/// construction.
///
/// Display is implemented manually, with this note as its recorded
/// reason (`references/coding-standard.md` §5): the optional field
/// path must render only when a value error carries one, and every
/// message is built through the kind-only formatting below, keeping
/// this module the single site an auditor reads to verify that no
/// configuration value reaches a diagnostic.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeserializeError {
    path: Option<String>,
    message: String,
}

impl DeserializeError {
    fn new(message: String) -> Self {
        Self {
            path: None,
            message,
        }
    }

    fn with_message(message: String) -> Self {
        Self::new(message)
    }

    fn with_path(mut self, path: &str) -> Self {
        if self.path.is_none() && !path.is_empty() {
            self.path = Some(path.to_owned());
        }
        self
    }

    /// The field path whose value failed, when the failure is tied
    /// to one value (for example `db.port`). Field-presence errors
    /// carry no path; their message names the field instead.
    pub fn path(&self) -> Option<&str> {
        self.path.as_deref()
    }
}

/// The kind word for an unexpected value, discarding its payload:
/// `integer`, never the digits.
fn kind_word(unexpected: &Unexpected<'_>) -> &'static str {
    match unexpected {
        Unexpected::Bool(_) => "boolean",
        Unexpected::Unsigned(_) | Unexpected::Signed(_) => "integer",
        Unexpected::Float(_) => "floating point",
        Unexpected::Char(_) | Unexpected::Str(_) => "string",
        Unexpected::Bytes(_) => "byte array",
        Unexpected::Unit => "unit",
        Unexpected::Option => "option",
        Unexpected::Seq => "sequence",
        Unexpected::Map => "map",
        Unexpected::Enum => "enum",
        Unexpected::NewtypeStruct => "newtype struct",
        Unexpected::UnitVariant => "unit variant",
        Unexpected::NewtypeVariant => "newtype variant",
        Unexpected::TupleVariant => "tuple variant",
        Unexpected::StructVariant => "struct variant",
        Unexpected::Other(_) => "value",
    }
}

fn join_expected(expected: &[&str]) -> String {
    if expected.is_empty() {
        return "no fields".to_owned();
    }
    expected
        .iter()
        .map(|field| format!("`{field}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

impl de::Error for DeserializeError {
    fn custom<T: fmt::Display>(message: T) -> Self {
        Self::new(message.to_string())
    }

    fn invalid_type(unexpected: Unexpected<'_>, expected: &dyn de::Expected) -> Self {
        Self::new(format!(
            "invalid type: {}, expected {expected}",
            kind_word(&unexpected)
        ))
    }

    fn invalid_value(unexpected: Unexpected<'_>, expected: &dyn de::Expected) -> Self {
        Self::new(format!(
            "invalid value: {}, expected {expected}",
            kind_word(&unexpected)
        ))
    }

    fn invalid_length(length: usize, expected: &dyn de::Expected) -> Self {
        Self::new(format!("invalid length {length}, expected {expected}"))
    }

    fn unknown_variant(_variant: &str, expected: &[&str]) -> Self {
        // The variant text is the document's value for the field —
        // for a secret-classified enum it IS the secret — so only
        // the expected variant names are named, never the received
        // one.
        Self::new(format!(
            "unknown variant, expected {}",
            join_expected(expected)
        ))
    }

    fn unknown_field(field: &str, expected: &[&str]) -> Self {
        Self::new(format!(
            "unknown field `{field}`, expected {}",
            join_expected(expected)
        ))
    }

    fn missing_field(field: &'static str) -> Self {
        Self::new(format!("missing field `{field}`"))
    }

    fn duplicate_field(field: &'static str) -> Self {
        Self::new(format!("duplicate field `{field}`"))
    }
}

impl ser::Error for DeserializeError {
    fn custom<T: fmt::Display>(message: T) -> Self {
        Self::with_message(message.to_string())
    }
}

impl fmt::Display for DeserializeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.path {
            Some(path) if !path.is_empty() => write!(f, "{path}: {}", self.message),
            _ => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for DeserializeError {}

/// Converts a plain serde value into the neutral tree.
pub fn to_value<T>(value: T) -> Result<Value, DeserializeError>
where
    T: Serialize,
{
    value.serialize(ValueSerializer)
}

/// Extracts a plain serde value from the neutral tree.
pub fn from_value<T>(value: Value) -> Result<T, DeserializeError>
where
    T: DeserializeOwned,
{
    T::deserialize(TreeDeserializer {
        value,
        path: String::new(),
    })
}

/// Extracts a typed config struct from a loaded source document.
///
/// The document is borrowed and left untouched, unknown fields and
/// all: the preserved document is the store's editing surface
/// (07.16/07.17), and extraction is only a typed view over it.
pub fn from_document<T>(document: &SourceDocument) -> Result<T, DeserializeError>
where
    T: DeserializeOwned,
{
    from_value(Value::Table(document.root().clone()))
}

fn kind_of(value: &Value) -> Unexpected<'_> {
    match value {
        Value::Null => Unexpected::Unit,
        Value::Bool(flag) => Unexpected::Bool(*flag),
        Value::Int(number) => Unexpected::Signed(*number),
        Value::Float(number) => Unexpected::Float(*number),
        Value::String(text) => Unexpected::Str(text),
        Value::Array(_) => Unexpected::Seq,
        Value::Table(_) => Unexpected::Map,
    }
}

fn invalid_type_for(value: &Value, expected: &str) -> DeserializeError {
    de::Error::invalid_type(kind_of(value), &expected)
}

fn child_path(parent: &str, key: &str) -> String {
    if parent.is_empty() {
        key.to_owned()
    } else {
        format!("{parent}.{key}")
    }
}

// ---------------------------------------------------------------------
// `Value` as a plain serde value: natural scalar/seq/map shapes, so a
// consumer can also round-trip a `Value` through any other format.
// ---------------------------------------------------------------------

impl Serialize for Value {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Null => serializer.serialize_none(),
            Self::Bool(flag) => serializer.serialize_bool(*flag),
            Self::Int(number) => serializer.serialize_i64(*number),
            Self::Float(number) => serializer.serialize_f64(*number),
            Self::String(text) => serializer.serialize_str(text),
            Self::Array(items) => {
                let mut seq = serializer.serialize_seq(Some(items.len()))?;
                for item in items {
                    seq.serialize_element(item)?;
                }
                seq.end()
            }
            Self::Table(entries) => {
                let mut map = serializer.serialize_map(Some(entries.len()))?;
                for (key, value) in entries {
                    map.serialize_entry(key, value)?;
                }
                map.end()
            }
        }
    }
}

impl<'de> Deserialize<'de> for Value {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct ValueVisitor;

        impl<'de> Visitor<'de> for ValueVisitor {
            type Value = Value;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("any configuration value")
            }

            fn visit_bool<E: de::Error>(self, value: bool) -> Result<Value, E> {
                Ok(Value::Bool(value))
            }

            fn visit_i64<E: de::Error>(self, value: i64) -> Result<Value, E> {
                Ok(Value::Int(value))
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Value, E> {
                i64::try_from(value).map(Value::Int).map_err(|_| {
                    de::Error::invalid_value(Unexpected::Unsigned(value), &"a 64-bit integer")
                })
            }

            fn visit_f64<E: de::Error>(self, value: f64) -> Result<Value, E> {
                Ok(Value::Float(value))
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Value, E> {
                Ok(Value::String(value.to_owned()))
            }

            fn visit_string<E: de::Error>(self, value: String) -> Result<Value, E> {
                Ok(Value::String(value))
            }

            fn visit_char<E: de::Error>(self, value: char) -> Result<Value, E> {
                Ok(Value::String(value.to_string()))
            }

            fn visit_bytes<E: de::Error>(self, value: &[u8]) -> Result<Value, E> {
                Ok(Value::Array(
                    value
                        .iter()
                        .map(|byte| Value::Int(i64::from(*byte)))
                        .collect(),
                ))
            }

            fn visit_byte_buf<E: de::Error>(self, value: Vec<u8>) -> Result<Value, E> {
                self.visit_bytes(&value)
            }

            fn visit_unit<E: de::Error>(self) -> Result<Value, E> {
                Ok(Value::Null)
            }

            fn visit_some<D>(self, deserializer: D) -> Result<Value, D::Error>
            where
                D: Deserializer<'de>,
            {
                Deserialize::deserialize(deserializer)
            }

            fn visit_newtype_struct<D>(self, deserializer: D) -> Result<Value, D::Error>
            where
                D: Deserializer<'de>,
            {
                Deserialize::deserialize(deserializer)
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
                let mut items = Vec::with_capacity(seq.size_hint().unwrap_or(0));
                while let Some(item) = seq.next_element()? {
                    items.push(item);
                }
                Ok(Value::Array(items))
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
                let mut entries = BTreeMap::new();
                while let Some((key, value)) = map.next_entry::<String, Value>()? {
                    entries.insert(key, value);
                }
                Ok(Value::Table(entries))
            }
        }

        deserializer.deserialize_any(ValueVisitor)
    }
}

// ---------------------------------------------------------------------
// Serializer: consumer value -> neutral tree.
// ---------------------------------------------------------------------

struct ValueSerializer;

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
    DeserializeError::new("integer out of range for the neutral tree".to_owned())
}

impl Serializer for ValueSerializer {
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
        let payload = value.serialize(ValueSerializer)?;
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
        self.items.push(value.serialize(ValueSerializer)?);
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
        self.items.push(value.serialize(ValueSerializer)?);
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
        .ok_or_else(|| DeserializeError::new("map value without a key".to_owned()))?;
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
        let value = value.serialize(ValueSerializer)?;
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
        let value = value.serialize(ValueSerializer)?;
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
        let value = value.serialize(ValueSerializer)?;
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

/// Map keys are names, never values: string spellings pass through,
/// integers and booleans use their plain spelling, and everything
/// else is rejected with a static reason.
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
            Err(DeserializeError::new("map key must be a string".to_owned()))
        }
    };
}

macro_rules! key_unsupported_compound {
    ($name:ident $(, $arg:ident: $ty:ty)*) => {
        fn $name(self $(, $arg: $ty)*) -> Result<ser::Impossible<String, DeserializeError>, DeserializeError> {
            Err(DeserializeError::new("map key must be a string".to_owned()))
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
        Err(DeserializeError::new("map key must be a string".to_owned()))
    }

    fn serialize_f64(self, _value: f64) -> Result<String, DeserializeError> {
        Err(DeserializeError::new("map key must be a string".to_owned()))
    }

    fn serialize_str(self, value: &str) -> Result<String, DeserializeError> {
        Ok(value.to_owned())
    }

    fn serialize_bytes(self, _value: &[u8]) -> Result<String, DeserializeError> {
        Err(DeserializeError::new("map key must be a string".to_owned()))
    }

    fn serialize_none(self) -> Result<String, DeserializeError> {
        Err(DeserializeError::new("map key must be a string".to_owned()))
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<String, DeserializeError> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<String, DeserializeError> {
        Err(DeserializeError::new("map key must be a string".to_owned()))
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
        Err(DeserializeError::new("map key must be a string".to_owned()))
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        _value: &T,
    ) -> Result<String, DeserializeError> {
        Err(DeserializeError::new("map key must be a string".to_owned()))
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

// ---------------------------------------------------------------------
// Deserializer: neutral tree -> consumer value, with path naming.
// ---------------------------------------------------------------------

struct TreeDeserializer {
    value: Value,
    path: String,
}

macro_rules! deserialize_int {
    ($name:ident) => {
        fn $name<V>(self, visitor: V) -> Result<V::Value, DeserializeError>
        where
            V: Visitor<'de>,
        {
            match self.value {
                Value::Int(number) => visitor.visit_i64(number),
                Value::Float(number) => visitor.visit_f64(number),
                // Let the target visitor name its exact expected type
                // (for example `u16`) against the actual kind; the
                // error formatting still discards the payload.
                value => TreeDeserializer {
                    value,
                    path: self.path,
                }
                .deserialize_any(visitor),
            }
        }
    };
}

macro_rules! deserialize_float {
    ($name:ident) => {
        fn $name<V>(self, visitor: V) -> Result<V::Value, DeserializeError>
        where
            V: Visitor<'de>,
        {
            match self.value {
                Value::Int(number) => visitor.visit_i64(number),
                Value::Float(number) => visitor.visit_f64(number),
                value => TreeDeserializer {
                    value,
                    path: self.path,
                }
                .deserialize_any(visitor),
            }
        }
    };
}

fn byte_values(value: Value) -> Result<Vec<u8>, DeserializeError> {
    match value {
        Value::String(text) => Ok(text.into_bytes()),
        Value::Array(items) => items
            .iter()
            .map(|item| match item {
                Value::Int(byte) => {
                    u8::try_from(*byte).map_err(|_| invalid_type_for(item, "a byte array"))
                }
                other => Err(invalid_type_for(other, "a byte array")),
            })
            .collect(),
        ref other => Err(invalid_type_for(other, "a byte array")),
    }
}

impl<'de> Deserializer<'de> for TreeDeserializer {
    type Error = DeserializeError;

    fn deserialize_any<V>(self, visitor: V) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        match self.value {
            Value::Null => visitor.visit_unit(),
            Value::Bool(flag) => visitor.visit_bool(flag),
            Value::Int(number) => visitor.visit_i64(number),
            Value::Float(number) => visitor.visit_f64(number),
            Value::String(text) => visitor.visit_string(text),
            Value::Array(_) => self.deserialize_seq(visitor),
            Value::Table(_) => self.deserialize_map(visitor),
        }
    }

    fn deserialize_bool<V>(self, visitor: V) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        match self.value {
            Value::Bool(flag) => visitor.visit_bool(flag),
            ref other => Err(invalid_type_for(other, "a boolean")),
        }
    }

    deserialize_int!(deserialize_i8);
    deserialize_int!(deserialize_i16);
    deserialize_int!(deserialize_i32);
    deserialize_int!(deserialize_i64);
    deserialize_int!(deserialize_u8);
    deserialize_int!(deserialize_u16);
    deserialize_int!(deserialize_u32);
    deserialize_int!(deserialize_u64);

    deserialize_float!(deserialize_f32);
    deserialize_float!(deserialize_f64);

    fn deserialize_char<V>(self, visitor: V) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        self.deserialize_string(visitor)
    }

    fn deserialize_str<V>(self, visitor: V) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        self.deserialize_string(visitor)
    }

    fn deserialize_string<V>(self, visitor: V) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        match self.value {
            Value::String(text) => visitor.visit_string(text),
            ref other => Err(invalid_type_for(other, "a string")),
        }
    }

    fn deserialize_bytes<V>(self, visitor: V) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        visitor.visit_byte_buf(byte_values(self.value)?)
    }

    fn deserialize_byte_buf<V>(self, visitor: V) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        self.deserialize_bytes(visitor)
    }

    fn deserialize_option<V>(self, visitor: V) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        match self.value {
            Value::Null => visitor.visit_none(),
            _ => visitor.visit_some(self),
        }
    }

    fn deserialize_unit<V>(self, visitor: V) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        match self.value {
            Value::Null => visitor.visit_unit(),
            ref other => Err(invalid_type_for(other, "unit")),
        }
    }

    fn deserialize_unit_struct<V>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        self.deserialize_unit(visitor)
    }

    fn deserialize_newtype_struct<V>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_seq<V>(self, visitor: V) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        match self.value {
            Value::Array(items) => visitor.visit_seq(TreeSeqAccess {
                items: items.into_iter(),
                path: self.path,
                index: 0,
            }),
            ref other => Err(invalid_type_for(other, "a sequence")),
        }
    }

    fn deserialize_tuple<V>(self, _len: usize, visitor: V) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        self.deserialize_seq(visitor)
    }

    fn deserialize_tuple_struct<V>(
        self,
        _name: &'static str,
        _len: usize,
        visitor: V,
    ) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        self.deserialize_seq(visitor)
    }

    fn deserialize_map<V>(self, visitor: V) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        match self.value {
            Value::Table(entries) => visitor.visit_map(TreeMapAccess {
                entries: entries.into_iter().collect::<Vec<_>>().into_iter(),
                parent_path: self.path,
                current: None,
            }),
            ref other => Err(invalid_type_for(other, "a map")),
        }
    }

    fn deserialize_struct<V>(
        self,
        _name: &'static str,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        self.deserialize_map(visitor)
    }

    fn deserialize_enum<V>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        match self.value {
            Value::String(variant) => visitor.visit_enum(UnitEnumAccess { variant }),
            Value::Table(mut entries) if entries.len() == 1 => {
                let (variant, payload) = entries.pop_first().expect("one entry");
                let path = child_path(&self.path, &variant);
                visitor.visit_enum(PayloadEnumAccess {
                    variant,
                    payload,
                    path,
                })
            }
            ref other => Err(invalid_type_for(other, "an enum variant")),
        }
    }

    fn deserialize_identifier<V>(self, visitor: V) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        self.deserialize_string(visitor)
    }

    fn deserialize_ignored_any<V>(self, visitor: V) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        self.deserialize_any(visitor)
    }

    fn is_human_readable(&self) -> bool {
        true
    }
}

struct TreeMapAccess {
    entries: std::vec::IntoIter<(String, Value)>,
    parent_path: String,
    current: Option<(String, Value)>,
}

impl<'de> MapAccess<'de> for TreeMapAccess {
    type Error = DeserializeError;

    fn next_key_seed<K>(&mut self, seed: K) -> Result<Option<K::Value>, DeserializeError>
    where
        K: de::DeserializeSeed<'de>,
    {
        match self.entries.next() {
            Some((key, value)) => {
                let path = child_path(&self.parent_path, &key);
                self.current = Some((key.clone(), value));
                seed.deserialize(MapKeyDeserializer(key))
                    .map(Some)
                    .map_err(|error| error.with_path(&path))
            }
            None => Ok(None),
        }
    }

    fn next_value_seed<V>(&mut self, seed: V) -> Result<V::Value, DeserializeError>
    where
        V: de::DeserializeSeed<'de>,
    {
        let Some((key, value)) = self.current.take() else {
            return Err(DeserializeError::new("map value without a key".to_owned()));
        };
        let path = child_path(&self.parent_path, &key);
        seed.deserialize(TreeDeserializer {
            value,
            path: path.clone(),
        })
        .map_err(|error| error.with_path(&path))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.entries.len())
    }
}

struct TreeSeqAccess {
    items: std::vec::IntoIter<Value>,
    path: String,
    index: usize,
}

impl<'de> SeqAccess<'de> for TreeSeqAccess {
    type Error = DeserializeError;

    fn next_element_seed<T>(&mut self, seed: T) -> Result<Option<T::Value>, DeserializeError>
    where
        T: de::DeserializeSeed<'de>,
    {
        match self.items.next() {
            Some(value) => {
                let path = format!("{}[{}]", self.path, self.index);
                self.index += 1;
                seed.deserialize(TreeDeserializer {
                    value,
                    path: path.clone(),
                })
                .map(Some)
                .map_err(|error| error.with_path(&path))
            }
            None => Ok(None),
        }
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.items.len())
    }
}

/// Keys deserialize from their owned name only; identifiers are
/// field names, so no configuration value can ride along.
struct MapKeyDeserializer(String);

macro_rules! forward_any {
    ($name:ident) => {
        fn $name<V>(self, visitor: V) -> Result<V::Value, DeserializeError>
        where
            V: Visitor<'de>,
        {
            self.deserialize_any(visitor)
        }
    };
    ($name:ident, $extra:ty) => {
        fn $name<V>(self, _extra: $extra, visitor: V) -> Result<V::Value, DeserializeError>
        where
            V: Visitor<'de>,
        {
            self.deserialize_any(visitor)
        }
    };
    ($name:ident, $extra:ty, $extra2:ty) => {
        fn $name<V>(
            self,
            _extra: $extra,
            _extra2: $extra2,
            visitor: V,
        ) -> Result<V::Value, DeserializeError>
        where
            V: Visitor<'de>,
        {
            self.deserialize_any(visitor)
        }
    };
}

impl<'de> Deserializer<'de> for MapKeyDeserializer {
    type Error = DeserializeError;

    fn deserialize_any<V>(self, visitor: V) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        visitor.visit_string(self.0)
    }

    forward_any!(deserialize_bool);
    forward_any!(deserialize_i8);
    forward_any!(deserialize_i16);
    forward_any!(deserialize_i32);
    forward_any!(deserialize_i64);
    forward_any!(deserialize_u8);
    forward_any!(deserialize_u16);
    forward_any!(deserialize_u32);
    forward_any!(deserialize_u64);
    forward_any!(deserialize_f32);
    forward_any!(deserialize_f64);
    forward_any!(deserialize_char);
    forward_any!(deserialize_str);
    forward_any!(deserialize_string);
    forward_any!(deserialize_bytes);
    forward_any!(deserialize_byte_buf);
    forward_any!(deserialize_option);
    forward_any!(deserialize_unit);
    forward_any!(deserialize_unit_struct, &'static str);
    forward_any!(deserialize_newtype_struct, &'static str);
    forward_any!(deserialize_seq);
    forward_any!(deserialize_tuple, usize);
    forward_any!(deserialize_tuple_struct, &'static str, usize);
    forward_any!(deserialize_map);
    forward_any!(deserialize_struct, &'static str, &'static [&'static str]);
    forward_any!(deserialize_enum, &'static str, &'static [&'static str]);
    forward_any!(deserialize_identifier);
    forward_any!(deserialize_ignored_any);
}

struct UnitEnumAccess {
    variant: String,
}

impl<'de> EnumAccess<'de> for UnitEnumAccess {
    type Error = DeserializeError;
    type Variant = UnitVariantAccess;

    fn variant_seed<V>(self, seed: V) -> Result<(V::Value, UnitVariantAccess), DeserializeError>
    where
        V: de::DeserializeSeed<'de>,
    {
        seed.deserialize(MapKeyDeserializer(self.variant))
            .map(|variant| (variant, UnitVariantAccess))
    }
}

struct UnitVariantAccess;

impl<'de> VariantAccess<'de> for UnitVariantAccess {
    type Error = DeserializeError;

    fn unit_variant(self) -> Result<(), DeserializeError> {
        Ok(())
    }

    fn newtype_variant_seed<T>(self, _seed: T) -> Result<T::Value, DeserializeError>
    where
        T: de::DeserializeSeed<'de>,
    {
        Err(de::Error::invalid_type(Unexpected::Unit, &"a unit variant"))
    }

    fn tuple_variant<V>(self, _len: usize, _visitor: V) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        Err(de::Error::invalid_type(Unexpected::Unit, &"a unit variant"))
    }

    fn struct_variant<V>(
        self,
        _fields: &'static [&'static str],
        _visitor: V,
    ) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        Err(de::Error::invalid_type(Unexpected::Unit, &"a unit variant"))
    }
}

struct PayloadEnumAccess {
    variant: String,
    payload: Value,
    path: String,
}

impl<'de> EnumAccess<'de> for PayloadEnumAccess {
    type Error = DeserializeError;
    type Variant = PayloadVariantAccess;

    fn variant_seed<V>(self, seed: V) -> Result<(V::Value, PayloadVariantAccess), DeserializeError>
    where
        V: de::DeserializeSeed<'de>,
    {
        let variant = seed.deserialize(MapKeyDeserializer(self.variant))?;
        Ok((
            variant,
            PayloadVariantAccess {
                payload: self.payload,
                path: self.path,
            },
        ))
    }
}

struct PayloadVariantAccess {
    payload: Value,
    path: String,
}

impl<'de> VariantAccess<'de> for PayloadVariantAccess {
    type Error = DeserializeError;

    fn unit_variant(self) -> Result<(), DeserializeError> {
        match self.payload {
            Value::Null => Ok(()),
            ref other => Err(invalid_type_for(other, "unit")),
        }
    }

    fn newtype_variant_seed<T>(self, seed: T) -> Result<T::Value, DeserializeError>
    where
        T: de::DeserializeSeed<'de>,
    {
        seed.deserialize(TreeDeserializer {
            value: self.payload,
            path: self.path,
        })
    }

    fn tuple_variant<V>(self, _len: usize, visitor: V) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        match self.payload {
            Value::Array(items) => visitor.visit_seq(TreeSeqAccess {
                items: items.into_iter(),
                path: self.path,
                index: 0,
            }),
            ref other => Err(invalid_type_for(other, "a tuple variant")),
        }
    }

    fn struct_variant<V>(
        self,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, DeserializeError>
    where
        V: Visitor<'de>,
    {
        match self.payload {
            Value::Table(entries) => visitor.visit_map(TreeMapAccess {
                entries: entries.into_iter().collect::<Vec<_>>().into_iter(),
                parent_path: self.path,
                current: None,
            }),
            ref other => Err(invalid_type_for(other, "a struct variant")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DeserializeError, from_value, to_value};
    use crate::source::Value;

    #[test]
    fn integer_overflow_error_names_kind_without_digits() {
        let error = from_value::<u16>(Value::Int(70_000)).expect_err("u16 overflow");
        let shown = error.to_string();
        assert!(shown.contains("integer"), "error was: {shown}");
        assert!(!shown.contains("70000"), "error leaked digits: {shown}");
    }

    #[test]
    fn non_string_map_key_is_rejected_with_a_static_reason() {
        use serde_core::ser::{Serialize, SerializeMap, Serializer};

        struct FloatKey;

        impl Serialize for FloatKey {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let mut map = serializer.serialize_map(Some(1))?;
                map.serialize_entry(&1.5_f64, &1_u16)?;
                map.end()
            }
        }

        let error = to_value(&FloatKey).expect_err("float key");
        assert_eq!(error.to_string(), "map key must be a string");
        let _: DeserializeError = error;
    }
}
