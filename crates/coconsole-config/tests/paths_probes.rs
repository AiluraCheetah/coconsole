//! Independent verifier probes for 07.14 (#102), derived from the spec
//! text, not from the writer's tests. Landed as durable regression
//! coverage for the path resolver contract.

use std::path::{Path, PathBuf};

use coconsole_config::{LocationOrigin, PathResolver};
use coconsole_core::ApplicationIdentity;

fn resolver(config_root: Option<&str>, cwd: &str) -> PathResolver {
    PathResolver::with_roots(
        ApplicationIdentity::new("slug-app"),
        config_root.map(PathBuf::from),
        Path::new(cwd),
    )
}

// ---- S1: convention + no upward discovery --------------------------------

#[test]
fn s1_convention_is_config_root_plus_slug_for_user_and_cwd_for_project() {
    let resolver = resolver(Some("/cfg"), "/work/deep");
    let user = resolver.user_location(None, None).expect("user layer");
    assert_eq!(user.path(), Path::new("/cfg/slug-app"));
    assert_eq!(user.origin(), LocationOrigin::Convention);
    let project = resolver.project_location(None, None);
    assert_eq!(project.path(), Path::new("/work/deep"));
    assert_eq!(project.origin(), LocationOrigin::Convention);
}

#[test]
fn s1_relative_declared_path_never_searches_ancestors() {
    let resolved =
        resolver(Some("/cfg"), "/a/b/c/d").project_location(Some(Path::new("cfg.toml")), None);
    assert_eq!(resolved.path(), Path::new("/a/b/c/d/cfg.toml"));
}

// ---- S2: declared replaces convention; relative against cwd --------------

#[test]
fn s2_declared_absolute_is_used_verbatim_without_normalization() {
    let declared = Path::new("/abs/../weird/./file.toml");
    let user = resolver(Some("/cfg"), "/w/p")
        .user_location(Some(declared), None)
        .expect("user layer");
    assert_eq!(user.path(), declared);
    assert_eq!(user.origin(), LocationOrigin::Declared);
    let project = resolver(Some("/cfg"), "/w/p").project_location(Some(declared), None);
    assert_eq!(project.path(), declared);
    assert_eq!(project.origin(), LocationOrigin::Declared);
}

#[test]
fn s2_declared_relative_is_cwd_prefixed_verbatim_including_dotdot() {
    let resolved = resolver(Some("/cfg"), "/w/p")
        .user_location(Some(Path::new("../x/y.toml")), None)
        .expect("user layer");
    assert_eq!(resolved.path(), Path::new("/w/p/../x/y.toml"));
    assert_eq!(resolved.origin(), LocationOrigin::Declared);
}

#[test]
fn s2_empty_declared_path_counts_as_declared() {
    // Observation pinned: an empty declared path is `Some("")`, so it
    // counts as declared: cwd.join("") == "/w/p/" with origin Declared.
    let resolved = resolver(Some("/cfg"), "/w/p")
        .user_location(Some(Path::new("")), None)
        .expect("user layer");
    assert_eq!(resolved.path(), Path::new("/w/p/"));
    assert_eq!(resolved.origin(), LocationOrigin::Declared);
}

// ---- S3: explicit replaces declared/convention, no extra layer -----------

#[test]
fn s3_explicit_replaces_declared_and_conventional_single_location() {
    let resolver = resolver(Some("/cfg"), "/w/p");
    let declared = Path::new("/declared.toml");
    let explicit = Path::new("/explicit.toml");
    let user = resolver
        .user_location(Some(declared), Some(explicit))
        .expect("user layer");
    assert_eq!(user.path(), explicit);
    assert_eq!(user.origin(), LocationOrigin::Explicit);
    let project = resolver.project_location(Some(declared), Some(explicit));
    assert_eq!(project.path(), explicit);
    assert_eq!(project.origin(), LocationOrigin::Explicit);
    let convention_only = resolver
        .user_location(None, Some(explicit))
        .expect("user layer");
    assert_eq!(convention_only.path(), explicit);
    assert_eq!(convention_only.origin(), LocationOrigin::Explicit);
}

// ---- S4: unavailable config dir -> no user layer, not an error -----------

#[test]
fn s4_unavailable_config_root_yields_no_user_layer_but_other_inputs_resolve() {
    let resolver = resolver(None, "/w/p");
    assert_eq!(resolver.user_location(None, None), None);
    assert!(
        resolver
            .user_location(Some(Path::new("d.toml")), None)
            .is_some()
    );
    assert!(
        resolver
            .user_location(None, Some(Path::new("/e.toml")))
            .is_some()
    );
    let project = resolver.project_location(None, None);
    assert_eq!(project.path(), Path::new("/w/p"));
    assert_eq!(project.origin(), LocationOrigin::Convention);
}

