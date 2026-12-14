//! Native application path resolution (07.14).
//!
//! One thin resolver computes where the user and project
//! configuration layers live, and how each location was decided:
//!
//! - **Convention** (no declared path): the user location is the
//!   platform config directory (`dirs::config_dir()`) plus the
//!   application slug from the core [`ApplicationIdentity`]; the
//!   project location is the current directory.
//! - **Declared**: a developer-declared absolute path, or one
//!   relative to the current working directory, replaces the
//!   convention.
//! - **Explicit**: an explicit load parameter replaces the declared
//!   or conventional location; it does not add a layer.
//!
//! There is deliberately no upward discovery from the current
//! directory (rejected in the Stage 07 plan): a relative declared or
//! explicit path resolves against the captured current directory
//! only. When the platform reports no config directory and no
//! declared or explicit path covers the user layer, the user
//! location resolves to `None` — the decided "no user layer"
//! outcome — never to an error.
//!
//! The resolver is pure path computation: it reads no filesystem
//! entries, so resolved paths need not exist, and it performs no
//! normalization or canonicalization beyond prepending the captured
//! current directory to a relative path. Roots are captured at
//! construction; construct the resolver at load time so relative
//! paths resolve against the then-current directory. Tests inject
//! both roots with [`PathResolver::with_roots`], so fixtures never
//! touch the developer's real config directory or working directory.
//! This module is the only place in the crate that names `dirs`.

use std::path::{Path, PathBuf};

use coconsole_core::ApplicationIdentity;

/// How a [`ResolvedLocation`] was decided.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LocationOrigin {
    /// Nothing was declared: the platform convention applied (a
    /// directory: config root plus slug for the user layer, the
    /// current directory for the project layer).
    Convention,
    /// A developer-declared path replaced the convention.
    Declared,
    /// An explicit load parameter replaced the declared or
    /// conventional location.
    Explicit,
}

/// One resolved configuration location: the path, plus how it was
/// decided.
///
/// A [`LocationOrigin::Convention`] result is a directory; a
/// declared or explicit result is that exact path, made absolute
/// against the captured current directory when it was relative. The
/// layer owners (07.06/07.07) choose the settings file name inside a
/// conventional directory; this resolver never invents one.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResolvedLocation {
    path: PathBuf,
    origin: LocationOrigin,
}

impl ResolvedLocation {
    /// The resolved path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// How the path was decided.
    pub const fn origin(&self) -> LocationOrigin {
        self.origin
    }

    /// Consumes the location, returning only its path.
    pub fn into_path(self) -> PathBuf {
        self.path
    }
}

/// Resolves user and project configuration locations for one
/// application.
///
/// ```rust
/// use std::path::{Path, PathBuf};
/// use coconsole_core::ApplicationIdentity;
/// use coconsole_config::{LocationOrigin, PathResolver};
///
/// let resolver = PathResolver::with_roots(
///     ApplicationIdentity::new("my-app"),
///     Some(PathBuf::from("/tmp/config")),
///     Path::new("/work/project"),
/// );
/// let user = resolver
///     .user_location(Some(Path::new("conf/user.toml")), None)
///     .expect("a declared path needs no config directory");
/// assert_eq!(user.path(), Path::new("/work/project/conf/user.toml"));
/// assert_eq!(user.origin(), LocationOrigin::Declared);
/// ```
#[derive(Clone, Debug)]
pub struct PathResolver {
    identity: ApplicationIdentity,
    config_root: Option<PathBuf>,
    cwd: PathBuf,
}

impl PathResolver {
    /// A resolver over the live platform roots: `dirs::config_dir()`
    /// for the user convention (`None` when the platform reports no
    /// config directory) and the current directory at construction
    /// time for the project convention and relative paths. When the
    /// current directory cannot be determined, `"."` is captured
    /// instead, leaving relative resolution to the operating system
    /// at access time. Construct at load time: roots are captured,
    /// not re-read per resolution.
    pub fn new(identity: ApplicationIdentity) -> Self {
        Self {
            identity,
            config_root: dirs::config_dir(),
            cwd: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        }
    }

    /// A resolver over explicit roots, for tests and for sandboxed
    /// or embedded use: `config_root` replaces the platform config
    /// directory (`None` means the platform reported none, so the
    /// user convention yields no user layer) and `cwd` replaces the
    /// current directory as the base for the project convention and
    /// every relative declared or explicit path.
    pub fn with_roots(
        identity: ApplicationIdentity,
        config_root: Option<PathBuf>,
        cwd: impl AsRef<Path>,
    ) -> Self {
        Self {
            identity,
            config_root,
            cwd: cwd.as_ref().to_path_buf(),
        }
    }

