//! SPEC-19 layer merging on the selected engine (07.11).
//!
//! Layers enter the `config` 0.15.27 engine (ADR-33) as stamped
//! sources owned by this crate: each neutral [`SourceDocument`] is
//! converted to engine values whose every node carries a layer stamp
//! (ADR-33 duty 1 — built-in conveniences stamp nothing, so they never
//! carry a layer here), the engine performs the recursive merge, and
//! the result is converted back to the neutral tree. No engine type
//! appears in this module's public surface.
//!
//! Pinned engine semantics (the SPEC-19 fixture suite in
//! `tests/verification_104.rs` is the executable record):
//!
//! - Tables merge recursively; arrays replace, never concatenate —
//!   including arrays of tables. A scalar replaces a table (dropping
//!   its leaves) and a table replaces a scalar, in both directions.
//! - Keys enter through the engine's path setter, so a key segment
//!   containing a dot (a quoted TOML `"server.host"`) lands at the
//!   canonical nested path `server.host`. That is the dotted-path
//!   joining the neutral contract assigns to this layer, applied at
//!   merge time; the neutral document itself keeps keys as written.
//! - Key case is preserved as written and lookup is case-sensitive,
//!   so `Server.Host` and `server.host` stay parallel branches.
//!   Enforcing canonical declared case needs declared field paths
//!   (07.02/07.22); at this layer it is recorded, not guessed.
//! - TOML datetimes arrive already stringified by the 07.04 adapter
//!   (ADR-33 duty 6), and the engine would stringify them anyway.
//! - Table nodes carry no winning origin after a merge (ADR-33 duty
//!   2): leaf origins are exact, per leaf.
//!
//! Provenance input for 07.13 comes from two agreeing sources,
//! cross-checked by the fixtures: the stamped leaf origins, and
//! per-layer cumulative snapshot diffs (each layer rebuilt on top of
//! the previous snapshot and diffed leaf by leaf). A pure value diff
//! is blind when a higher layer repeats the winning value, so a leaf
//! counts as set by a layer when its value changed *or* its stamped
//! winning layer changed — the bounded correction for that divergence.

use std::collections::BTreeMap;
use std::fmt;

use crate::source::{SourceDocument, SourceOrigin, Value};

/// Stamp prefix encoding the layer position inside the engine's
/// string origins. Position (not label) keeps duplicates unambiguous
/// and restores the full [`SourceOrigin`] from the documents.
const STAMP_PREFIX: &str = "coconsole-config-layer-";

/// The merged effective configuration plus its provenance inputs:
/// exact stamped leaf origins and per-layer snapshot diffs.
#[derive(Clone, Debug, PartialEq)]
pub struct MergedConfiguration {
    root: BTreeMap<String, Value>,
    leaf_origins: BTreeMap<String, SourceOrigin>,
    layer_diffs: Vec<LayerDiff>,
}

impl MergedConfiguration {
    /// The merged neutral tree, root table keyed as written at the top
    /// level and canonicalized below it (see module docs).
    pub fn root(&self) -> &BTreeMap<String, Value> {
        &self.root
    }

    /// The value at a dotted canonical path (`"server.port"`), if any.
    /// Table paths return the table; a path through a scalar, a missing
    /// key, or the empty path (the root — see [`MergedConfiguration::root`])
    /// returns `None`. Lookup is case-sensitive, as written.
    pub fn value_at(&self, path: &str) -> Option<&Value> {
        if path.is_empty() {
            return None;
        }
        let mut current = self.root.get(path.split('.').next()?)?;
        for segment in path.split('.').skip(1) {
            current = current.as_table()?.get(segment)?;
        }
        Some(current)
    }

    /// Winning origin per leaf path (dotted). Scalars, arrays, and
    /// nulls are leaves; table paths never appear (duty 2) and array
    /// elements have no paths of their own.
    pub fn leaf_origins(&self) -> &BTreeMap<String, SourceOrigin> {
        &self.leaf_origins
    }

