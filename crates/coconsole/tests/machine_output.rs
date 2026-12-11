//! Slice C machine output (06.11, #20): mixed-mode activation at the
//! execution boundary (command > per-call > global > text, SPEC-16) and
//! the return-shape x mode truth table through the single output
//! pipeline.
//!
//! INTERIM STAGING (coordinator-approved, #20): structured machine
//! error documents are owned by #22/ADR-15 and are not decided here, so
//! error rows in machine mode assert today's text diagnostic on stderr
//! with classified exit codes and empty stdout. Those assertions are
//! explicitly interim: they pin exit/stream invariants, not an error
//! schema, and are replaced when #22's document seam lands. Success
//! payloads are terminated once (added only if missing), also interim
//! framing pending ADR-15.
//!
//! This target compiles in both feature configurations: with `json`
//! the global `--json` layer exists; without it, machine mode is
//! unavailable and the feature-off rows assert that.

use std::{
    process::ExitCode,
    sync::atomic::{AtomicUsize, Ordering},
};

use coconsole::__internal::{NativeValue, PreservedNative, normalize_command_output_preserved};
use coconsole::{
    Application as App, CommandError, CommandOutput, Commands as AppCommands, OutputMode, command,
};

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
    const JSON_CAPABLE: bool = <Self as CommandOutput>::JSON_CAPABLE;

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
    })
    .unwrap();
    App::new("tool").commands(commands).unwrap()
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

    // ExitCode emits no payload and carries its explicit status.
    let outcome = run(&["tool", "--json", "status-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::from(7));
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
fn machine_error_rows_keep_the_text_diagnostic_as_interim_staging() {
    // INTERIM (#20 staging, #22 owns the document): assert only the
    // invariants that survive the ADR-15 schema — classified exit
    // code, empty stdout, diagnostic on stderr — with today's text
    // message. Replaced when the structured-error seam lands.
    let outcome = app().try_run_with_args(["tool", "--json", "failing-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::FAILURE);
    assert_eq!(outcome.stdout, "");
    assert_eq!(outcome.stderr, "boom\n");

    let outcome = app().try_run_with_args(["tool", "--json", "usage-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::from(2));
    assert_eq!(outcome.stdout, "");
    assert_eq!(outcome.stderr, "bad input\n");

    // Per-call Machine reaches the same interim rows.
    let outcome =
        app().try_run_with_args_and_output_mode(["tool", "failing-cmd"], OutputMode::Machine);
    assert_eq!(outcome.exit_code, ExitCode::FAILURE);
    assert_eq!(outcome.stdout, "");
    assert_eq!(outcome.stderr, "boom\n");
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
