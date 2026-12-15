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
//! `tests/merge.rs` is the executable record):
//!
//! - Tables merge recursively; arrays replace, never concatenate —
//!   including arrays of tables. A scalar replaces a table (dropping
//!   its leaves) and a table replaces a scalar, in both directions.
//! - Keys are canonicalized by this wrapper at every level: a
//!   segment containing a dot (a quoted TOML `"server.host"`) splits
//!   into nested canonical path segments. That is the dotted-path
//!   joining the neutral contract assigns to this layer, applied at
//!   merge time; the neutral document itself keeps keys as written.
//! - Bounded path corrector: the engine parses only top-level keys
//!   as path expressions, and that grammar would also read `a[0]` as
//!   an array index — fabricating arrays, padding Nulls, and stale
//!   origins for literal keys. The wrapper therefore hex-encodes
//!   every segment into a setter-safe token before the engine sees
//!   it and decodes the merged tree back, so bracketed, spaced,
//!   non-ASCII, and empty segments stay literal data at every level.
//!   Splitting happens on `.` only, before encoding; canonical
//!   segments never contain a dot, so dotted leaf paths and
//!   `value_at` stay unambiguous.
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
    /// The merged neutral tree, with dot-split canonicalized keys at
    /// every level (see module docs).
    pub fn root(&self) -> &BTreeMap<String, Value> {
        &self.root
    }

    /// The value at a dotted canonical path (`"server.port"`), if any.
    /// The path splits on `.` — canonical segments never contain one —
    /// so literal segments with brackets or spaces stay addressable.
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
/// snapshot, or if a layer exceeds the canonical depth limit
/// (256 segments of nested path). Syntactically
/// invalid documents never reach this point: adapters reject them
/// at load (07.04 redacted parse errors).
pub fn merge_layers(layers: &[SourceDocument]) -> Result<MergedConfiguration, MergeError> {
    // Pre-pass: canonicalize and stamp each layer exactly once.
    // Prefix snapshot builds below reuse these maps instead of
    // redoing canonicalization and segment encoding per prefix.
    let mut stamped = Vec::with_capacity(layers.len());
    for (index, layer) in layers.iter().enumerate() {
        let map =
            stamp_document(layer, index).ok_or_else(|| MergeError::rejected(&layers[..=index]))?;
        stamped.push(map);
    }

    let mut layer_diffs = Vec::with_capacity(layers.len());
    let mut previous_leaves: BTreeMap<String, Value> = BTreeMap::new();
    // Winning layer positions per leaf, for restamp detection.
    // Restored `SourceOrigin`s cannot serve: two layers may share
    // one origin, and an equal-value repeat by the higher layer
    // must still land in that layer's diff.
    let mut previous_winners: BTreeMap<String, usize> = BTreeMap::new();
    let mut merged = MergedConfiguration {
        root: BTreeMap::new(),
        leaf_origins: BTreeMap::new(),
        layer_diffs: Vec::new(),
    };

    for (index, layer) in layers.iter().enumerate() {
        let snapshot = build_snapshot(layers, &stamped, index)?;
        let leaves = flatten_leaves(&snapshot.root);

        let mut set = BTreeMap::new();
        for (path, value) in &leaves {
            let value_changed = previous_leaves
                .get(path)
                .is_none_or(|previous| !values_equal(previous, value));
            // The equal-value correction: a layer repeating the winning
            // value still restamps the leaf, and the diff must say so.
            let restamped = previous_winners.get(path) != snapshot.leaf_winners.get(path);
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
        previous_winners = snapshot.leaf_winners.clone();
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
    /// Winning layer position per leaf (internal, for diffing when
    /// two layers share one restored [`SourceOrigin`]).
    leaf_winners: BTreeMap<String, usize>,
}

/// Builds the engine snapshot for `layers[..=upto]` from the
/// pre-stamped per-layer maps and converts it back to the neutral
/// tree with stamped leaf origins restored to full
/// [`SourceOrigin`]s.
fn build_snapshot(
    layers: &[SourceDocument],
    stamped: &[config::Map<String, config::Value>],
    upto: usize,
) -> Result<Snapshot, MergeError> {
    let mut builder = config::Config::builder();
    for map in &stamped[..=upto] {
        builder = builder.add_source(StampedSource::new(map.clone()));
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
    let mut leaf_winners = BTreeMap::new();
    collect_leaf_origins(
        &engine.cache,
        None,
        layers,
        &mut leaf_origins,
        &mut leaf_winners,
    );
    Ok(Snapshot {
        root,
        leaf_origins,
        leaf_winners,
    })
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

fn stamp_document(
    document: &SourceDocument,
    index: usize,
) -> Option<config::Map<String, config::Value>> {
    let origin = format!("{STAMP_PREFIX}{index}");
    Some(
        canonicalize_document(document)?
            .into_iter()
            .map(|(key, value)| (encode_segment(&key), stamp_value(&value, &origin)))
            .collect(),
    )
}

/// Maximum canonical path depth (dot-split segments plus table and
/// array nesting). Bounds every recursive traversal in this module:
/// a pathological flat key (`"a."` repeated) must reject as a
/// merged-layer failure, never overflow the stack.
const MAX_CANONICAL_DEPTH: usize = 256;

/// Canonicalizes one document tree: every key splits on `.` into
/// nested segments, recursively (including inside arrays). Within a
/// single document, colliding canonical paths merge table-wise and
/// otherwise resolve last-write-wins in sorted key order. Real
/// adapter documents can collide this way (a quoted `"a.b"` beside
/// a table `[a]` with `b`): the loser drops deterministically and
/// the layer origin still names the winning leaf.
fn canonicalize_document(document: &SourceDocument) -> Option<BTreeMap<String, Value>> {
    let mut root = BTreeMap::new();
    for (key, value) in document.root() {
        let segments: Vec<&str> = key.split('.').collect();
        if segments.len() > MAX_CANONICAL_DEPTH {
            return None;
        }
        let value = canonicalize_value(value, segments.len())?;
        insert_canonical(&mut root, &segments, value);
    }
    Some(root)
}

fn canonicalize_value(value: &Value, depth: usize) -> Option<Value> {
    if depth > MAX_CANONICAL_DEPTH {
        return None;
    }
    match value {
        Value::Table(table) => {
            let mut out = BTreeMap::new();
            for (key, item) in table {
                let segments: Vec<&str> = key.split('.').collect();
                if depth + segments.len() > MAX_CANONICAL_DEPTH {
                    return None;
                }
                let item = canonicalize_value(item, depth + segments.len())?;
                insert_canonical(&mut out, &segments, item);
            }
            Some(Value::Table(out))
        }
        Value::Array(items) => items
            .iter()
            .map(|item| canonicalize_value(item, depth + 1))
            .collect::<Option<Vec<_>>>()
            .map(Value::Array),
        leaf => Some(leaf.clone()),
    }
}

fn insert_canonical(map: &mut BTreeMap<String, Value>, segments: &[&str], value: Value) {
    let Some((head, rest)) = segments.split_first() else {
        return; // `split('.')` never yields zero segments; defensive.
    };
    if rest.is_empty() {
        merge_value_into(map, head, value);
        return;
    }
    let entry = map
        .entry((*head).to_owned())
        .or_insert_with(|| Value::Table(BTreeMap::new()));
    if !matches!(entry, Value::Table(_)) {
        *entry = Value::Table(BTreeMap::new());
    }
    if let Value::Table(child) = entry {
        insert_canonical(child, rest, value);
    }
}

/// Inserts `value` at `key`, deep-merging when both sides are tables.
fn merge_value_into(map: &mut BTreeMap<String, Value>, key: &str, value: Value) {
    match (map.get_mut(key), value) {
        (Some(Value::Table(existing)), Value::Table(incoming)) => {
            for (child_key, child_value) in incoming {
                merge_value_into(existing, &child_key, child_value);
            }
        }
        (_, value) => {
            map.insert(key.to_owned(), value);
        }
    }
}

/// Encodes one literal key segment as a setter-safe token (`k_` plus
/// lowercase hex of its UTF-8 bytes). The token charset is a single
/// identifier segment to the engine at every level, so no segment
/// text is ever parsed as path grammar; encoding is injective.
fn encode_segment(segment: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(SEGMENT_PREFIX.len() + segment.len() * 2);
    out.push_str(SEGMENT_PREFIX);
    for byte in segment.bytes() {
        out.push(HEX[usize::from(byte >> 4)] as char);
        out.push(HEX[usize::from(byte & 0x0f)] as char);
    }
    out
}

const SEGMENT_PREFIX: &str = "k_";

/// Inverse of [`encode_segment`]; `None` for tokens this crate did
/// not encode (foreign engine keys), which reject the build via
/// [`unstamp`] rather than passing through undecoded.
fn decode_segment(token: &str) -> Option<String> {
    let hex = token.strip_prefix(SEGMENT_PREFIX)?;
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    let bytes = hex
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let hi = char::from(pair[0]).to_digit(16)?;
            let lo = char::from(pair[1]).to_digit(16)?;
            Some((hi * 16 + lo) as u8)
        })
        .collect::<Option<Vec<_>>>()?;
    String::from_utf8(bytes).ok()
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
                .map(|(key, item)| (encode_segment(key), stamp_value(item, origin)))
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
                .map(|(key, item)| Some((decode_segment(key)?, unstamp(item)?)))
                .collect::<Option<BTreeMap<_, _>>>()?,
        ),
    };
    Some(converted)
}