    /// One cumulative snapshot diff per input layer, lowest precedence
    /// first — the provenance input 07.13 builds `source_of` on.
    pub fn layer_diffs(&self) -> &[LayerDiff] {
        &self.layer_diffs
    }
}

/// What one layer changed when merged onto every layer below it.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerDiff {
    origin: SourceOrigin,
    set: BTreeMap<String, Value>,
    removed: Vec<String>,
}

impl LayerDiff {
    /// The layer that produced this diff.
    pub fn origin(&self) -> &SourceOrigin {
        &self.origin
    }

    /// Leaves this layer introduced or changed (value changed, or the
    /// stamped winning layer changed at an equal value), mapped to
    /// their value in the cumulative snapshot after this layer.
    pub fn set(&self) -> &BTreeMap<String, Value> {
        &self.set
    }

    /// Leaves present below this layer and gone after it (type
    /// replacement dropping a subtree), sorted by path.
    pub fn removed(&self) -> &[String] {
        &self.removed
    }
}

/// A merge failure, redacted by construction: the engine rejects a
/// merged snapshot wholesale, and its upstream error text is never
/// forwarded (it quotes values — ADR-33 duty 3 leaves diagnostic
/// rebuilding to 07.12; this type already carries origins only).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MergeError {
    /// The engine rejected the merged layers. Origins are the layers
    /// that were being merged when the build failed (labels and file
    /// paths only, never values).
    Rejected {
        /// The layers involved in the rejected build.
        origins: Vec<SourceOrigin>,
    },
}

impl MergeError {
    fn rejected(layers: &[SourceDocument]) -> Self {
        Self::Rejected {
            origins: layers.iter().map(|l| l.origin().clone()).collect(),
        }
    }

    /// The origins involved in a rejection.
    pub fn origins(&self) -> &[SourceOrigin] {
        match self {
            Self::Rejected { origins } => origins,
        }
    }
}

// Manual `Display` for the same recorded reason as `ConfigError`
// (references/coding-standard.md §5): one format site an auditor reads
// to verify nothing but origins can be rendered.
impl fmt::Display for MergeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rejected { origins } => {
                write!(f, "configuration merge was rejected")?;
                if !origins.is_empty() {
                    let joined = origins
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", ");
                    write!(f, " for layers: {joined}")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for MergeError {}

/// Merges `layers`, lowest precedence first, per SPEC-19: recursive
/// table merge, array replacement, type-conflict replacement. Merge
/// is not validation — a mistyped lower-layer leaf replaced above
/// merges cleanly; type and semantic validation belong to 07.12.
///
/// # Errors
///
/// Returns [`MergeError::Rejected`] if the engine refuses the merged
/// snapshot. Syntactically invalid documents never reach this point:
/// adapters reject them at load (07.04 redacted parse errors).
pub fn merge_layers(layers: &[SourceDocument]) -> Result<MergedConfiguration, MergeError> {
    let mut layer_diffs = Vec::with_capacity(layers.len());
    let mut previous_leaves: BTreeMap<String, Value> = BTreeMap::new();
    let mut previous_origins: BTreeMap<String, SourceOrigin> = BTreeMap::new();
    let mut merged = MergedConfiguration {
        root: BTreeMap::new(),
        leaf_origins: BTreeMap::new(),
        layer_diffs: Vec::new(),
    };

    for (index, layer) in layers.iter().enumerate() {
        let snapshot = build_snapshot(layers, index)?;
        let leaves = flatten_leaves(&snapshot.root);

        let mut set = BTreeMap::new();
        for (path, value) in &leaves {
            let value_changed = previous_leaves
                .get(path)
                .is_none_or(|previous| !values_equal(previous, value));
            // The equal-value correction: a layer repeating the winning
            // value still restamps the leaf, and the diff must say so.
            let restamped = previous_origins.get(path) != snapshot.leaf_origins.get(path);
            if value_changed || restamped {
                set.insert(path.clone(), value.clone());
            }
        }
        let removed = previous_leaves
            .keys()
            .filter(|path| !leaves.contains_key(*path))
            .cloned()
            .collect();

        layer_diffs.push(LayerDiff {
            origin: layer.origin().clone(),
            set,
            removed,
        });
        previous_leaves = leaves;
        previous_origins = snapshot.leaf_origins.clone();
        merged.root = snapshot.root;
        merged.leaf_origins = snapshot.leaf_origins;
    }
    merged.layer_diffs = layer_diffs;
    Ok(merged)
}

/// The SPEC-19 precedence stack, lowest to highest: defaults,
/// user, project, environment, explicit overrides — with the
/// `--config` sole-source rule encoded at loader level.
///
/// When a sole source is set it replaces the user, project, and
/// environment layers entirely (they are ignored, not merged under
/// it); compiled defaults still fill absent keys and explicit
/// overrides still merge above the sole file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayerStack {
    defaults: Option<SourceDocument>,
    user: Option<SourceDocument>,
    project: Option<SourceDocument>,
    environment: Option<SourceDocument>,
    overrides: Option<SourceDocument>,
    sole_source: Option<SourceDocument>,
}