    /// The application identity whose name is the user-layer slug.
    pub fn identity(&self) -> &ApplicationIdentity {
        &self.identity
    }

    /// The user-layer location: `explicit`, else `declared`, else
    /// the convention (config root plus application slug).
    ///
    /// Returns `None` — the decided "no user layer" outcome, not an
    /// error — only when the convention is needed and no config root
    /// is available. A declared or explicit path resolves regardless
    /// of config-root availability.
    pub fn user_location(
        &self,
        declared: Option<&Path>,
        explicit: Option<&Path>,
    ) -> Option<ResolvedLocation> {
        let convention = self
            .config_root
            .as_ref()
            .map(|root| root.join(self.identity.name()));
        self.resolve(declared, explicit, convention)
    }

    /// The project-layer location: `explicit`, else `declared`,
    /// else the convention (the captured current directory). The
    /// project layer always resolves; there is no upward search for
    /// a project root.
    pub fn project_location(
        &self,
        declared: Option<&Path>,
        explicit: Option<&Path>,
    ) -> ResolvedLocation {
        let convention = Some(self.cwd.clone());
        // The project convention is always present, so resolution
        // cannot fall through to `None`.
        self.resolve(declared, explicit, convention)
            .expect("project convention is always available")
    }

    fn resolve(
        &self,
        declared: Option<&Path>,
        explicit: Option<&Path>,
        convention: Option<PathBuf>,
    ) -> Option<ResolvedLocation> {
        if let Some(explicit) = explicit {
            return Some(ResolvedLocation {
                path: self.absolutize(explicit),
                origin: LocationOrigin::Explicit,
            });
        }
        if let Some(declared) = declared {
            return Some(ResolvedLocation {
                path: self.absolutize(declared),
                origin: LocationOrigin::Declared,
            });
        }
        convention.map(|path| ResolvedLocation {
            path,
            origin: LocationOrigin::Convention,
        })
    }

