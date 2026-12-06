//! Isolated metadata consumer; no annotation syntax or registry is introduced.
//! Reproduce with `cargo test -p coconsole --test command_names --locked`.

use coconsole::{
    __internal::{CommandMetadata, CommandName, validate_command_spellings},
    command,
};

#[command]
fn build_project() -> &'static str {
    "build"
}

#[command]
fn inspect_project() -> &'static str {
    "inspect"
}

fn routes<'a>(scope: &'a [CommandMetadata<'_>], token: &str) -> Result<Option<&'a str>, String> {
    validate_command_spellings(scope).map_err(|collision| {
        format!(
            "'{}' is shared by '{}' and '{}'",
            collision.spelling.as_str(),
            collision.first.as_str(),
            collision.second.as_str()
        )
    })?;
    Ok(scope
        .iter()
        .map(CommandMetadata::identity)
        .find(|identity| identity.matches(token))
        .map(|identity| identity.effective_name().as_str()))
}

fn help(scope: &[CommandMetadata<'_>]) -> Vec<String> {
    scope
        .iter()
        .map(|command| {
            let identity = command.identity();
            let mut line = identity.effective_name().as_str().to_owned();
            for alias in identity.aliases() {
                line.push_str(", ");
                line.push_str(alias.as_str());
            }
            line
        })
        .collect()
}

#[test]
fn registration_overrides_annotation_and_inference_without_creating_aliases() {
    let descriptor = build_project::COMMAND.__typed();
    let declaration = *descriptor.declaration().meta();
    // Exercise the real macro's inference, then apply explicit source and registration choices.
    assert_eq!(
        declaration.identity().effective_name().as_str(),
        "build-project"
    );
    let annotation = CommandName::new("build");
    let declared = declaration.resolve_names(Some(annotation), None, None);
    assert_eq!(declared.identity().effective_name().as_str(), "build");
    assert!(declared.identity().aliases().is_empty());

    // Registration can borrow configuration-owned text; it need not be static.
    let registered_name = String::from("compile");
    let alias = [CommandName::new("c")];
    let registered = declaration.resolve_names(
        Some(annotation),
        Some(CommandName::new(&registered_name)),
        Some(&alias),
    );
    assert_eq!(
        registered.identity().declared_name().as_str(),
        "build_project"
    );
    assert_eq!(registered.inputs(), declaration.inputs());
    assert_eq!(registered.schema_version(), declaration.schema_version());
    assert_eq!(help(&[registered]), ["compile, c"]);
    assert_eq!(routes(&[registered], "compile").unwrap(), Some("compile"));
    assert_eq!(routes(&[registered], "c").unwrap(), Some("compile"));
    assert_eq!(routes(&[registered], "build").unwrap(), None);
    assert_eq!(routes(&[registered], "build-project").unwrap(), None);
}

#[test]
fn renaming_preserves_declared_aliases_without_creating_new_ones() {
    let declaration = *build_project::COMMAND.__typed().declaration().meta();
    let aliases = [CommandName::new("b")];
    let annotated =
        declaration.resolve_names(Some(CommandName::new("build")), None, Some(&aliases));
    // A registration name override alone does not discard an existing explicit alias.
    let registered = annotated.resolve_names(None, Some(CommandName::new("compile")), None);
    assert_eq!(help(&[registered]), ["compile, b"]);
    assert_eq!(routes(&[registered], "b").unwrap(), Some("compile"));
    assert_eq!(routes(&[registered], "build").unwrap(), None);
}

#[test]
fn collisions_fail_before_lookup_while_independent_scopes_can_reuse_names() {
    let build = *build_project::COMMAND.__typed().declaration().meta();
    let inspect = *inspect_project::COMMAND.__typed().declaration().meta();
    let renamed = build.resolve_names(None, Some(CommandName::new("inspect-project")), None);
    // Two canonical spellings cannot silently shadow one another.
    assert_eq!(
        routes(&[inspect, renamed], "inspect-project").unwrap_err(),
        "'inspect-project' is shared by 'inspect_project' and 'build_project'",
    );

    // Reject alias/canonical collisions in both declaration orders.
    let alias = [CommandName::new("inspect-project")];
    let with_alias = build.resolve_names(None, None, Some(&alias));
    assert!(validate_command_spellings(&[inspect, with_alias]).is_err());
    assert!(validate_command_spellings(&[with_alias, inspect]).is_err());

    // Aliases must also be unique against other aliases and within one command.
    let short = [CommandName::new("p")];
    let duplicate = [CommandName::new("p"), CommandName::new("p")];
    let a = build.resolve_names(None, None, Some(&short));
    let b = inspect.resolve_names(None, None, Some(&short));
    assert!(validate_command_spellings(&[a, b]).is_err());
    assert!(
        validate_command_spellings(&[build.resolve_names(None, None, Some(&duplicate))]).is_err()
    );
    assert!(
        validate_command_spellings(&[inspect.resolve_names(None, None, Some(&alias))]).is_err()
    );

    // The validator's boundary is one scope, not a global namespace.
    assert_eq!(routes(&[a], "p").unwrap(), Some("build-project"));
    assert_eq!(routes(&[b], "p").unwrap(), Some("inspect-project"));
}