/// Records stamped origins at leaves only (arrays are leaves as a
/// whole; scalar elements keep the array's stamp).
fn collect_leaf_origins(
    value: &config::Value,
    at: Option<String>,
    layers: &[SourceDocument],
    out: &mut BTreeMap<String, SourceOrigin>,
    winners: &mut BTreeMap<String, usize>,
) {
    match &value.kind {
        config::ValueKind::Table(table) => {
            for (key, child) in table {
                // Engine keys are our encoded tokens; decode back to
                // the canonical segment before joining the path.
                // `at` is `None` only at the root, so an empty first
                // segment still joins as a leading dot (`".a"`).
                let segment = decode_segment(key).unwrap_or_else(|| key.clone());
                let path = match &at {
                    None => segment,
                    Some(parent) => format!("{parent}.{segment}"),
                };
                collect_leaf_origins(child, Some(path), layers, out, winners);
            }
        }
        _ => {
            if let Some(index) = value.origin().and_then(parse_stamp)
                && let Some(origin) = layers.get(index)
            {
                let path = at.unwrap_or_default();
                winners.insert(path.clone(), index);
                out.insert(path, origin.origin().clone());
            }
        }
    }
}

fn parse_stamp(stamp: &str) -> Option<usize> {
    stamp.strip_prefix(STAMP_PREFIX)?.parse().ok()
}

