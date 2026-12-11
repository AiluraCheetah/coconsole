//! Slice C machine output: mixed-mode activation and the success
//! truth table (#20 / 06.11, SPEC-16), plus the structured machine
//! error document (#22 / 06.12, decision package P3, ADR-28
//! proposal): one versioned JSON document (`1.0.0`) as the whole
//! stderr payload in machine mode, no document on success, and
//! `error: null` when only secondary failures exist.
//!
//! Success payloads are terminated once (added only if missing),
//! interim framing pending ADR-15 success framing; the error
//! document's framing is the P3 decision (one document, terminated
//! once by the pipeline).
//!
//! This target compiles in both feature configurations: with `json`
//! the global `--json` layer exists; without it, machine mode is
//! unavailable and the feature-off rows assert that. The document
//! type and its rendering are feature-independent in both.

use std::{
    error::Error,
    fmt,
    process::ExitCode,
    sync::atomic::{AtomicUsize, Ordering},
};

use coconsole::__internal::{NativeValue, PreservedNative, normalize_command_output_preserved};
use coconsole::{
    Application as App, CommandError, CommandOutput, Commands as AppCommands, LifecyclePhase,
    MachineDiagnostic, MachineErrorDocument, MessageLevel, OutputMode, SecondaryFailure, Secret,
    command,
};
#[cfg(feature = "json")]
use coconsole::{Hooks, finally};

/// JSON-capable custom output: renders text always, JSON via the
/// preserved seam the generated adapter boxes.
struct JsonCount(u32);

impl CommandOutput for JsonCount {
    const JSON_CAPABLE: bool = true;

    fn render_text(&self) -> Option<String> {
        Some(format!("count: {}", self.0))
    }

    fn render_json(&self) -> Option<String> {
        Some(format!("{{\"count\":{}}}", self.0))
    }
}

impl NativeValue for JsonCount {
    fn preserved_value(self) -> PreservedNative {
        normalize_command_output_preserved(self)
    }
}

/// Text-only custom output: no JSON capability.
struct Count(u32);

impl CommandOutput for Count {
    fn render_text(&self) -> Option<String> {
        Some(format!("count: {}", self.0))
    }
}

impl NativeValue for Count {
    fn preserved_value(self) -> PreservedNative {
        normalize_command_output_preserved(self)
    }
}

static TEXT_ONLY_RUNS: AtomicUsize = AtomicUsize::new(0);
static JSON_FLAG_VALUE: AtomicUsize = AtomicUsize::new(0);

#[command]
fn json_count_cmd() -> JsonCount {
    JsonCount(3)
}

#[command]
fn text_only_cmd() -> Count {
    TEXT_ONLY_RUNS.fetch_add(1, Ordering::SeqCst);
    Count(3)
}

#[command]
fn unit_cmd() {}

#[command]
fn empty_cmd() -> String {
    String::new()
}

#[command]
fn text_cmd() -> String {
    "hello".to_string()
}

#[command]
fn multiline_cmd() -> String {
    "a\n\nb".to_string()
}

#[command]
fn status_cmd() -> ExitCode {
    ExitCode::from(7)
}

#[command]
fn failing_cmd() -> Result<String, CommandError> {
    Err(CommandError::general("boom"))
}

#[command]
fn usage_cmd() -> Result<String, CommandError> {
    Err(CommandError::invalid_usage("bad input"))
}

#[command(machine = false)]
fn disabled_cmd() -> JsonCount {
    JsonCount(3)
}

#[command(machine = false)]
fn disabled_text_only_cmd() -> Count {
    Count(3)
}

#[command(reuse = json_count_cmd, name = "json-count-off", machine = false)]
struct JsonCountOff;

#[command]
fn positional_json_cmd(#[arg] json: String) -> String {
    json
}

const SECRET_VALUE: &str = "hunter2-secret-value";

/// The fixed secret-failure message (#26): no secret bytes, ever.
const SECRET_FAILURE_MESSAGE: &str = "typed secret reached command output";

#[command]
fn secret_cmd() -> Secret<String> {
    Secret::new(SECRET_VALUE.to_string())
}

#[command]
fn secret_result_cmd() -> Result<Secret<String>, CommandError> {
    Ok(Secret::new(SECRET_VALUE.to_string()))
}

