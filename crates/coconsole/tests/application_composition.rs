//! Application composition at the explicit root entrypoint: generated
//! command and service declarations are validated before execution, and
//! zero, one, and multiple commands have defined behavior.

mod common;
use crate::common::{SyncOutcome, execute_nested, execute_root};
use coconsole::{
    Application, CommandError, Commands, RegistrationError, Services, command, service,
};

#[command(name = "two words")]
fn invalid_name() {}

#[command(name = "bad-name", aliases = ["-bad"])]
fn invalid_alias() {}

#[command(name = "ship", aliases = ["ship"])]
fn colliding_alias() {}

static LABEL_BUILDS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub struct Label(pub &'static str);

#[service]
fn label() -> Label {
    LABEL_BUILDS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    Label("from-registry")
}

#[test]
fn root_rejects_invalid_declared_spellings_like_compose() {
    // The standalone root publishes the same generated declaration as
    // explicit registration, so SPEC-03 spelling rules apply on both paths.
    assert!(matches!(
        Application::new("tool").root(invalid_name::COMMAND),
        Err(RegistrationError::InvalidCommandSpelling {
            spelling: "two words",
            ..
        })
    ));
    assert!(matches!(
        Application::new("tool").root(invalid_alias::COMMAND),
        Err(RegistrationError::InvalidCommandSpelling {
            spelling: "-bad",
            ..
        })
    ));
    // Composition through Commands::compose rejects the same declarations.
    assert!(matches!(
        Commands::compose(|commands| commands.register(invalid_name::COMMAND)),
        Err(RegistrationError::InvalidCommandSpelling {
            spelling: "two words",
            ..
        })
    ));
}

#[test]
fn root_rejects_a_descriptor_whose_alias_collides_with_its_name() {
    assert!(matches!(
        Application::new("tool").root(colliding_alias::COMMAND),
        Err(RegistrationError::DuplicateSpelling {
            spelling: "ship",
            ..
        })
    ));
    assert!(matches!(
        Commands::compose(|commands| commands.register(colliding_alias::COMMAND)),
        Err(RegistrationError::DuplicateSpelling {
            spelling: "ship",
            ..
        })
    ));
}

#[test]
fn root_and_commands_reject_an_invalid_application_name_before_execution() {
    #[command]
    fn plain() {}

    for error in [
        Application::new("two words").root(plain::COMMAND),
        Application::new("").root(plain::COMMAND),
        Application::new("-tool").root(plain::COMMAND),
    ] {
        assert!(matches!(
            error,
            Err(RegistrationError::InvalidApplicationName { .. })
        ));
    }
    // The diagnostic names the rejected invocation identity.
    assert!(matches!(
        Application::new("two words").root(plain::COMMAND),
        Err(RegistrationError::InvalidApplicationName { name }) if name == "two words"
    ));

    let commands = Commands::compose(|scope| scope.register(plain::COMMAND)).unwrap();
    assert!(matches!(
        Application::new("two words").commands(commands),
        Err(RegistrationError::InvalidApplicationName { name }) if name == "two words"
    ));
    assert!(matches!(
        Application::new("")
            .commands(Commands::compose(|scope| scope.register(plain::COMMAND)).unwrap(),),
        Err(RegistrationError::InvalidApplicationName { .. })
    ));
    // The diagnostic is exact: it names the rejected token and the rule.
    assert_eq!(
        RegistrationError::InvalidApplicationName {
            name: "two words".to_owned()
        }
        .to_string(),
        "invalid application name \"two words\": expected a single non-option token"
    );
    // Single-token names, including punctuation already accepted by the
    // parser, compose on both paths.
    for name in ["tool", "my-tool_2", "a.b", "x"] {
        assert!(
            Application::new(name).root(plain::COMMAND).is_ok(),
            "{name}"
        );
        assert!(
            Application::new(name)
                .commands(Commands::compose(|scope| scope.register(plain::COMMAND)).unwrap())
                .is_ok(),
            "{name}"
        );
    }
}

#[test]
fn an_application_with_no_commands_only_displays_help() {
    // An empty composition is valid; there is no leaf to invoke, so help
    // succeeds and every invocation is a usage error naming the root.
    let commands = Commands::compose(|_| {}).unwrap();
    assert_eq!(commands.names().next(), None);
    assert_eq!(commands.resolve("anything"), None);

    let help =
        execute_nested("tool", &commands, &[], None, None, None, ["tool", "--help"]).unwrap();
    assert!(
        matches!(help, SyncOutcome::Display(text) if crate::common::plain(&text).contains("Usage: tool"))
    );

    for args in [&["tool"][..], &["tool", "anything"][..]] {
        let error = execute_nested(
            "tool",
            &commands,
            &[],
            None,
            None,
            None,
            args.iter().copied(),
        )
        .unwrap_err();
        assert_eq!(error.exit_code(), 2, "{args:?}: {error}");
    }
}

#[test]
fn an_empty_group_has_no_leaf_to_invoke() {
    let commands = Commands::compose(|scope| scope.group("project", |_| {})).unwrap();

    let help = execute_nested(
        "tool",
        &commands,
        &[],
        None,
        None,
        None,
        ["tool", "project", "--help"],
    )
    .unwrap();
    assert!(
        matches!(help, SyncOutcome::Display(text) if crate::common::plain(&text).contains("Usage: tool project"))
    );

    let error = execute_nested(
        "tool",
        &commands,
        &[],
        None,
        None,
        None,
        ["tool", "project"],
    )
    .unwrap_err();
    assert_eq!(error.exit_code(), 2);
    assert!(error.message().contains("tool project"), "{error}");
}

#[test]
fn one_and_multiple_commands_execute_only_the_selected_leaf() {
    static ALPHA_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    static BETA_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    #[command]
    fn alpha() -> String {
        ALPHA_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        "alpha\n".to_owned()
    }

    #[command]
    fn beta() -> String {
        BETA_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        "beta\n".to_owned()
    }

    // One command: it runs; any other spelling is a usage error.
    let one = Commands::compose(|scope| scope.register(alpha::COMMAND)).unwrap();
    let error = execute_nested("tool", &one, &[], None, None, None, ["tool", "beta"]).unwrap_err();
    assert_eq!(error.exit_code(), 2);
    assert_eq!(ALPHA_CALLS.load(std::sync::atomic::Ordering::SeqCst), 0);
    let outcome = execute_nested("tool", &one, &[], None, None, None, ["tool", "alpha"]).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "alpha\n");
    assert_eq!(ALPHA_CALLS.load(std::sync::atomic::Ordering::SeqCst), 1);

    // Multiple commands: help names both, only the selected leaf runs.
    let many = Commands::compose(|scope| {
        scope.register(alpha::COMMAND);
        scope.register(beta::COMMAND);
    })
    .unwrap();
    assert_eq!(
        many.names().collect::<Vec<_>>(),
        ["alpha", "beta"],
        "registration order is the composed order"
    );
    let help = execute_nested("tool", &many, &[], None, None, None, ["tool", "--help"]).unwrap();
    assert!(
        matches!(help, SyncOutcome::Display(text) if text.contains("alpha") && text.contains("beta"))
    );

    let outcome = execute_nested("tool", &many, &[], None, None, None, ["tool", "beta"]).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "beta\n");
    assert_eq!(BETA_CALLS.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(ALPHA_CALLS.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[test]
fn the_root_composes_generated_services_without_a_manual_factory() {
    #[command]
    fn show(label: Label) -> Result<String, CommandError> {
        Ok(label.0.to_owned())
    }

    // Without a supplied registry the handler cannot run; nothing is built.
    let bare = Application::new("tool").root(show::COMMAND).unwrap();
    let error = execute_root(&bare, None, ["tool"]).unwrap_err();
    assert_eq!(error.exit_code(), 1);
    assert!(
        error.message().contains("no frozen service registry"),
        "{error}"
    );
    assert_eq!(LABEL_BUILDS.load(std::sync::atomic::Ordering::SeqCst), 0);

    // The frozen registry supplied at the root resolves the declared service.
    let mut services = Services::new();
    services.register(label::SERVICE).unwrap();
    let app = Application::new("tool")
        .services(services.freeze())
        .root(show::COMMAND)
        .unwrap();
    let outcome = execute_root(&app, None, ["tool"]).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(
        value
            .downcast::<Result<String, CommandError>>()
            .unwrap()
            .unwrap(),
        "from-registry"
    );
    assert_eq!(LABEL_BUILDS.load(std::sync::atomic::Ordering::SeqCst), 1);
}

// Issue #64: composing from a parent module must not force the
// handler's flag/output types wider than their natural visibility.
// The deny turns a generated item exposing those types beyond the
// handler's own visibility into a compile failure for this module.
#[deny(private_interfaces)]
mod parent_commands {
    use coconsole::{CommandSet, Commands, RegistrationError};

    pub mod info {
        use crate::common::{
            NativeValue, PreservedNative, SyncOutcome, normalize_command_output_preserved,
        };
        use coconsole::{Args, CommandError, CommandOutput, CommandSet, command};

        #[derive(Args)]
        struct InfoFlags {
            #[flag(help = "show details")]
            verbose: bool,
        }

        struct InfoOutput(bool);

        impl CommandOutput for InfoOutput {
            fn render_text(&self) -> Option<String> {
                Some(if self.0 { "info: on" } else { "info: off" }.to_owned())
            }
        }

        impl NativeValue for InfoOutput {
            fn preserved_value(self) -> PreservedNative {
                normalize_command_output_preserved(self)
            }
        }

        pub use self::info::COMMAND;

        #[command]
        fn info(#[args] flags: InfoFlags) -> Result<InfoOutput, CommandError> {
            Ok(InfoOutput(flags.verbose))
        }

        pub fn execute(commands: &CommandSet, args: &[&str]) -> Result<String, CommandError> {
            let outcome = crate::common::execute_nested(
                "tool",
                commands,
                &[],
                None,
                None,
                None,
                args.iter().copied(),
            )?;
            let SyncOutcome::Returned(value) = outcome else {
                panic!("expected native handler result")
            };
            let boxed = value.downcast::<PreservedNative>().unwrap();
            let output = match *boxed {
                PreservedNative::Custom {
                    text: Some(text), ..
                } => text,
                _ => panic!("expected preserved custom output text"),
            };
            Ok(output)
        }
    }

    pub fn compose() -> Result<CommandSet, RegistrationError> {
        Commands::compose(|commands| commands.register(info::COMMAND))
    }

    pub fn run(args: &[&str]) -> String {
        let commands = compose().unwrap();
        info::execute(&commands, args).unwrap()
    }
}

#[test]
fn parent_module_registration_keeps_handler_types_private() {
    assert_eq!(parent_commands::run(&["tool", "info"]), "info: off");
    assert_eq!(
        parent_commands::run(&["tool", "info", "--verbose"]),
        "info: on"
    );
}
