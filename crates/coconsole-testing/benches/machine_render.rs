//! Machine error document build + render cost (owned public path) and
//! full output-pipeline cost through the captured in-process entry.
//!
//! Run with `cargo bench -p coconsole-testing --bench machine_render --locked`.
//! The pipeline renders through a borrowed internal path with the
//! same bytes; this bench prices the public owned document the item
//! targeted (per-message clones and uncapped buffer growth).
//! The `pipeline_*` cases drive the public captured entry
//! (`try_run_with_args[_and_output_mode]`) end to end — parse,
//! dispatch (handler and hooks), normalize, render, and write into
//! the captured in-memory sinks — with the same primary/secondary/
//! message shapes as the owned-document cases they overlap, so the
//! pipeline share is the difference between the paired labels.
//! Handler and hook bodies are trivial; the long-message handler
//! builds its 8 KiB error per invocation.
//! Mean ns/op in one process on one host; local signal only.

use std::hint::black_box;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use coconsole::{
    Application, CommandError, CommandSet, Commands, Console, HookSet, Hooks, LifecyclePhase,
    MachineDiagnostic, MachineErrorDocument, MessageLevel, OutputMode, SecondaryFailure, Services,
    command, finally,
};

fn measure(label: &str, iterations: u32, mut run: impl FnMut()) {
    run();
    let start = Instant::now();
    for _ in 0..iterations {
        run();
    }
    let elapsed = start.elapsed();
    println!(
        "{label}: {} ns/op over {iterations} iterations",
        elapsed.as_nanos() / u128::from(iterations)
    );
}

fn secondaries(count: usize) -> Vec<SecondaryFailure> {
    (0..count)
        .map(|index| {
            SecondaryFailure::new(
                LifecyclePhase::Finally,
                CommandError::general(format!("cleanup {index} failed")),
            )
        })
        .collect()
}

fn diagnostics(count: usize) -> Vec<MachineDiagnostic> {
    (0..count)
        .map(|index| MachineDiagnostic::new(MessageLevel::Warning, format!("note {index}")))
        .collect()
}

#[command]
fn fail() -> Result<String, CommandError> {
    Err(CommandError::general("handler failed"))
}

#[command]
fn fail_long() -> Result<String, CommandError> {
    Err(CommandError::general("x".repeat(8192)))
}

#[command]
fn ok() -> String {
    "ok".to_string()
}

#[command]
fn fail_with_notes(console: Arc<Console>) -> Result<String, CommandError> {
    for index in 0..10 {
        console
            .message(MessageLevel::Warning, &format!("note {index}"))
            .expect("diagnostic records into the capture");
    }
    Err(CommandError::general("handler failed"))
}

macro_rules! failing_finally {
    ($name:ident, $message:literal) => {
        #[finally]
        pub fn $name() -> Result<(), CommandError> {
            Err(CommandError::general($message))
        }
    };
}

failing_finally!(finally_fail_0, "cleanup 0 failed");
failing_finally!(finally_fail_1, "cleanup 1 failed");
failing_finally!(finally_fail_2, "cleanup 2 failed");
failing_finally!(finally_fail_3, "cleanup 3 failed");
failing_finally!(finally_fail_4, "cleanup 4 failed");
failing_finally!(finally_fail_5, "cleanup 5 failed");
failing_finally!(finally_fail_6, "cleanup 6 failed");
failing_finally!(finally_fail_7, "cleanup 7 failed");
failing_finally!(finally_fail_8, "cleanup 8 failed");
failing_finally!(finally_fail_9, "cleanup 9 failed");

fn one_failing_hook() -> HookSet {
    Hooks::compose(|hooks| {
        hooks.register(finally_fail_0::HOOK);
    })
    .expect("one failing hook composes")
}

fn ten_failing_hooks() -> HookSet {
    Hooks::compose(|hooks| {
        hooks.register(finally_fail_0::HOOK);
        hooks.register(finally_fail_1::HOOK);
        hooks.register(finally_fail_2::HOOK);
        hooks.register(finally_fail_3::HOOK);
        hooks.register(finally_fail_4::HOOK);
        hooks.register(finally_fail_5::HOOK);
        hooks.register(finally_fail_6::HOOK);
        hooks.register(finally_fail_7::HOOK);
        hooks.register(finally_fail_8::HOOK);
        hooks.register(finally_fail_9::HOOK);
    })
    .expect("ten failing hooks compose")
}

fn fail_commands() -> CommandSet {
    Commands::compose(|commands| {
        commands.register(fail::COMMAND);
    })
    .expect("fail leaf composes")
}

mod console_decl {
    use std::io::{Cursor, sink};

    use coconsole::{Console, Streams, singleton};

    #[singleton]
    pub fn console() -> Console {
        Console::with_streams(Streams::new(Cursor::new(Vec::new()), sink(), sink()))
    }
}