#[command]
fn secret_result_err_cmd() -> Result<Secret<String>, CommandError> {
    Err(CommandError::invalid_usage("--user is required"))
}

/// Custom output carrying a typed secret beside a public field: its
/// rendering (negligently) exposes the wrapped value, so only the
/// pipeline's typed detection can stop it.
struct SecretNote {
    public: String,
    secret: Secret<String>,
}

impl CommandOutput for SecretNote {
    const JSON_CAPABLE: bool = true;

    fn render_text(&self) -> Option<String> {
        Some(format!("{} {}", self.public, self.secret.expose()))
    }

    fn render_json(&self) -> Option<String> {
        Some(format!(
            "{{\"note\":\"{}\",\"secret\":\"{}\"}}",
            self.public,
            self.secret.expose()
        ))
    }
}

impl NativeValue for SecretNote {
    const CONTAINS_SECRET: bool = true;

    fn preserved_value(self) -> PreservedNative {
        normalize_command_output_preserved(self)
    }
}

#[command]
fn secret_note_cmd() -> SecretNote {
    SecretNote {
        public: "hello".to_string(),
        secret: Secret::new(SECRET_VALUE.to_string()),
    }
}

/// Adjacent non-secret custom output: passes unchanged.
struct PublicNote(String);

impl CommandOutput for PublicNote {
    const JSON_CAPABLE: bool = true;

    fn render_text(&self) -> Option<String> {
        Some(self.0.clone())
    }

    fn render_json(&self) -> Option<String> {
        Some(format!("{{\"note\":\"{}\"}}", self.0))
    }
}

impl NativeValue for PublicNote {
    fn preserved_value(self) -> PreservedNative {
        normalize_command_output_preserved(self)
    }
}

#[command]
fn public_note_cmd() -> PublicNote {
    PublicNote("hello".to_string())
}

#[command]
fn secret_source_cmd() -> Result<String, CommandError> {
    Err(CommandError::general("auth failed").with_source(Secret::new(SECRET_VALUE.to_string())))
}

#[command]
fn reserved_json_cmd(#[flag] json: bool) -> String {
    JSON_FLAG_VALUE.store(usize::from(json), Ordering::SeqCst);
    "declared".to_string()
}

fn app() -> coconsole::CommandApplication {
    let commands = AppCommands::compose(|commands| {
        commands.register(json_count_cmd::COMMAND);
        commands.register(text_only_cmd::COMMAND);
        commands.register(unit_cmd::COMMAND);
        commands.register(empty_cmd::COMMAND);
        commands.register(text_cmd::COMMAND);
        commands.register(multiline_cmd::COMMAND);
        commands.register(status_cmd::COMMAND);
        commands.register(failing_cmd::COMMAND);
        commands.register(usage_cmd::COMMAND);
        commands.register(disabled_cmd::COMMAND);
        commands.register(disabled_text_only_cmd::COMMAND);
        commands.register(JsonCountOff::COMMAND);
        commands.register(positional_json_cmd::COMMAND);
        commands.register(secret_cmd::COMMAND);
        commands.register(secret_result_cmd::COMMAND);
        commands.register(secret_result_err_cmd::COMMAND);
        commands.register(secret_note_cmd::COMMAND);
        commands.register(public_note_cmd::COMMAND);
        commands.register(secret_source_cmd::COMMAND);
    })
    .unwrap();
    App::new("tool").commands(commands).unwrap()
}

#[cfg(feature = "json")]
#[finally]
fn failing_finally() -> Result<(), CommandError> {
    Err(CommandError::general("cleanup failed"))
}

#[cfg(feature = "json")]
fn app_with_failing_finally() -> coconsole::CommandApplication {
    let commands = AppCommands::compose(|commands| {
        commands.register(text_cmd::COMMAND);
        commands.register(failing_cmd::COMMAND);
    })
    .unwrap();
    let hooks = Hooks::compose(|hooks| hooks.register(failing_finally::HOOK)).unwrap();
    App::new("tool").hooks(hooks).commands(commands).unwrap()
}

#[derive(Debug)]
struct Underlying;

impl fmt::Display for Underlying {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("underlying cause")
    }
}

impl Error for Underlying {}

