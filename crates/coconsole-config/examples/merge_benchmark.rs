//! Real-file merge benchmark for 07.11 (issue #104), following the
//! repeated-run median method of experiments 01-11 / 07-01.
//!
//! A generated defaults file (~33 KiB, ~1,500 leaves) plus four partial
//! layers are written to a scratch directory and loaded once as real
//! files. Each variant then runs 31 timed samples (3 warmups discarded)
//! and reports the median. There is no pass/fail threshold — this
//! measures provenance overhead, it does not budget it (ADR-25 owns
//! numeric budgets, in Stage 11).
//!
//! Variants:
//! - `builtin-single-build`: one engine build over built-in `File`
//!   sources. No stamping, no provenance.
//! - `stamped-single-layer-build`: one production merge of a single
//!   layer holding the already-merged tree. It still constructs
//!   that layer's whole-tree diff, so comparing it with
//!   `production-merge` measures cumulative prefix rebuilds plus
//!   per-layer history over five documents — not diff construction
//!   in isolation.
//! - `production-merge`: `merge_layers` over the five loaded documents
//!   — stamped cumulative builds plus snapshot diffs (07.13 input).
//! - `production-load-and-merge`: re-reads the five files through
//!   `TomlFileSource` on every sample, then `merge_layers`.
//!
//! Run: `cargo run --release -p coconsole-config --example merge_benchmark`

use std::path::{Path, PathBuf};
use std::time::Instant;

use coconsole_config::{ConfigSource, SourceDocument, SourceOrigin, TomlFileSource, merge_layers};

const LAYERS: [&str; 5] = ["defaults", "user", "project", "environment", "overrides"];
const SAMPLES: usize = 31;
const WARMUPS: usize = 3;

fn main() {
    let dir = scratch_dir();
    let paths = write_layers(&dir);
    let total_bytes: usize = paths
        .iter()
        .map(|p| std::fs::metadata(p).expect("layer file metadata").len() as usize)
        .sum();
    let documents = load_all(&paths);

    let production = merge_layers(&documents).expect("production merge");
    let leaf_count = production.leaf_origins().len();
    let single = SourceDocument::new(SourceOrigin::new("merged"), production.root().clone());
    let stems: Vec<PathBuf> = paths.iter().map(|p| p.with_extension("")).collect();

    println!("coconsole-config merge benchmark (07.11, median of {SAMPLES} samples)");
    println!(
        "files: {} layers, {total_bytes} bytes total, {leaf_count} merged leaves",
        paths.len()
    );

    let builtin = time_variant("builtin-single-build", || {
        let mut builder = config::Config::builder();
        for stem in &stems {
            let stem = stem.to_str().expect("utf-8 scratch path");
            builder =
                builder.add_source(config::File::with_name(stem).format(config::FileFormat::Toml));
        }
        builder.build().expect("built-in build")
    });
    let stamped_single = time_variant("stamped-single-layer-build", || {
        merge_layers(std::slice::from_ref(&single)).expect("single-layer merge")
    });
    let production_ms = time_variant("production-merge", || {
        merge_layers(&documents).expect("production merge")
    });
    let load_and_merge = time_variant("production-load-and-merge", || {
        let fresh = load_all(&paths);
        merge_layers(&fresh).expect("production merge")
    });

    let pct = |base: f64, value: f64| (value / base - 1.0) * 100.0;
    println!(
        "cumulative-history overhead (production-merge vs stamped-single-layer-build): {:+.1}%",
        pct(stamped_single, production_ms)
    );
    println!(
        "production-merge vs builtin-single-build: {:+.1}%",
        pct(builtin, production_ms)
    );
    println!(
        "end-to-end load+merge vs production-merge: {:.2} ms median",
        load_and_merge
    );

    let _ = std::fs::remove_dir_all(&dir);
}

fn time_variant<T, F: FnMut() -> T>(name: &str, mut run: F) -> f64 {
    for _ in 0..WARMUPS {
        std::hint::black_box(run());
    }
    let mut samples = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let start = Instant::now();
        std::hint::black_box(run());
        samples.push(start.elapsed().as_secs_f64() * 1_000.0);
    }
    samples.sort_by(|a, b| a.partial_cmp(b).expect("finite durations"));
    let median = samples[SAMPLES / 2];
    println!("{name}: {median:.3} ms median ({SAMPLES} samples)");
    median
}

