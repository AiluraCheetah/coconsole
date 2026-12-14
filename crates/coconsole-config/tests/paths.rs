//! 07.14 path resolution tests: conventional, declared, and explicit
//! locations for the user and project layers, driven through the public
//! resolver API with injected roots. Injection is the test-time root
//! mechanism 07.23 fixtures build on: every resolver here is built with
//! `with_roots`, so no test touches the developer's real config
//! directory or current directory.

mod common;

use std::path::{Path, PathBuf};

use coconsole_config::{LocationOrigin, PathResolver};
use coconsole_core::ApplicationIdentity;
use common::TestDir;

fn identity() -> ApplicationIdentity {
    ApplicationIdentity::new("my-app")
}

/// A resolver over a temp config root and a temp working directory:
/// neither root is the developer's real one.
fn temp_resolver() -> (TestDir, TestDir, PathResolver) {
    let config_root = TestDir::new("paths-config-root");
    let cwd = TestDir::new("paths-cwd");
    let resolver = PathResolver::with_roots(
        identity(),
        Some(config_root.path().to_path_buf()),
        cwd.path(),
    );
    (config_root, cwd, resolver)
}

#[test]
fn user_location_should_use_config_root_plus_slug_when_nothing_declared() {
    let (config_root, _cwd, resolver) = temp_resolver();

    let resolved = resolver
        .user_location(None, None)
        .expect("injected config root yields a user location");

    assert_eq!(resolved.path(), config_root.path().join("my-app").as_path());
    assert_eq!(resolved.origin(), LocationOrigin::Convention);
}

#[test]
fn project_location_should_use_current_directory_when_nothing_declared() {
    let (_config_root, cwd, resolver) = temp_resolver();

    let resolved = resolver.project_location(None, None);

    assert_eq!(resolved.path(), cwd.path());
    assert_eq!(resolved.origin(), LocationOrigin::Convention);
}

#[test]
fn user_location_should_use_declared_absolute_path_instead_of_convention() {
    let dir = TestDir::new("paths-declared-absolute");
    let declared = dir.path().join("elsewhere.toml");
    let (_config_root, _cwd, resolver) = temp_resolver();

    let resolved = resolver
        .user_location(Some(declared.as_path()), None)
        .expect("declared path yields a user location");

    assert_eq!(resolved.path(), declared.as_path());
    assert_eq!(resolved.origin(), LocationOrigin::Declared);
}

#[test]
fn declared_relative_path_should_resolve_against_current_directory() {
    let (_config_root, cwd, resolver) = temp_resolver();
    let relative = Path::new("conf/local.toml");

    let user = resolver
        .user_location(Some(relative), None)
        .expect("declared relative path yields a user location");
    let project = resolver.project_location(Some(relative), None);

    assert_eq!(user.path(), cwd.path().join("conf/local.toml").as_path());
    assert_eq!(user.origin(), LocationOrigin::Declared);
    assert_eq!(project.path(), cwd.path().join("conf/local.toml").as_path());
    assert_eq!(project.origin(), LocationOrigin::Declared);
}

#[test]
fn explicit_path_should_replace_declared_and_conventional_locations() {
    let (_config_root, cwd, resolver) = temp_resolver();
    let declared = Path::new("conf/declared.toml");
    let explicit = Path::new("conf/explicit.toml");

    let user = resolver
        .user_location(Some(declared), Some(explicit))
        .expect("explicit path yields a user location");
    let project = resolver.project_location(Some(declared), Some(explicit));
    let convention_only = resolver.user_location(None, Some(explicit));

    assert_eq!(user.path(), cwd.path().join("conf/explicit.toml").as_path());
    assert_eq!(user.origin(), LocationOrigin::Explicit);
    assert_eq!(
        project.path(),
        cwd.path().join("conf/explicit.toml").as_path()
    );
    assert_eq!(project.origin(), LocationOrigin::Explicit);
    assert_eq!(
        convention_only.expect("explicit path yields a user location"),
        user
    );
}

#[test]
fn explicit_absolute_path_should_be_used_as_written() {
    let dir = TestDir::new("paths-explicit-absolute");
    let explicit = dir.path().join("only.toml");
    let (_config_root, _cwd, resolver) = temp_resolver();

    let resolved = resolver.project_location(None, Some(explicit.as_path()));

    assert_eq!(resolved.path(), explicit.as_path());
    assert_eq!(resolved.origin(), LocationOrigin::Explicit);
}

#[test]
fn user_location_should_report_no_user_layer_when_config_dir_unavailable() {
    let cwd = TestDir::new("paths-unavailable-cwd");
    let resolver = PathResolver::with_roots(identity(), None, cwd.path());

    assert_eq!(resolver.user_location(None, None), None);
    // The project layer is unaffected: its convention is the cwd.
    let project = resolver.project_location(None, None);
    assert_eq!(project.path(), cwd.path());
    assert_eq!(project.origin(), LocationOrigin::Convention);
}

#[test]
fn user_location_should_still_resolve_declared_path_when_config_dir_unavailable() {
    let cwd = TestDir::new("paths-unavailable-declared-cwd");
    let declared: PathBuf = PathBuf::from("conf/user.toml");
    let resolver = PathResolver::with_roots(identity(), None, cwd.path());

    let resolved = resolver
        .user_location(Some(declared.as_path()), None)
        .expect("declared path does not need a config root");

    assert_eq!(resolved.path(), cwd.path().join("conf/user.toml").as_path());
    assert_eq!(resolved.origin(), LocationOrigin::Declared);
}

#[test]
fn resolver_should_keep_the_identity_it_was_built_from() {
    let (_config_root, _cwd, resolver) = temp_resolver();

    assert_eq!(resolver.identity(), &identity());
}