#[test]
fn version_is_the_decided_semver_string() {
    assert_eq!(MachineErrorDocument::VERSION, "1.0.0");

    let document = MachineErrorDocument::new(Some(&CommandError::general("boom")), &[], &[]);

    assert_eq!(document.version(), "1.0.0");
    assert!(
        document
            .render_json()
            .starts_with("{\"version\":\"1.0.0\",")
    );
}

#[test]
fn primary_general_failure_maps_kind_message_and_exit_code() {
    let document =
        MachineErrorDocument::new(Some(&CommandError::general("handler failed")), &[], &[]);

    assert_eq!(
        document.render_json(),
        "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"general_failure\",\
         \"message\":\"handler failed\",\"exit_code\":1},\
         \"secondary_failures\":[],\"diagnostics\":[]}"
    );
}

#[test]
fn invalid_usage_maps_to_its_kind_and_exit_code_2() {
    let document =
        MachineErrorDocument::new(Some(&CommandError::invalid_usage("bad flag")), &[], &[]);

    assert_eq!(
        document.render_json(),
        "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"invalid_usage\",\
         \"message\":\"bad flag\",\"exit_code\":2},\
         \"secondary_failures\":[],\"diagnostics\":[]}"
    );
}

#[test]
fn custom_kind_keeps_its_exit_code_without_a_new_taxonomy_value() {
    let document = MachineErrorDocument::new(
        Some(&CommandError::custom(7, "policy rejected").unwrap()),
        &[],
        &[],
    );

    assert_eq!(
        document.render_json(),
        "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"custom\",\
         \"message\":\"policy rejected\",\"exit_code\":7},\
         \"secondary_failures\":[],\"diagnostics\":[]}"
    );
}

#[test]
fn source_is_included_only_when_the_error_carries_one() {
    let with_source = MachineErrorDocument::new(
        Some(&CommandError::general("failed").with_source(Underlying)),
        &[],
        &[],
    );
    let without_source =
        MachineErrorDocument::new(Some(&CommandError::general("failed")), &[], &[]);

    assert_eq!(
        with_source.render_json(),
        "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"general_failure\",\
         \"message\":\"failed\",\"exit_code\":1,\"source\":\"underlying cause\"},\
         \"secondary_failures\":[],\"diagnostics\":[]}"
    );
    assert!(!without_source.render_json().contains("\"source\""));
}

#[test]
fn failing_handler_plus_two_failing_finalizers_is_one_folded_document() {
    let primary = CommandError::general("handler failed");
    let secondary = [
        SecondaryFailure::new(
            LifecyclePhase::Finally,
            CommandError::custom(7, "cleanup a failed").unwrap(),
        ),
        SecondaryFailure::new(
            LifecyclePhase::Finally,
            CommandError::general("cleanup b failed"),
        ),
    ];

    let document = MachineErrorDocument::new(Some(&primary), &secondary, &[]);
    let rendered = document.render_json();

    // One parseable document: exactly one JSON object, no embedded
    // framing newline, holding the primary and both secondaries in order.
    assert_eq!(
        rendered,
        "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"general_failure\",\
         \"message\":\"handler failed\",\"exit_code\":1},\
         \"secondary_failures\":[\
         {\"phase\":\"finally\",\"kind\":\"custom\",\"message\":\"cleanup a failed\",\"exit_code\":7},\
         {\"phase\":\"finally\",\"kind\":\"general_failure\",\"message\":\"cleanup b failed\",\"exit_code\":1}],\
         \"diagnostics\":[]}"
    );
    assert!(!rendered.contains('\n'));
}

#[test]
fn secondaries_without_a_primary_failure_emit_a_null_error() {
    let secondary = [SecondaryFailure::new(
        LifecyclePhase::After,
        CommandError::custom(3, "after failed").unwrap(),
    )];

    let document = MachineErrorDocument::new(None, &secondary, &[]);

    assert_eq!(
        document.render_json(),
        "{\"version\":\"1.0.0\",\"error\":null,\
         \"secondary_failures\":[\
         {\"phase\":\"after\",\"kind\":\"custom\",\"message\":\"after failed\",\"exit_code\":3}],\
         \"diagnostics\":[]}"
    );
}