    /// Makes `path` absolute against the captured current
    /// directory, verbatim: an absolute path is used as written and
    /// a relative path gets the cwd prepended with no normalization
    /// of `.`/`..` segments. A Windows drive-relative path
    /// (`C:config\app.toml`) is not absolute, yet `Path::push` would
    /// discard the captured cwd for it (a prefix replaces the
    /// buffer), so only its remaining components are appended. A
    /// rooted path without a prefix (`\config\app.toml`) keeps the
    /// standard `join` behavior: it resolves on the captured cwd's
    /// drive.
    fn absolutize(&self, path: &Path) -> PathBuf {
        if path.is_absolute() {
            return path.to_path_buf();
        }
        #[cfg(windows)]
        {
            let mut components = path.components();
            if matches!(components.next(), Some(std::path::Component::Prefix(_))) {
                let mut resolved = self.cwd.clone();
                for component in components {
                    resolved.push(component.as_os_str());
                }
                return resolved;
            }
        }
        self.cwd.join(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolver() -> PathResolver {
        PathResolver::with_roots(
            ApplicationIdentity::new("my-app"),
            Some(PathBuf::from("/config")),
            Path::new("/work/project"),
        )
    }

    #[test]
    fn user_location_should_use_config_root_plus_slug_by_convention() {
        let resolved = resolver().user_location(None, None).expect("user layer");
        assert_eq!(resolved.path(), Path::new("/config/my-app"));
        assert_eq!(resolved.origin(), LocationOrigin::Convention);
    }

    #[test]
    fn project_location_should_use_cwd_by_convention_without_slug() {
        let resolved = resolver().project_location(None, None);
        assert_eq!(resolved.path(), Path::new("/work/project"));
        assert_eq!(resolved.origin(), LocationOrigin::Convention);
    }

    #[test]
    fn declared_absolute_path_should_replace_convention_as_written() {
        let resolved = resolver()
            .user_location(Some(Path::new("/elsewhere/user.toml")), None)
            .expect("user layer");
        assert_eq!(resolved.path(), Path::new("/elsewhere/user.toml"));
        assert_eq!(resolved.origin(), LocationOrigin::Declared);
    }

    #[test]
    fn declared_relative_path_should_resolve_against_cwd_not_config_root() {
        let resolved = resolver()
            .user_location(Some(Path::new("conf/user.toml")), None)
            .expect("user layer");
        assert_eq!(resolved.path(), Path::new("/work/project/conf/user.toml"));
        assert_eq!(resolved.origin(), LocationOrigin::Declared);
    }

    #[test]
    fn explicit_path_should_replace_declared_then_convention() {
        let resolver = resolver();
        let declared = Path::new("conf/declared.toml");
        let explicit = Path::new("conf/explicit.toml");

        let with_declared = resolver
            .user_location(Some(declared), Some(explicit))
            .expect("user layer");
        let project = resolver.project_location(Some(declared), Some(explicit));
        let convention_only = resolver.user_location(None, Some(explicit));

        assert_eq!(
            with_declared.path(),
            Path::new("/work/project/conf/explicit.toml")
        );
        assert_eq!(with_declared.origin(), LocationOrigin::Explicit);
        assert_eq!(project, with_declared);
        assert_eq!(convention_only.expect("user layer"), with_declared);
    }

    #[test]
    fn user_location_should_be_none_when_config_dir_unavailable_and_nothing_declared() {
        let resolver = PathResolver::with_roots(
            ApplicationIdentity::new("my-app"),
            None,
            Path::new("/work/project"),
        );
        assert_eq!(resolver.user_location(None, None), None);
        // The project convention does not depend on the config root.
        let project = resolver.project_location(None, None);
        assert_eq!(project.path(), Path::new("/work/project"));
    }

    #[test]
    fn declared_and_explicit_paths_should_resolve_when_config_dir_unavailable() {
        let resolver = PathResolver::with_roots(
            ApplicationIdentity::new("my-app"),
            None,
            Path::new("/work/project"),
        );
        let declared = resolver
            .user_location(Some(Path::new("conf/user.toml")), None)
            .expect("user layer");
        assert_eq!(declared.origin(), LocationOrigin::Declared);
        let explicit = resolver
            .user_location(None, Some(Path::new("/elsewhere/only.toml")))
            .expect("user layer");
        assert_eq!(explicit.path(), Path::new("/elsewhere/only.toml"));
        assert_eq!(explicit.origin(), LocationOrigin::Explicit);
    }

    #[test]
    fn relative_resolution_should_not_search_parent_directories() {
        // The declared path resolves against the cwd exactly,
        // however deep it is: no upward discovery toward a parent.
        let resolver = PathResolver::with_roots(
            ApplicationIdentity::new("my-app"),
            Some(PathBuf::from("/config")),
            Path::new("/work/project/deep/nested"),
        );
        let resolved = resolver.project_location(Some(Path::new("local.toml")), None);
        assert_eq!(
            resolved.path(),
            Path::new("/work/project/deep/nested/local.toml")
        );
    }

    #[test]
    fn slug_should_be_the_identity_name_verbatim() {
        let resolver = PathResolver::with_roots(
            ApplicationIdentity::new("other-tool"),
            Some(PathBuf::from("/config")),
            Path::new("/work/project"),
        );
        let resolved = resolver.user_location(None, None).expect("user layer");
        assert_eq!(resolved.path(), Path::new("/config/other-tool"));
        assert_eq!(resolver.identity().name(), "other-tool");
    }

    #[cfg(windows)]
    #[test]
    fn drive_relative_declared_path_should_resolve_against_captured_cwd() {
        // `C:conf\app.toml` has a prefix but no root: `is_absolute`
        // is false, and a plain `join` would discard the captured
        // cwd (on another drive here) entirely.
        let resolver = PathResolver::with_roots(
            ApplicationIdentity::new("my-app"),
            Some(PathBuf::from(r"D:\config")),
            Path::new(r"D:\work\project"),
        );
        let resolved = resolver.project_location(Some(Path::new(r"C:conf\app.toml")), None);
        assert_eq!(resolved.path(), Path::new(r"D:\work\project\conf\app.toml"));
        assert_eq!(resolved.origin(), LocationOrigin::Declared);
    }

    #[cfg(windows)]
    #[test]
    fn rooted_declared_path_should_resolve_on_captured_cwd_drive() {
        // `\conf\app.toml` has a root but no prefix: standard `join`
        // keeps the root and takes the drive from the captured cwd,
        // so the result is absolute and deterministic.
        let resolver = PathResolver::with_roots(
            ApplicationIdentity::new("my-app"),
            Some(PathBuf::from(r"D:\config")),
            Path::new(r"D:\work\project"),
        );
        let resolved = resolver.user_location(Some(Path::new(r"\conf\app.toml")), None);
        let resolved = resolved.expect("user layer");
        assert_eq!(resolved.path(), Path::new(r"D:\conf\app.toml"));
        assert_eq!(resolved.origin(), LocationOrigin::Declared);
    }
}
