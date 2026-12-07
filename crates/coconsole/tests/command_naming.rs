//! The public command attribute and existing registration path share one identity.

use coconsole::{Commands, RegistrationError, command};

#[command(name = "deploy", aliases = ["ship"])]
fn deploy_project() {}

#[command]
fn regular_command() {}

#[command(name = "bad", aliases = ["-bad"])]
fn invalid_alias() {}

// These declarations belong to composition; they reuse the original function.
#[command(reuse = deploy_project, name = "release")]
struct Release;
#[command(reuse = regular_command, name = "ship")]
struct Colliding;
#[command(reuse = deploy_project, name = "ship")]
struct AliasCollision;
#[command(reuse = deploy_project, name = "two words")]
struct Invalid;

#[test]
fn names_and_resolution_use_the_effective_identity() {
    let commands = Commands::compose(|commands| {
        commands.group("one", |scope| {
            scope.register(deploy_project::COMMAND);
            scope.register(regular_command::COMMAND);
        });
        commands.group("two", |scope| {
            scope.register(Release::COMMAND);
        });
    })
    .unwrap();

    let one = commands.subcommands("one").unwrap();
    assert_eq!(
        one.names().collect::<Vec<_>>(),
        ["deploy", "regular-command"]
    );
    assert_eq!(one.resolve("ship"), Some("deploy"));
    assert_eq!(one.resolve("deploy-project"), None);
    assert_eq!(
        commands.resolve_path(&["two", "ship"]),
        Some(vec!["two", "release"])
    );
    assert_eq!(commands.resolve_path(&["two", "deploy"]), None);
}

#[test]
fn collisions_and_invalid_spellings_are_rejected_before_lookup() {
    assert!(matches!(
        Commands::compose(|scope| {
            scope.register(deploy_project::COMMAND);
            scope.register(Colliding::COMMAND);
        }),
        Err(RegistrationError::DuplicateSpelling {
            spelling: "ship",
            ..
        })
    ));
    assert!(matches!(
        Commands::compose(|scope| scope.register(AliasCollision::COMMAND)),
        Err(RegistrationError::DuplicateSpelling {
            spelling: "ship",
            ..
        })
    ));
    assert!(matches!(
        Commands::compose(|scope| scope.register(Invalid::COMMAND)),
        Err(RegistrationError::InvalidCommandSpelling {
            spelling: "two words",
            ..
        })
    ));
    assert!(matches!(
        Commands::compose(|scope| scope.register(invalid_alias::COMMAND)),
        Err(RegistrationError::InvalidCommandSpelling {
            spelling: "-bad",
            ..
        })
    ));
}