#[test]
fn diagnostics_fold_into_the_document_with_level_and_message() {
    let diagnostics = [
        MachineDiagnostic::new(MessageLevel::Warning, "heads up"),
        MachineDiagnostic::new(MessageLevel::Error, "something else failed"),
    ];

    let document =
        MachineErrorDocument::new(Some(&CommandError::general("boom")), &[], &diagnostics);

    assert_eq!(
        document.render_json(),
        "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"general_failure\",\
         \"message\":\"boom\",\"exit_code\":1},\"secondary_failures\":[],\
         \"diagnostics\":[{\"level\":\"warning\",\"message\":\"heads up\"},\
         {\"level\":\"error\",\"message\":\"something else failed\"}]}"
    );
}

#[test]
fn messages_are_json_escaped() {
    let document = MachineErrorDocument::new(
        Some(&CommandError::general(
            "say \"hi\" \\ path\nnext\ttab\u{1}caf\u{e9}",
        )),
        &[],
        &[],
    );

    assert_eq!(
        document.render_json(),
        "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"general_failure\",\
         \"message\":\"say \\\"hi\\\" \\\\ path\\nnext\\ttab\\u0001caf\u{e9}\",\
         \"exit_code\":1},\"secondary_failures\":[],\"diagnostics\":[]}"
    );
}

#[test]
fn default_mode_is_text_without_any_layer() {
    let outcome = app().try_run_with_args(["tool", "json-count-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "count: 3\n");
    assert_eq!(outcome.stderr, "");
}

#[cfg(feature = "json")]
#[test]
fn global_json_flag_before_subcommand_selects_machine() {
    let outcome = app().try_run_with_args(["tool", "--json", "json-count-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "{\"count\":3}\n");
    assert_eq!(outcome.stderr, "");
}

#[cfg(feature = "json")]
#[test]
fn global_json_flag_after_subcommand_selects_machine() {
    let outcome = app().try_run_with_args(["tool", "json-count-cmd", "--json"]);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "{\"count\":3}\n");
    assert_eq!(outcome.stderr, "");
}

#[cfg(feature = "json")]
#[test]
fn global_json_flag_on_standalone_root_selects_machine() {
    let root = App::new("tool").root(json_count_cmd::COMMAND).unwrap();
    let outcome = root.try_run_with_args(["tool", "--json"]);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "{\"count\":3}\n");
    assert_eq!(outcome.stderr, "");
}

#[cfg(feature = "json")]
#[test]
fn repeated_global_json_flag_is_idempotent_across_scopes_and_repeats() {
    for args in [
        &["tool", "--json", "json-count-cmd", "--json"][..],
        &["tool", "--json", "--json", "json-count-cmd"][..],
        &["tool", "json-count-cmd", "--json", "--json"][..],
    ] {
        let outcome = app().try_run_with_args(args);
        assert_eq!(outcome.exit_code, ExitCode::SUCCESS, "{args:?}");
        assert_eq!(outcome.stdout, "{\"count\":3}\n", "{args:?}");
        assert_eq!(outcome.stderr, "", "{args:?}");
    }
}

#[cfg(feature = "json")]
#[test]
fn per_call_machine_selects_machine_without_the_flag() {
    let outcome =
        app().try_run_with_args_and_output_mode(["tool", "json-count-cmd"], OutputMode::Machine);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "{\"count\":3}\n");
    assert_eq!(outcome.stderr, "");
}

#[cfg(feature = "json")]
#[test]
fn per_call_text_beats_the_global_flag() {
    let outcome = app()
        .try_run_with_args_and_output_mode(["tool", "--json", "json-count-cmd"], OutputMode::Text);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "count: 3\n");
    assert_eq!(outcome.stderr, "");
}

#[cfg(feature = "json")]
#[test]
fn command_disable_beats_per_call_and_global() {
    // Command layer outranks both lower layers: text renders and the
    // handler runs normally under per-call Machine plus --json.
    let outcome = app()
        .try_run_with_args_and_output_mode(["tool", "--json", "disabled-cmd"], OutputMode::Machine);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "count: 3\n");
    assert_eq!(outcome.stderr, "");

    // A text-only type behind machine = false is not rejected: the
    // command layer resolves text before any capability check.
    let outcome = app()
        .try_run_with_args_and_output_mode(["tool", "disabled-text-only-cmd"], OutputMode::Machine);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "count: 3\n");
    assert_eq!(outcome.stderr, "");

    // The named-reuse registration applies its own disable to that
    // registration only; the original registration still answers in
    // machine mode.
    let outcome = app().try_run_with_args(["tool", "--json", "json-count-off"]);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "count: 3\n");
    let outcome = app().try_run_with_args(["tool", "--json", "json-count-cmd"]);
    assert_eq!(outcome.stdout, "{\"count\":3}\n");
}