/// Leaf values of a neutral tree as dotted path → value. Tables
/// recurse; arrays and scalars are leaves. Paths join with `.`,
/// the canonical joining the wrapper applied on the way in
/// (canonical segments never contain a dot).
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
    fn segment_encoding_should_round_trip_literal_segments() {
        for segment in ["", "a", "a[0]", "a b", "ü", "Server", "a-b_c"] {
            assert_eq!(
                decode_segment(&encode_segment(segment)).as_deref(),
                Some(segment)
            );
        }
        assert_eq!(decode_segment("not-encoded"), None);
        assert_eq!(decode_segment("k_xyz"), None);
        assert_eq!(decode_segment("k_0"), None);
    }

    #[test]
    fn canonicalize_should_split_dots_at_every_level() {
        let doc = SourceDocument::new(
            SourceOrigin::new("external"),
            BTreeMap::from([
                (
                    "server".to_owned(),
                    Value::Table(BTreeMap::from([(
                        "host.name".to_owned(),
                        Value::String("nested.example".to_owned()),
                    )])),
                ),
                ("a[0]".to_owned(), Value::Int(1)),
            ]),
        );
        let canonical = canonicalize_document(&doc).expect("shallow document canonicalizes");
        let server = canonical["server"].as_table().expect("server table");
        assert_eq!(
            server["host"].as_table().expect("host table")["name"],
            Value::String("nested.example".to_owned())
        );
        assert_eq!(canonical["a[0]"], Value::Int(1));
    }

    #[test]
    fn parse_stamp_should_round_trip_layer_positions() {
        assert_eq!(parse_stamp("coconsole-config-layer-12"), Some(12));
        assert_eq!(parse_stamp("defaults"), None);
        assert_eq!(parse_stamp("coconsole-config-layer-"), None);
    }
}