fn scratch_dir() -> PathBuf {
    // Exclusive creation under an unpredictable name. A predictable
    // PID-derived path in the shared temp directory could be pre-created
    // as a symlink: `remove_dir_all` fails on a symlink, `create_dir_all`
    // succeeds through the link, and the layer writes would overwrite
    // files in the symlink target. `DirBuilder::create` fails when the
    // path already exists (including as a symlink), so a squatted name
    // simply retries with fresh randomness instead of writing through
    // an attacker-chosen path.
    loop {
        let dir =
            std::env::temp_dir().join(format!("coconsole-config-merge-bench-{}", random_suffix()));
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;

            builder.mode(0o700);
        }
        match builder.create(&dir) {
            Ok(()) => return dir,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => panic!("create scratch directory {}: {error}", dir.display()),
        }
    }
}

fn random_suffix() -> String {
    let mut suffix = [0u8; 16];
    #[cfg(unix)]
    {
        use std::io::Read;

        std::fs::File::open("/dev/urandom")
            .expect("open system random source")
            .read_exact(&mut suffix)
            .expect("read system random source");
    }
    #[cfg(not(unix))]
    {
        // `RandomState` keys are seeded from the OS random source, so
        // hashing fixed counters with a fresh state yields output an
        // attacker cannot predict. Exclusive creation above is the
        // actual guard; this only keeps names unguessable enough that
        // squatting misses.
        use std::hash::{BuildHasher, Hasher};

        let state = std::collections::hash_map::RandomState::new();
        for (index, chunk) in suffix.chunks_mut(8).enumerate() {
            let mut hasher = state.build_hasher();
            hasher.write_u64(index as u64);
            chunk.copy_from_slice(&hasher.finish().to_le_bytes());
        }
    }
    suffix.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::scratch_dir;

    #[test]
    fn scratch_dir_returns_a_fresh_directory_per_call() {
        let first = scratch_dir();
        let second = scratch_dir();
        assert_ne!(first, second);
        assert!(first.is_dir(), "first scratch directory must exist");
        assert!(second.is_dir(), "second scratch directory must exist");
        let _ = std::fs::remove_dir_all(&first);
        let _ = std::fs::remove_dir_all(&second);
    }

    #[cfg(unix)]
    #[test]
    fn scratch_dir_is_owner_only_on_unix() {
        use std::os::unix::fs::PermissionsExt;

        let dir = scratch_dir();
        let mode = std::fs::metadata(&dir)
            .expect("scratch directory metadata")
            .permissions()
            .mode()
            & 0o777;
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(mode, 0o700);
    }
}

fn load_all(paths: &[PathBuf]) -> Vec<SourceDocument> {
    paths
        .iter()
        .zip(LAYERS)
        .map(|(path, layer)| {
            TomlFileSource::with_label(layer, path)
                .load()
                .expect("layer file loads")
        })
        .collect()
}

/// Writes the five real layer files: a large defaults document with
/// broad tables/arrays, then four partials overriding slices of it.
fn write_layers(dir: &Path) -> Vec<PathBuf> {
    let mut defaults = String::from("tags=['default']\n");
    for section in 0..50 {
        defaults.push_str(&format!("[section_{section}]\n"));
        for key in 0..30 {
            defaults.push_str(&format!("key_{key}='value-{section}-{key}'\n"));
        }
        defaults.push_str(&format!(
            "numbers=[{section}, {}, {}]\n",
            section + 1,
            section + 2
        ));
    }
    let mut paths = Vec::new();
    let mut write = |name: &str, contents: &str| {
        let path = dir.join(name);
        std::fs::write(&path, contents).expect("write layer file");
        paths.push(path);
    };
    write("defaults.toml", &defaults);
    write(
        "user.toml",
        "tags=['user']\n[section_1]\nkey_0='user-1-0'\n[section_2]\nnumbers=[]\n",
    );
    write(
        "project.toml",
        "[section_3]\nkey_5='project-3-5'\n[section_4]\nkey_29='project-4-29'\n",
    );
    write(
        "environment.toml",
        "[section_5]\nkey_0='env-5-0'\n[section_6]\nkey_1='env-6-1'\n",
    );
    write("overrides.toml", "[section_7]\nkey_2='override-7-2'\n");
    debug_assert_eq!(paths.len(), LAYERS.len());
    paths
}