#[cfg(feature = "json")]
#[test]
fn machine_truth_table_native_shapes_emit_no_payload_or_verbatim_text() {
    let run = |args: &[&str]| app().try_run_with_args(args.iter().copied());

    // () and empty String emit no machine payload.
    for name in ["unit-cmd", "empty-cmd"] {
        let outcome = run(&["tool", "--json", name]);
        assert_eq!(outcome.exit_code, ExitCode::SUCCESS, "{name}");
        assert_eq!(outcome.stdout, "", "{name}");
        assert_eq!(outcome.stderr, "", "{name}");
    }

    // ExitCode emits no payload; its status reduces to binary
    // failure (D25, 06.14) instead of carrying the explicit code.
    let outcome = run(&["tool", "--json", "status-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::FAILURE);
    assert_eq!(outcome.stdout, "");
    assert_eq!(outcome.stderr, "");

    // Native String is verbatim (terminated once, interim framing).
    let outcome = run(&["tool", "--json", "text-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "hello\n");
    assert_eq!(outcome.stderr, "");

    let outcome = run(&["tool", "--json", "multiline-cmd"]);
    assert_eq!(outcome.stdout, "a\n\nb\n");
    assert_eq!(outcome.stderr, "");
}

#[cfg(feature = "json")]
#[test]
fn text_only_custom_output_is_rejected_before_the_handler_in_machine_mode() {
    TEXT_ONLY_RUNS.store(0, Ordering::SeqCst);

    // Via the global flag.
    let outcome = app().try_run_with_args(["tool", "--json", "text-only-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::FAILURE);
    assert_eq!(outcome.stdout, "");
    assert!(
        outcome
            .stderr
            .contains("custom output has no JSON capability for machine mode"),
        "{}",
        outcome.stderr
    );
    assert_eq!(
        TEXT_ONLY_RUNS.load(Ordering::SeqCst),
        0,
        "handler must not run"
    );

    // Via per-call Machine.
    let outcome =
        app().try_run_with_args_and_output_mode(["tool", "text-only-cmd"], OutputMode::Machine);
    assert_eq!(outcome.exit_code, ExitCode::FAILURE);
    assert_eq!(outcome.stdout, "");
    assert_eq!(
        TEXT_ONLY_RUNS.load(Ordering::SeqCst),
        0,
        "handler must not run"
    );

    // Text mode still runs the same handler normally.
    let outcome = app().try_run_with_args(["tool", "text-only-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "count: 3\n");
    assert_eq!(TEXT_ONLY_RUNS.load(Ordering::SeqCst), 1);
}

#[cfg(feature = "json")]
#[test]
fn help_and_version_stay_display_text_on_stdout_in_machine_mode() {
    let commands = AppCommands::compose(|commands| {
        commands.register(json_count_cmd::COMMAND);
    })
    .unwrap();
    let versioned = App::new("tool")
        .version("1.2.3")
        .commands(commands)
        .unwrap();

    for args in [
        &["tool", "--json", "--help"][..],
        &["tool", "json-count-cmd", "--help"][..],
    ] {
        let outcome = versioned.try_run_with_args(args);
        assert_eq!(outcome.exit_code, ExitCode::SUCCESS, "{args:?}");
        assert!(outcome.stdout.contains("Usage: tool"), "{}", outcome.stdout);
        assert_eq!(outcome.stderr, "", "{args:?}");
    }

    let outcome = versioned.try_run_with_args(["tool", "--json", "--version"]);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout.trim(), "tool 1.2.3");
    assert_eq!(outcome.stderr, "");

    // Per-call Machine does not change display text either.
    let outcome =
        versioned.try_run_with_args_and_output_mode(["tool", "--help"], OutputMode::Machine);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert!(outcome.stdout.contains("Usage: tool"), "{}", outcome.stdout);
    assert_eq!(outcome.stderr, "");
}

#[cfg(feature = "json")]
#[test]
fn application_json_declaration_collides_with_the_reserved_spelling() {
    let commands = AppCommands::compose(|commands| {
        commands.register(reserved_json_cmd::COMMAND);
    })
    .unwrap();
    let reserved = App::new("tool").commands(commands).unwrap();
    let outcome = reserved.try_run_with_args(["tool", "reserved-json-cmd", "--json"]);
    assert_eq!(outcome.exit_code, ExitCode::FAILURE);
    assert_eq!(outcome.stdout, "");
    assert!(
        outcome.stderr.contains("reserved option '--json'"),
        "{}",
        outcome.stderr
    );
}

#[cfg(feature = "json")]
#[test]
fn positional_named_json_coexists_with_the_reserved_flag() {
    // Only flag spellings are reserved; a positional named `json`
    // keeps its own argument id and still binds, while the reserved
    // flag selects machine mode around it.
    let outcome = app().try_run_with_args(["tool", "--json", "positional-json-cmd", "hello"]);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "hello\n");
    assert_eq!(outcome.stderr, "");
}

#[cfg(feature = "json")]
#[test]
fn parse_failure_with_a_json_token_stays_on_the_text_path() {
    // No argv pre-scan: an unknown subcommand with --json present is
    // the ordinary invalid-usage text path (exit 2), never a machine
    // document forged from a token.
    let outcome = app().try_run_with_args(["tool", "--json", "no-such-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::from(2));
    assert_eq!(outcome.stdout, "");
    assert!(!outcome.stderr.is_empty());
    assert!(!outcome.stderr.trim_start().starts_with('{'));
}

#[cfg(feature = "json")]
#[test]
fn machine_failure_emits_one_versioned_document_on_stderr() {
    let outcome = app().try_run_with_args(["tool", "--json", "failing-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::FAILURE);
    assert_eq!(outcome.stdout, "");
    assert_eq!(
        outcome.stderr,
        "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"general_failure\",\
         \"message\":\"boom\",\"exit_code\":1},\
         \"secondary_failures\":[],\"diagnostics\":[]}\n"
    );

    // Per-call Machine reaches the same document.
    let outcome =
        app().try_run_with_args_and_output_mode(["tool", "failing-cmd"], OutputMode::Machine);
    assert_eq!(outcome.exit_code, ExitCode::FAILURE);
    assert_eq!(outcome.stdout, "");
    assert!(outcome.stderr.starts_with("{\"version\":\"1.0.0\","));
}

#[cfg(feature = "json")]
#[test]
fn machine_invalid_usage_maps_to_its_kind_in_the_document() {
    let outcome = app().try_run_with_args(["tool", "--json", "usage-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::from(2));
    assert_eq!(outcome.stdout, "");
    assert_eq!(
        outcome.stderr,
        "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"invalid_usage\",\
         \"message\":\"bad input\",\"exit_code\":2},\
         \"secondary_failures\":[],\"diagnostics\":[]}\n"
    );
}

#[cfg(feature = "json")]
#[test]
fn machine_success_with_only_a_failing_finally_emits_a_null_error_document() {
    let outcome = app_with_failing_finally()
        .try_run_with_args_and_output_mode(["tool", "text-cmd"], OutputMode::Machine);
    assert_eq!(outcome.exit_code, ExitCode::FAILURE);
    assert_eq!(outcome.stdout, "hello\n");
    assert_eq!(
        outcome.stderr,
        "{\"version\":\"1.0.0\",\"error\":null,\
         \"secondary_failures\":[{\"phase\":\"finally\",\"kind\":\"general_failure\",\
         \"message\":\"cleanup failed\",\"exit_code\":1}],\"diagnostics\":[]}\n"
    );
}

#[cfg(feature = "json")]
#[test]
fn machine_failure_plus_failing_finally_folds_into_one_document() {
    let outcome = app_with_failing_finally()
        .try_run_with_args_and_output_mode(["tool", "failing-cmd"], OutputMode::Machine);
    assert_eq!(outcome.exit_code, ExitCode::FAILURE);
    assert_eq!(outcome.stdout, "");
    assert_eq!(
        outcome.stderr,
        "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"general_failure\",\
         \"message\":\"boom\",\"exit_code\":1},\
         \"secondary_failures\":[{\"phase\":\"finally\",\"kind\":\"general_failure\",\
         \"message\":\"cleanup failed\",\"exit_code\":1}],\"diagnostics\":[]}\n"
    );
}

#[cfg(not(feature = "json"))]
#[test]
fn per_call_machine_is_rejected_without_the_json_feature() {
    let outcome =
        app().try_run_with_args_and_output_mode(["tool", "json-count-cmd"], OutputMode::Machine);
    assert_eq!(outcome.exit_code, ExitCode::FAILURE);
    assert_eq!(outcome.stdout, "");
    assert!(
        outcome.stderr.contains("json") && outcome.stderr.contains("feature"),
        "{}",
        outcome.stderr
    );
}

#[cfg(not(feature = "json"))]
#[test]
fn global_flag_is_an_ordinary_unknown_argument_without_the_feature() {
    let outcome = app().try_run_with_args(["tool", "--json", "json-count-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::from(2));
    assert_eq!(outcome.stdout, "");
    assert!(!outcome.stderr.is_empty());
}

#[cfg(not(feature = "json"))]
#[test]
fn declared_json_flag_keeps_application_meaning_without_the_feature() {
    JSON_FLAG_VALUE.store(99, Ordering::SeqCst);
    let commands = AppCommands::compose(|commands| {
        commands.register(reserved_json_cmd::COMMAND);
    })
    .unwrap();
    let own = App::new("tool").commands(commands).unwrap();
    let outcome = own.try_run_with_args(["tool", "reserved-json-cmd", "--json"]);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "declared\n");
    assert_eq!(outcome.stderr, "");
    assert_eq!(JSON_FLAG_VALUE.load(Ordering::SeqCst), 1);
}

#[cfg(not(feature = "json"))]
#[test]
fn command_disable_resolves_text_before_the_feature_gate() {
    // machine = false outranks per-call Machine even with the feature
    // off: the invocation runs normally as text (SPEC-16).
    let outcome = app()
        .try_run_with_args_and_output_mode(["tool", "disabled-text-only-cmd"], OutputMode::Machine);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "count: 3\n");
    assert_eq!(outcome.stderr, "");
}

// ---------------------------------------------------------------------
// Typed secret redaction at the pipeline boundary (#26 / 06.16).
// ---------------------------------------------------------------------

fn assert_secret_absent(outcome: &coconsole::ProcessOutcome) {
    assert!(
        !outcome.stdout.contains(SECRET_VALUE),
        "stdout leaked the secret: {}",
        outcome.stdout
    );
    assert!(
        !outcome.stderr.contains(SECRET_VALUE),
        "stderr leaked the secret: {}",
        outcome.stderr
    );
}

#[test]
fn secret_rendering_never_emits_the_wrapped_value() {
    let secret = Secret::new(SECRET_VALUE.to_string());

    const {
        assert!(!<Secret<String> as CommandOutput>::JSON_CAPABLE);
    }
    assert_eq!(secret.render_text(), None);
    assert_eq!(secret.render_json(), None);
    assert_eq!(format!("{secret}"), "<redacted>");
    assert!(!format!("{secret:?}").contains(SECRET_VALUE));
    assert_eq!(secret.expose(), SECRET_VALUE);
}

#[test]
fn typed_secret_handler_result_fails_without_emitting_text_mode() {
    for name in ["secret-cmd", "secret-result-cmd"] {
        let outcome = app().try_run_with_args(["tool", name]);
        assert_eq!(outcome.exit_code, ExitCode::FAILURE, "{name}");
        assert_eq!(outcome.stdout, "", "{name}");
        assert_eq!(
            outcome.stderr,
            format!("{SECRET_FAILURE_MESSAGE}\n"),
            "{name}"
        );
        assert_secret_absent(&outcome);
    }
}

#[cfg(feature = "json")]
#[test]
fn typed_secret_handler_result_fails_as_one_machine_document() {
    for name in ["secret-cmd", "secret-result-cmd"] {
        let outcome = app().try_run_with_args(["tool", "--json", name]);
        assert_eq!(outcome.exit_code, ExitCode::FAILURE, "{name}");
        assert_eq!(outcome.stdout, "", "{name}");
        assert_eq!(
            outcome.stderr,
            format!(
                "{{\"version\":\"1.0.0\",\"error\":{{\"kind\":\"general_failure\",\
                 \"message\":\"{SECRET_FAILURE_MESSAGE}\",\"exit_code\":1}},\
                 \"secondary_failures\":[],\"diagnostics\":[]}}\n"
            ),
            "{name}"
        );
        assert_secret_absent(&outcome);
    }
}

#[test]
fn custom_output_carrying_a_secret_fails_without_rendering_it() {
    let outcome = app().try_run_with_args(["tool", "secret-note-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::FAILURE);
    assert_eq!(outcome.stdout, "");
    assert_eq!(outcome.stderr, format!("{SECRET_FAILURE_MESSAGE}\n"));
    assert_secret_absent(&outcome);
}

#[cfg(feature = "json")]
#[test]
fn custom_output_carrying_a_secret_fails_in_machine_mode_too() {
    let outcome = app().try_run_with_args(["tool", "--json", "secret-note-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::FAILURE);
    assert_eq!(outcome.stdout, "");
    assert_eq!(
        outcome.stderr,
        format!(
            "{{\"version\":\"1.0.0\",\"error\":{{\"kind\":\"general_failure\",\
             \"message\":\"{SECRET_FAILURE_MESSAGE}\",\"exit_code\":1}},\
             \"secondary_failures\":[],\"diagnostics\":[]}}\n"
        )
    );
    assert_secret_absent(&outcome);
}

#[test]
fn adjacent_non_secret_custom_output_passes_unchanged() {
    let outcome = app().try_run_with_args(["tool", "public-note-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "hello\n");
    assert_eq!(outcome.stderr, "");
}

#[cfg(feature = "json")]
#[test]
fn adjacent_non_secret_custom_output_passes_unchanged_in_machine_mode() {
    let outcome = app().try_run_with_args(["tool", "--json", "public-note-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "{\"note\":\"hello\"}\n");
    assert_eq!(outcome.stderr, "");
}

#[test]
fn secret_typed_error_source_fails_without_emitting_text_mode() {
    let outcome = app().try_run_with_args(["tool", "secret-source-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::FAILURE);
    assert_eq!(outcome.stdout, "");
    assert_eq!(outcome.stderr, format!("{SECRET_FAILURE_MESSAGE}\n"));
    assert_secret_absent(&outcome);
}

#[cfg(feature = "json")]
#[test]
fn secret_typed_error_source_fails_as_one_machine_document_without_secret_bytes() {
    let outcome = app().try_run_with_args(["tool", "--json", "secret-source-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::FAILURE);
    assert_eq!(outcome.stdout, "");
    assert_eq!(
        outcome.stderr,
        format!(
            "{{\"version\":\"1.0.0\",\"error\":{{\"kind\":\"general_failure\",\
             \"message\":\"{SECRET_FAILURE_MESSAGE}\",\"exit_code\":1}},\
             \"secondary_failures\":[],\"diagnostics\":[]}}\n"
        )
    );
    assert_secret_absent(&outcome);
}

#[test]
fn secret_result_handler_error_keeps_its_kind_message_and_exit_code() {
    // A genuine Err from a Result<Secret<_>, CommandError> handler is
    // not a secret reaching output: it keeps invalid_usage/exit 2.
    let outcome = app().try_run_with_args(["tool", "secret-result-err-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::from(2));
    assert_eq!(outcome.stdout, "");
    assert_eq!(outcome.stderr, "--user is required\n");
    assert_secret_absent(&outcome);
}

#[cfg(feature = "json")]
#[test]
fn secret_result_handler_error_keeps_its_machine_document() {
    let outcome = app().try_run_with_args(["tool", "--json", "secret-result-err-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::from(2));
    assert_eq!(outcome.stdout, "");
    assert_eq!(
        outcome.stderr,
        "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"invalid_usage\",\
         \"message\":\"--user is required\",\"exit_code\":2},\
         \"secondary_failures\":[],\"diagnostics\":[]}\n"
    );
    assert_secret_absent(&outcome);
}