// ---- S5: injected roots are the only roots used --------------------------

#[test]
fn s5_injected_roots_are_the_only_roots_used() {
    let base = std::env::temp_dir().join("verifier-102-injected");
    let resolver = PathResolver::with_roots(
        ApplicationIdentity::new("slug-app"),
        Some(base.join("config")),
        base.join("cwd"),
    );
    let user = resolver.user_location(None, None).expect("user layer");
    assert_eq!(user.path(), base.join("config").join("slug-app"));
    let project = resolver.project_location(None, None);
    assert_eq!(project.path(), base.join("cwd"));
    // Nothing resolved may sit under the process environment's real
    // roots (guarded so a sandbox whose temp dir lives under HOME or
    // XDG_CONFIG_HOME cannot flake this probe).
    for var in ["XDG_CONFIG_HOME", "HOME"] {
        if let Some(real) = std::env::var_os(var) {
            let real = PathBuf::from(real);
            if !base.starts_with(&real) {
                assert!(
                    !user.path().starts_with(&real),
                    "user path {user:?} must not be under real root {real:?}"
                );
            }
        }
    }
}

#[test]
fn s5_relative_injected_config_root_is_kept_verbatim() {
    let user = resolver(Some("rel/config"), "/w/p")
        .user_location(None, None)
        .expect("user layer");
    assert_eq!(user.path(), Path::new("rel/config/slug-app"));
    assert_eq!(user.origin(), LocationOrigin::Convention);
}

// ---- S7: slug from ApplicationIdentity; project ignores it ---------------

#[test]
fn s7_slug_is_identity_name_verbatim_and_project_ignores_slug() {
    let resolver = PathResolver::with_roots(
        ApplicationIdentity::new("Weird Name.v2"),
        Some(PathBuf::from("/cfg")),
        Path::new("/w/p"),
    );
    let user = resolver.user_location(None, None).expect("user layer");
    assert_eq!(user.path(), Path::new("/cfg/Weird Name.v2"));
    assert_eq!(resolver.identity().name(), "Weird Name.v2");
    assert_eq!(
        resolver.project_location(None, None).path(),
        Path::new("/w/p")
    );
}

#[test]
fn s7_identity_is_not_sanitized_as_a_path_component() {
    // Observation pinned: the slug is verbatim, so path-like names are
    // not sanitized; ".." escapes the conventional directory when opened.
    let dotdot = PathResolver::with_roots(
        ApplicationIdentity::new(".."),
        Some(PathBuf::from("/cfg")),
        Path::new("/w/p"),
    );
    assert_eq!(
        dotdot.user_location(None, None).expect("user layer").path(),
        Path::new("/cfg/..")
    );
    let nested = PathResolver::with_roots(
        ApplicationIdentity::new("a/b"),
        Some(PathBuf::from("/cfg")),
        Path::new("/w/p"),
    );
    assert_eq!(
        nested.user_location(None, None).expect("user layer").path(),
        Path::new("/cfg/a/b")
    );
    // An absolute identity replaces the config root in Path::join.
    let absolute = PathResolver::with_roots(
        ApplicationIdentity::new("/abs"),
        Some(PathBuf::from("/cfg")),
        Path::new("/w/p"),
    );
    assert_eq!(
        absolute
            .user_location(None, None)
            .expect("user layer")
            .path(),
        Path::new("/abs")
    );
}

// ---- live roots: PathResolver::new over the real dirs crate --------------

#[test]
fn live_new_uses_the_platform_config_dir_and_process_cwd() {
    let resolver = PathResolver::new(ApplicationIdentity::new("slug-app"));
    if let Some(user) = resolver.user_location(None, None) {
        assert_eq!(user.origin(), LocationOrigin::Convention);
        assert!(
            user.path().ends_with("slug-app"),
            "observed: {:?}",
            user.path()
        );
        if cfg!(target_os = "linux") {
            if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| {
                let path = PathBuf::from(v);
                path.is_absolute()
            }) {
                assert_eq!(user.path(), PathBuf::from(xdg).join("slug-app"));
            } else if let Some(home) = std::env::var_os("HOME") {
                assert_eq!(
                    user.path(),
                    PathBuf::from(home).join(".config").join("slug-app")
                );
            }
        }
    }
    assert_eq!(
        resolver.project_location(None, None).path(),
        std::env::current_dir().expect("cwd")
    );
}
