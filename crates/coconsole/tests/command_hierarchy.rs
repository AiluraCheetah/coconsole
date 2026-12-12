//! Parser-neutral acceptance fixture for explicit hierarchy.

use coconsole::{CommandSet, Commands, RegistrationError, command};

#[command]
fn deploy() {
    panic!("composition and inspection must not run the handler");
}

#[command]
fn build() {}

#[path = "fixtures/hierarchy/console.rs"]
mod console;

// Render usage from the same validated names that resolve_path reads.
// This is fixture-only help, not a production parser or help renderer.
fn fixture_help(scope: &CommandSet, prefix: &str) -> Vec<String> {
    let mut routes = Vec::new();
    for name in scope.names() {
        let route = format!("{prefix} {name}");
        if let Some(children) = scope.subcommands(name) {
            routes.extend(fixture_help(children, &route));
        } else {
            routes.push(route);
        }
    }
    routes
}

#[test]
fn selects_canonical_paths_and_lists_help_in_registration_order() {
    // All three build entries remain separate, including the nested reuse.
    let scope = Commands::compose(console::register).unwrap();
    for path in [
        &["build"][..],
        &["project", "build"][..],
        &["project", "deploy"][..],
        &["project", "ci", "build"][..],
    ] {
        assert_eq!(scope.resolve_path(path).as_deref(), Some(path));
    }
    assert_eq!(scope.names().collect::<Vec<_>>(), ["build", "project"]);
    assert_eq!(
        scope
            .subcommands("project")
            .unwrap()
            .names()
            .collect::<Vec<_>>(),
        ["build", "deploy", "ci"],
    );
    assert_eq!(
        fixture_help(&scope, "app"),
        [
            "app build",
            "app project build",
            "app project deploy",
            "app project ci build"
        ],
    );
}

#[test]
fn rejects_invalid_routes_without_falling_back_to_another_scope() {
    // No leaf, misplaced leaf, nonexistent segment, and trailing segment.
    let scope = Commands::compose(console::register).unwrap();
    for path in [
        &[][..],
        &["deploy"][..],
        &["ci", "build"][..],
        &["project"][..],
        &["project", "ci"][..],
        &["project", "ci", "deploy"][..],
        &["project", "build", "deploy"][..],
        &["project build"][..],
    ] {
        assert_eq!(scope.resolve_path(path), None, "unexpected route {path:?}");
    }
    assert!(scope.subcommands("build").is_none());
}

#[test]
fn rejects_collisions_in_nested_scopes_with_canonical_ancestry() {
    // A group and a command cannot share a name at the same level.
    let error = Commands::compose(|commands| {
        commands.group("project", |commands| {
            commands.group("ci", |commands| {
                commands.register(build::COMMAND);
                commands.group("build", |commands| commands.register(deploy::COMMAND));
            });
        });
    })
    .unwrap_err();
    assert_eq!(
        error.to_string(),
        "group 'project': group 'ci': command spelling 'build' is shared by 'build' and 'build'"
    );
}

#[test]
fn rejects_duplicate_sibling_groups_instead_of_merging_them() {
    // Each group is valid alone, but both claim the same route.
    let error = Commands::compose(|commands| {
        commands.group("project", |commands| commands.register(build::COMMAND));
        commands.group("project", |commands| commands.register(deploy::COMMAND));
    })
    .unwrap_err();
    assert_eq!(
        error,
        RegistrationError::DuplicateSpelling {
            spelling: "project",
            first: "project",
            second: "project"
        }
    );
}

#[test]
fn rejects_group_names_that_are_not_single_non_option_tokens() {
    // Group names are route segments, never whitespace-delimited paths or flags.
    for name in ["", "build project", "--project", "project\u{0}"] {
        let error = Commands::compose(|commands| {
            commands.group(name, |commands| commands.register(build::COMMAND));
        })
        .unwrap_err();
        assert_eq!(error, RegistrationError::InvalidGroupName { name });
    }
}

#[test]
fn group_alias_resolves_to_the_canonical_route() {
    let scope = Commands::compose(|commands| {
        commands.group_with_aliases("standards", &["s"], |commands| {
            commands.register(build::COMMAND);
        });
    })
    .unwrap();
    assert_eq!(scope.names().collect::<Vec<_>>(), ["standards"]);
    assert_eq!(
        scope.resolve_path(&["s", "build"]).as_deref(),
        Some(&["standards", "build"][..])
    );
    assert_eq!(
        scope.resolve_path(&["standards", "build"]).as_deref(),
        Some(&["standards", "build"][..])
    );
    assert!(scope.subcommands("s").is_some());
}

#[test]
fn group_aliases_survive_repeated_composition_without_retained_storage() {
    // Aliases are owned by each resulting set: composing and dropping
    // many sets must leave the next set resolving its alias identically,
    // with no storage retained from earlier compositions.
    for _ in 0..64 {
        let scope = Commands::compose(|commands| {
            commands.group_with_aliases("standards", &["s"], |commands| {
                commands.register(build::COMMAND);
            });
        })
        .unwrap();
        assert_eq!(
            scope.resolve_path(&["s", "build"]).as_deref(),
            Some(&["standards", "build"][..])
        );
    }
}

#[test]
fn group_alias_colliding_with_a_sibling_spelling_is_rejected() {
    let error = Commands::compose(|commands| {
        commands.group_with_aliases("standards", &["s"], |commands| {
            commands.register(build::COMMAND);
        });
        commands.group("s", |commands| commands.register(deploy::COMMAND));
    })
    .unwrap_err();
    assert_eq!(
        error,
        RegistrationError::DuplicateSpelling {
            spelling: "s",
            first: "standards",
            second: "s"
        }
    );
}

#[test]
fn group_aliases_must_be_single_non_option_tokens() {
    for aliases in [&[""][..], &["s t"][..], &["--s"][..]] {
        let error = Commands::compose(|commands| {
            commands.group_with_aliases("standards", aliases, |commands| {
                commands.register(build::COMMAND);
            });
        })
        .unwrap_err();
        assert_eq!(
            error,
            RegistrationError::InvalidGroupName { name: aliases[0] }
        );
    }
}