fn main() {
    let primary = CommandError::general("handler failed");
    let none: Vec<SecondaryFailure> = Vec::new();
    let sec_1 = secondaries(1);
    let sec_10 = secondaries(10);
    let sec_100 = secondaries(100);
    let diag_10 = diagnostics(10);
    let no_diag: Vec<MachineDiagnostic> = Vec::new();

    // Render-only: document built once, JSON assembly per iteration.
    let built = MachineErrorDocument::new(Some(&primary), &sec_10, &diag_10);
    measure("render_prebuilt_10s_10d", 20_000, || {
        black_box(built.render_json().len());
    });

    // Build + render: the owned mapping clones every message.
    measure("build_render_0s_0d", 20_000, || {
        let document = MachineErrorDocument::new(Some(&primary), &none, &no_diag);
        black_box(document.render_json().len());
    });
    measure("build_render_1s_0d", 20_000, || {
        let document = MachineErrorDocument::new(Some(&primary), &sec_1, &no_diag);
        black_box(document.render_json().len());
    });
    measure("build_render_10s_0d", 20_000, || {
        let document = MachineErrorDocument::new(Some(&primary), &sec_10, &no_diag);
        black_box(document.render_json().len());
    });
    measure("build_render_100s_0d", 2_000, || {
        let document = MachineErrorDocument::new(Some(&primary), &sec_100, &no_diag);
        black_box(document.render_json().len());
    });

    // One long primary message dominates escaping/copying.
    let long_primary = CommandError::general("x".repeat(8192));
    measure("build_render_long_message_8k", 2_000, || {
        let document = MachineErrorDocument::new(Some(&long_primary), &none, &no_diag);
        black_box(document.render_json().len());
    });

    // Full pipeline: the same shapes through the captured in-process
    // entry, which normalizes, renders, and writes into in-memory
    // sinks. Equivalence smoke first, so a mis-shaped case fails
    // here instead of pricing the wrong path.
    let fail_app = Application::new("tool")
        .commands(fail_commands())
        .expect("fail app composes");
    let fail_1s_app = Application::new("tool")
        .hooks(one_failing_hook())
        .commands(fail_commands())
        .expect("one-secondary app composes");
    let fail_10s_app = Application::new("tool")
        .hooks(ten_failing_hooks())
        .commands(fail_commands())
        .expect("ten-secondary app composes");
    let fail_long_app = Application::new("tool")
        .commands(
            Commands::compose(|commands| {
                commands.register(fail_long::COMMAND);
            })
            .expect("fail-long leaf composes"),
        )
        .expect("fail-long app composes");
    let mut diag_services = Services::new();
    diag_services
        .register(console_decl::console::SERVICE)
        .expect("console service registers");
    let fail_notes_app = Application::new("tool")
        .services(diag_services.freeze())
        .commands(
            Commands::compose(|commands| {
                commands.register(fail_with_notes::COMMAND);
            })
            .expect("fail-with-notes leaf composes"),
        )
        .expect("fail-with-notes app composes");
    let ok_app = Application::new("tool")
        .commands(
            Commands::compose(|commands| {
                commands.register(ok::COMMAND);
            })
            .expect("ok leaf composes"),
        )
        .expect("ok app composes");

    let smoke = fail_app.try_run_with_args_and_output_mode(["tool", "fail"], OutputMode::Machine);
    assert_eq!(smoke.exit_code, ExitCode::FAILURE);
    assert!(smoke.stderr.contains("handler failed"), "{}", smoke.stderr);
    let smoke =
        fail_1s_app.try_run_with_args_and_output_mode(["tool", "fail"], OutputMode::Machine);
    assert_eq!(smoke.exit_code, ExitCode::FAILURE);
    assert!(
        smoke.stderr.contains("cleanup 0 failed"),
        "{}",
        smoke.stderr
    );
    let smoke =
        fail_10s_app.try_run_with_args_and_output_mode(["tool", "fail"], OutputMode::Machine);
    assert_eq!(smoke.exit_code, ExitCode::FAILURE);
    assert!(
        smoke.stderr.contains("cleanup 0 failed"),
        "{}",
        smoke.stderr
    );
    assert!(
        smoke.stderr.contains("cleanup 9 failed"),
        "{}",
        smoke.stderr
    );
    let smoke =
        fail_long_app.try_run_with_args_and_output_mode(["tool", "fail-long"], OutputMode::Machine);
    assert_eq!(smoke.exit_code, ExitCode::FAILURE);
    assert!(smoke.stderr.len() > 8192, "{}", smoke.stderr.len());
    let smoke = fail_notes_app
        .try_run_with_args_and_output_mode(["tool", "fail-with-notes"], OutputMode::Machine);
    assert_eq!(smoke.exit_code, ExitCode::FAILURE);
    assert!(smoke.stderr.contains("note 9"), "{}", smoke.stderr);
    let smoke = ok_app.try_run_with_args(["tool", "ok"]);
    assert_eq!(smoke.exit_code, ExitCode::SUCCESS);
    assert_eq!(smoke.stdout, "ok\n");
    let smoke = fail_app.try_run_with_args(["tool", "fail"]);
    assert_eq!(smoke.exit_code, ExitCode::FAILURE);
    assert_eq!(smoke.stderr, "handler failed\n");

    measure("pipeline_machine_0s_0d", 20_000, || {
        black_box(
            fail_app.try_run_with_args_and_output_mode(["tool", "fail"], OutputMode::Machine),
        );
    });
    measure("pipeline_machine_1s_0d", 20_000, || {
        black_box(
            fail_1s_app.try_run_with_args_and_output_mode(["tool", "fail"], OutputMode::Machine),
        );
    });
    measure("pipeline_machine_10s_0d", 20_000, || {
        black_box(
            fail_10s_app.try_run_with_args_and_output_mode(["tool", "fail"], OutputMode::Machine),
        );
    });
    measure("pipeline_machine_0s_10d", 20_000, || {
        black_box(
            fail_notes_app.try_run_with_args_and_output_mode(
                ["tool", "fail-with-notes"],
                OutputMode::Machine,
            ),
        );
    });
    measure("pipeline_machine_long_message_8k", 2_000, || {
        black_box(
            fail_long_app
                .try_run_with_args_and_output_mode(["tool", "fail-long"], OutputMode::Machine),
        );
    });
    measure("pipeline_text_fail_0s", 20_000, || {
        black_box(fail_app.try_run_with_args(["tool", "fail"]));
    });
    measure("pipeline_text_ok", 20_000, || {
        black_box(ok_app.try_run_with_args(["tool", "ok"]));
    });
}
