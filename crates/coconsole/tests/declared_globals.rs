//! Public console composition rejects invalid global declarations before parsing.

use coconsole::{Args, Commands, RegistrationError, command, console};

#[derive(Args)]
struct Shared {
    #[flag(short = 'v', aliases = ["loud"])]
    verbose: bool,
}

#[command]
fn same_name(#[flag] verbose: bool, #[globals] globals: Shared) {
    assert!(verbose && globals.verbose);
}

#[command]
fn same_short(#[flag(short = 'v')] local: bool) {
    assert!(local);
}

#[derive(Args)]
struct LocalArgs {
    #[flag]
    loud: bool,
}

#[command]
fn same_alias(#[args] local: LocalArgs) {
    assert!(local.loud);
}

#[console(globals = Shared)]
fn names(comm: &mut Commands) {
    comm.register(same_name::COMMAND);
}

#[console(globals = Shared)]
fn shorts(comm: &mut Commands) {
    comm.register(same_short::COMMAND);
}

#[console(globals = Shared)]
fn aliases(comm: &mut Commands) {
    comm.register(same_alias::COMMAND);
}

#[test]
fn rejects_inherited_long_short_and_alias_collisions_before_parsing() {
    for (register, name) in [
        (names as fn(&mut Commands), "same-name"),
        (shorts, "same-short"),
        (aliases, "same-alias"),
    ] {
        assert!(matches!(
            Commands::compose(register),
            Err(RegistrationError::GlobalOptionCollision { command: Some(command), .. }) if command == name
        ));
    }
}

#[test]
fn there_is_only_one_global_declaration_at_the_console_root() {
    assert!(matches!(
        Commands::compose(|commands| {
            names(commands);
            shorts(commands);
        }),
        Err(RegistrationError::DuplicateGlobalGroup)
    ));

    assert!(matches!(
        Commands::compose(|commands| commands.group("project", names)),
        Err(RegistrationError::InGroup { source, .. })
            if *source == RegistrationError::NestedGlobalGroup
    ));
}
