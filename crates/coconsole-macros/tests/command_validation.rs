//! Declarative `#[validate(...)]` on command inputs (#99 follow-up):
//! validation declared on `#[derive(Args)]` fields and on direct
//! `#[command]` parameters runs at bind/invoke time, before the
//! handler, and failures surface as invalid-usage (exit 2).

use std::process::ExitCode;

use coconsole_validation::{ValidationError, Validator};
use renamed_facade::{Application, Args, CommandError, command};

#[derive(Args)]
struct ServeInputs {
    #[validate(int(min = 1, max = 65535))]
    #[arg]
    port: u16,
    #[validate(string(min_length = 1))]
    #[arg]
    contact: String,
    #[validate(custom = EvenJobs)]
    #[flag(short = 'j')]
    jobs: u16,
    #[validate(required)]
    #[flag]
    token: Option<String>,
}

struct EvenJobs;

impl Validator<u16> for EvenJobs {
    fn validate(&self, value: &u16, field: &str) -> Result<(), ValidationError> {
        if value.is_multiple_of(2) {
            Ok(())
        } else {
            Err(ValidationError::new(field, "jobs must be even"))
        }
    }
}

#[command]
fn serve(#[args] inputs: ServeInputs) -> Result<String, CommandError> {
    Ok(format!(
        "listening contact={} port={} jobs={}",
        inputs.contact, inputs.port, inputs.jobs
    ))
}

#[command]
fn direct(
    #[validate(int(min = 1))]
    #[arg]
    port: u16,
    #[arg] password: String,
    #[validate(matches = password)]
    #[arg]
    confirm: String,
) -> Result<String, CommandError> {
    let _ = (&password, &confirm);
    Ok(format!("port={port}"))
}

#[test]
fn args_fields_validate_at_bind_before_the_handler() {
    let app = Application::new("serve").root(serve::COMMAND).unwrap();

    let ok = app.try_run_with_args([
        "serve",
        "8080",
        "ops@example.com",
        "-j",
        "4",
        "--token",
        "s3cret",
    ]);
    assert_eq!(ok.exit_code, ExitCode::from(0), "stderr: {}", ok.stderr);
    assert!(ok.stdout.contains("listening"), "{}", ok.stdout);

    let bad_port = app.try_run_with_args([
        "serve",
        "0",
        "ops@example.com",
        "-j",
        "4",
        "--token",
        "s3cret",
    ]);
    assert_eq!(bad_port.exit_code, ExitCode::from(2));
    assert!(bad_port.stderr.contains("port"), "{}", bad_port.stderr);
    assert!(
        bad_port.stderr.contains("lower than"),
        "{}",
        bad_port.stderr
    );
    assert!(
        !bad_port.stdout.contains("listening"),
        "{}",
        bad_port.stdout
    );

    let bad_jobs = app.try_run_with_args([
        "serve",
        "8080",
        "ops@example.com",
        "-j",
        "3",
        "--token",
        "s3cret",
    ]);
    assert_eq!(bad_jobs.exit_code, ExitCode::from(2));
    assert!(bad_jobs.stderr.contains("jobs"), "{}", bad_jobs.stderr);
    assert!(bad_jobs.stderr.contains("even"), "{}", bad_jobs.stderr);

    let missing_token = app.try_run_with_args(["serve", "8080", "ops@example.com", "-j", "4"]);
    assert_eq!(bad_port.exit_code, ExitCode::from(2));
    assert_eq!(
        missing_token.exit_code,
        ExitCode::from(2),
        "{}",
        missing_token.stderr
    );
    assert!(
        missing_token.stderr.contains("token"),
        "{}",
        missing_token.stderr
    );
    assert!(
        !missing_token.stdout.contains("listening"),
        "{}",
        missing_token.stdout
    );
}

#[test]
fn direct_parameters_validate_in_the_adapter() {
    let app = Application::new("direct").root(direct::COMMAND).unwrap();

    let ok = app.try_run_with_args(["direct", "8080", "s3cret", "s3cret"]);
    assert_eq!(ok.exit_code, ExitCode::from(0), "stderr: {}", ok.stderr);
    assert!(ok.stdout.contains("port=8080"), "{}", ok.stdout);

    let bad_port = app.try_run_with_args(["direct", "0", "s3cret", "s3cret"]);
    assert_eq!(bad_port.exit_code, ExitCode::from(2));
    assert!(bad_port.stderr.contains("port"), "{}", bad_port.stderr);

    let mismatch = app.try_run_with_args(["direct", "8080", "s3cret", "different"]);
    assert_eq!(mismatch.exit_code, ExitCode::from(2));
    assert!(mismatch.stderr.contains("confirm"), "{}", mismatch.stderr);
    assert!(mismatch.stderr.contains("password"), "{}", mismatch.stderr);
    assert!(
        !mismatch.stderr.contains("different"),
        "{}",
        mismatch.stderr
    );
    assert!(!mismatch.stderr.contains("s3cret"), "{}", mismatch.stderr);
}