impl LayerStack {
    /// An empty stack: merging it yields an empty configuration.
    pub fn new() -> Self {
        Self::default()
    }

    /// The lowest-precedence layer: compiled-in defaults (07.05).
    pub fn defaults(mut self, document: SourceDocument) -> Self {
        self.defaults = Some(document);
        self
    }

    /// The user-settings layer (07.06); ignored under a sole source.
    pub fn user(mut self, document: SourceDocument) -> Self {
        self.user = Some(document);
        self
    }

    /// The project-settings layer (07.07); ignored under a sole source.
    pub fn project(mut self, document: SourceDocument) -> Self {
        self.project = Some(document);
        self
    }

    /// The environment layer (07.08/07.09); ignored under a sole source.
    pub fn environment(mut self, document: SourceDocument) -> Self {
        self.environment = Some(document);
        self
    }

    /// The highest-precedence layer: explicit per-field overrides
    /// (07.10). Merges above even a sole source.
    pub fn overrides(mut self, document: SourceDocument) -> Self {
        self.overrides = Some(document);
        self
    }

    /// The explicit `--config` file: when set, the only
    /// file-or-environment source in the merge.
    pub fn sole_source(mut self, document: SourceDocument) -> Self {
        self.sole_source = Some(document);
        self
    }

    /// The documents this stack actually merges, lowest precedence
    /// first (sole-source rule applied).
    fn documents(&self) -> Vec<SourceDocument> {
        let mut documents = Vec::new();
        if let Some(defaults) = &self.defaults {
            documents.push(defaults.clone());
        }
        if let Some(sole) = &self.sole_source {
            documents.push(sole.clone());
        } else {
            for document in [&self.user, &self.project, &self.environment]
                .into_iter()
                .flatten()
            {
                documents.push(document.clone());
            }
        }
        if let Some(overrides) = &self.overrides {
            documents.push(overrides.clone());
        }
        documents
    }

    /// Merges the stack per SPEC-19 (see [`merge_layers`]).
    ///
    /// # Errors
    ///
    /// Returns [`MergeError::Rejected`] on the same terms as
    /// [`merge_layers`].
    pub fn merge(self) -> Result<MergedConfiguration, MergeError> {
        merge_layers(&self.documents())
    }
}

struct Snapshot {
    root: BTreeMap<String, Value>,
    leaf_origins: BTreeMap<String, SourceOrigin>,
}

/// Builds the engine snapshot for `layers[..=upto]` and converts it
/// back to the neutral tree with stamped leaf origins restored to
/// full [`SourceOrigin`]s.
fn build_snapshot(layers: &[SourceDocument], upto: usize) -> Result<Snapshot, MergeError> {
    let mut builder = config::Config::builder();
    for (index, layer) in layers[..=upto].iter().enumerate() {
        builder = builder.add_source(StampedSource::new(stamp_document(layer, index)));
    }
    let engine = builder
        .build()
        .map_err(|_| MergeError::rejected(&layers[..=upto]))?;

    let root = match unstamp(&engine.cache) {
        Some(Value::Table(table)) => table,
        // The engine cache root is a table by construction; any other
        // shape (or an out-of-range integer kind) rejects the build.
        _ => return Err(MergeError::rejected(&layers[..=upto])),
    };
    let mut leaf_origins = BTreeMap::new();
    collect_leaf_origins(&engine.cache, "", layers, &mut leaf_origins);
    Ok(Snapshot { root, leaf_origins })
}

