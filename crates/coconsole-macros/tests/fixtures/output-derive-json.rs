use ::renamed_facade::{Application, CommandError, CommandOutput, Commands, command};

#[derive(CommandOutput)]
#[coconsole(json)]
struct Status {
    running: bool,
    version: String,
}

// The JSON opt-in binds to the type's own `Serialize` implementation;
// written by hand here so the offline fixture needs only the
// already-locked `serde_core` crate, not a serde derive dependency.
impl serde_core::Serialize for Status {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde_core::Serializer,
    {
        use serde_core::ser::SerializeStruct;

        let mut state = serializer.serialize_struct("Status", 2)?;
        state.serialize_field("running", &self.running)?;
        state.serialize_field("version", &self.version)?;
        state.end()
    }
}

impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "running: {}, version: {}", self.running, self.version)
    }
}

// A JSON derived type is directly a handler return (#63): the
// derive generates the preservation implementation alongside
// `CommandOutput`, in plain and `Result` return shapes alike.
#[command]
fn status_cmd() -> Status {
    Status {
        running: true,
        version: "0.1.0".to_string(),
    }
}

#[command]
fn status_result_cmd() -> Result<Status, CommandError> {
    Ok(Status {
        running: false,
        version: "0.2.0".to_string(),
    })
}

fn main() {
    let status = Status {
        running: true,
        version: "0.1.0".to_string(),
    };
    // JSON opt-in: capability is true and the payload is the direct
    // serialized data, with no envelope.
    assert!(<Status as CommandOutput>::JSON_CAPABLE);
    assert_eq!(
        status.render_text(),
        Some("running: true, version: 0.1.0".to_string())
    );
    assert_eq!(
        status.render_json(),
        Some("{\"running\":true,\"version\":\"0.1.0\"}".to_string())
    );

    // Derived returns run end to end as handlers, with no
    // hand-written preservation glue in this consumer crate: text
    // mode renders the `Display` text, machine mode the JSON
    // payload, in both return shapes.
    let commands = Commands::compose(|commands| {
        commands.register(status_cmd::COMMAND);
        commands.register(status_result_cmd::COMMAND);
    })
    .unwrap();
    let app = Application::new("tool").commands(commands).unwrap();

    let outcome = app.try_run_with_args(["tool", "status-cmd"]);
    assert_eq!(outcome.exit_code, std::process::ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "running: true, version: 0.1.0\n");
    assert_eq!(outcome.stderr, "");

    let outcome = app.try_run_with_args(["tool", "--json", "status-cmd"]);
    assert_eq!(outcome.exit_code, std::process::ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "{\"running\":true,\"version\":\"0.1.0\"}\n");
    assert_eq!(outcome.stderr, "");

    let outcome = app.try_run_with_args(["tool", "--json", "status-result-cmd"]);
    assert_eq!(outcome.exit_code, std::process::ExitCode::SUCCESS);
    assert_eq!(
        outcome.stdout,
        "{\"running\":false,\"version\":\"0.2.0\"}\n"
    );
    assert_eq!(outcome.stderr, "");
}