/// A `config::Source` over one stamped layer map. `config` 0.15.27
/// has no `Source` impl for its own `Map` type — this wrapper exists
/// so each layer enters with its stamp intact (ADR-33 duty 1). The
/// trait's default `collect_to` merges each top-level entry through
/// the path setter, preserving per-value origins.
#[derive(Clone, Debug)]
struct StampedSource {
    map: config::Map<String, config::Value>,
}

impl StampedSource {
    fn new(map: config::Map<String, config::Value>) -> Self {
        Self { map }
    }
}

impl config::Source for StampedSource {
    fn clone_into_box(&self) -> Box<dyn config::Source + Send + Sync> {
        Box::new(self.clone())
    }

    fn collect(&self) -> Result<config::Map<String, config::Value>, config::ConfigError> {
        Ok(self.map.clone())
    }
}

fn stamp_document(document: &SourceDocument, index: usize) -> config::Map<String, config::Value> {
    let origin = format!("{STAMP_PREFIX}{index}");
    document
        .root()
        .iter()
        .map(|(key, value)| (key.clone(), stamp_value(value, &origin)))
        .collect()
}

fn stamp_value(value: &Value, origin: &str) -> config::Value {
    let kind = match value {
        Value::Null => config::ValueKind::Nil,
        Value::Bool(flag) => config::ValueKind::Boolean(*flag),
        Value::Int(number) => config::ValueKind::I64(*number),
        Value::Float(number) => config::ValueKind::Float(*number),
        Value::String(text) => config::ValueKind::String(text.clone()),
        Value::Array(items) => {
            config::ValueKind::Array(items.iter().map(|item| stamp_value(item, origin)).collect())
        }
        Value::Table(table) => config::ValueKind::Table(
            table
                .iter()
                .map(|(key, item)| (key.clone(), stamp_value(item, origin)))
                .collect(),
        ),
    };
    config::Value::new(Some(&origin.to_owned()), kind)
}

/// Converts an engine value back to the neutral tree. Returns `None`
/// for integer kinds the neutral `i64` cannot hold exactly (reachable
/// only from unstamped engine sources, never from stamped inputs);
/// the caller rejects the build rather than corrupting the value.
fn unstamp(value: &config::Value) -> Option<Value> {
    let converted = match &value.kind {
        config::ValueKind::Nil => Value::Null,
        config::ValueKind::Boolean(flag) => Value::Bool(*flag),
        config::ValueKind::I64(number) => Value::Int(*number),
        config::ValueKind::I128(number) => Value::Int(i64::try_from(*number).ok()?),
        config::ValueKind::U64(number) => Value::Int(i64::try_from(*number).ok()?),
        config::ValueKind::U128(number) => Value::Int(i64::try_from(*number).ok()?),
        config::ValueKind::Float(number) => Value::Float(*number),
        config::ValueKind::String(text) => Value::String(text.clone()),
        config::ValueKind::Array(items) => {
            Value::Array(items.iter().map(unstamp).collect::<Option<_>>()?)
        }
        config::ValueKind::Table(table) => Value::Table(
            table
                .iter()
                .map(|(key, item)| Some((key.clone(), unstamp(item)?)))
                .collect::<Option<BTreeMap<_, _>>>()?,
        ),
    };
    Some(converted)
}

/// Records stamped origins at leaves only (arrays are leaves as a
/// whole; scalar elements keep the array's stamp).
fn collect_leaf_origins(
    value: &config::Value,
    at: &str,
    layers: &[SourceDocument],
    out: &mut BTreeMap<String, SourceOrigin>,
) {
    match &value.kind {
        config::ValueKind::Table(table) => {
            for (key, child) in table {
                let path = if at.is_empty() {
                    key.clone()
                } else {
                    format!("{at}.{key}")
                };
                collect_leaf_origins(child, &path, layers, out);
            }
        }
        _ => {
            if let Some(origin) = value
                .origin()
                .and_then(parse_stamp)
                .and_then(|index| layers.get(index))
            {
                out.insert(at.to_owned(), origin.origin().clone());
            }
        }
    }
}

fn parse_stamp(stamp: &str) -> Option<usize> {
    stamp.strip_prefix(STAMP_PREFIX)?.parse().ok()
}

/// Leaf values of a neutral tree as dotted path → value. Tables
/// recurse; arrays and scalars are leaves. Paths join with `.`, the
/// same canonical joining the engine setter applied on the way in.
fn flatten_leaves(root: &BTreeMap<String, Value>) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    for (key, value) in root {
        flatten_value(value, key, &mut out);
    }
    out
}

fn flatten_value(value: &Value, at: &str, out: &mut BTreeMap<String, Value>) {
    match value {
        Value::Table(table) => {
            for (key, child) in table {
                flatten_value(child, &format!("{at}.{key}"), out);
            }
        }
        leaf => {
            out.insert(at.to_owned(), leaf.clone());
        }
    }
}

/// Structural equality for diffing, with float bits compared exactly
/// so `NaN` leaves compare equal to themselves across snapshots
/// (derived `PartialEq` would report them changed at every layer).
fn values_equal(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Float(a), Value::Float(b)) => a.to_bits() == b.to_bits(),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| values_equal(x, y))
        }
        (Value::Table(a), Value::Table(b)) => {
            a.len() == b.len()
                && a.iter()
                    .zip(b)
                    .all(|((ka, va), (kb, vb))| ka == kb && values_equal(va, vb))
        }
        _ => left == right,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(label: &str) -> SourceDocument {
        SourceDocument::new(
            SourceOrigin::new(label),
            BTreeMap::from([(label.to_owned(), Value::Int(1))]),
        )
    }

    #[test]
    fn layer_stack_documents_should_apply_the_sole_source_rule() {
        let stack = LayerStack::new()
            .defaults(document("defaults"))
            .user(document("user"))
            .project(document("project"))
            .environment(document("environment"))
            .overrides(document("overrides"));
        let documents = stack.documents();
        let labels: Vec<&str> = documents.iter().map(|d| d.origin().label()).collect();
        assert_eq!(
            labels,
            ["defaults", "user", "project", "environment", "overrides"]
        );

        let stack = stack.sole_source(document("sole"));
        let documents = stack.documents();
        let labels: Vec<&str> = documents.iter().map(|d| d.origin().label()).collect();
        assert_eq!(labels, ["defaults", "sole", "overrides"]);
    }

    #[test]
    fn merge_error_display_should_name_origins_only() {
        let error = MergeError::Rejected {
            origins: vec![SourceOrigin::new("defaults")],
        };
        assert_eq!(
            error.to_string(),
            "configuration merge was rejected for layers: defaults"
        );
        let empty = MergeError::Rejected {
            origins: Vec::new(),
        };
        assert_eq!(empty.to_string(), "configuration merge was rejected");
    }

    #[test]
    fn values_equal_should_treat_nan_as_equal_to_itself() {
        assert!(values_equal(
            &Value::Float(f64::NAN),
            &Value::Float(f64::NAN)
        ));
        assert!(values_equal(
            &Value::Array(vec![Value::Float(f64::NAN)]),
            &Value::Array(vec![Value::Float(f64::NAN)])
        ));
        assert!(!values_equal(&Value::Float(0.0), &Value::Float(-0.0)));
    }

    #[test]
    fn parse_stamp_should_round_trip_layer_positions() {
        assert_eq!(parse_stamp("coconsole-config-layer-12"), Some(12));
        assert_eq!(parse_stamp("defaults"), None);
        assert_eq!(parse_stamp("coconsole-config-layer-"), None);
    }
}
