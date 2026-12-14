//! Downstream E2E scenarios for declarative `#[validate(...)]` on
//! command inputs (#99 follow-up): Args fields and direct
//! parameters validate at bind/invoke time, before the handler.
//! Built as an isolated crate by run-fixtures.py with the facade
//! and validation crates under renamed aliases.

use std::process::ExitCode;

use renamed_facade::{Application, Args, CommandError, command};
use renamed_validation::{ValidationError, Validator};

#[derive(Args)]
struct ServeInputs {
    #[validate(int(min = 1, max = 65535))]
    #[arg]
    port: u16,
    #[flag(short = 'j')]
    #[validate(custom = EvenJobs)]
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

/// Inherent `validate` must NOT shadow the trait implementation:
/// generated code calls the trait via UFCS, so jobs=3 still fails.
struct SneakyJobs;

impl SneakyJobs {
    fn validate(&self, _value: &u16, _field: &str) -> Result<(), ValidationError> {
        Ok(())
    }
}

impl Validator<u16> for SneakyJobs {
    fn validate(&self, value: &u16, field: &str) -> Result<(), ValidationError> {
        if value.is_multiple_of(2) {
            Ok(())
        } else {
            Err(ValidationError::new(field, "jobs must be even"))
        }
    }
}

#[derive(Args)]
struct SneakyInputs {
    #[arg]
    name: String,
    #[flag(short = 'j')]
    #[validate(custom = SneakyJobs)]
    jobs: u16,
}

#[command]
fn serve(#[args] inputs: ServeInputs) -> Result<String, CommandError> {
    Ok(format!(
        "listening port={} jobs={}",
        inputs.port, inputs.jobs
    ))
}

#[command]
fn sneaky(#[args] inputs: SneakyInputs) -> Result<String, CommandError> {
    Ok(format!("sneaky jobs={}", inputs.jobs))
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

#[command]
fn pair(
    #[flag] password: Option<String>,
    #[validate(matches = password)]
    #[flag]
    confirm: Option<String>,
) -> Result<String, CommandError> {
    let _ = (&password, &confirm);
    Ok("pair ok".to_string())
}

fn main() {
    let app = Application::new("serve").root(serve::COMMAND).unwrap();
    let ok = app.try_run_with_args(["serve", "8080", "-j", "4", "--token", "s3cret"]);
    assert_eq!(ok.exit_code, ExitCode::from(0), "stderr: {}", ok.stderr);
    assert!(ok.stdout.contains("listening"), "{}", ok.stdout);

    let bad_port = app.try_run_with_args(["serve", "0", "-j", "4", "--token", "s3cret"]);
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

    let missing_token = app.try_run_with_args(["serve", "8080", "-j", "4"]);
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

    let sneaky_app = Application::new("sneaky").root(sneaky::COMMAND).unwrap();
    let shadowed = sneaky_app.try_run_with_args(["sneaky", "x", "-j", "3"]);
    assert_eq!(shadowed.exit_code, ExitCode::from(2), "{}", shadowed.stderr);
    assert!(shadowed.stderr.contains("even"), "{}", shadowed.stderr);
    let unshadowed = sneaky_app.try_run_with_args(["sneaky", "x", "-j", "4"]);
    assert_eq!(
        unshadowed.exit_code,
        ExitCode::from(0),
        "{}",
        unshadowed.stderr
    );

    let direct_app = Application::new("direct").root(direct::COMMAND).unwrap();
    let ok = direct_app.try_run_with_args(["direct", "8080", "s3cret", "s3cret"]);
    assert_eq!(ok.exit_code, ExitCode::from(0), "stderr: {}", ok.stderr);

    let mismatch = direct_app.try_run_with_args(["direct", "8080", "s3cret", "different"]);
    assert_eq!(mismatch.exit_code, ExitCode::from(2));
    assert!(mismatch.stderr.contains("confirm"), "{}", mismatch.stderr);
    assert!(
        !mismatch.stderr.contains("different"),
        "{}",
        mismatch.stderr
    );
    assert!(!mismatch.stderr.contains("s3cret"), "{}", mismatch.stderr);

    let pair_app = Application::new("pair").root(pair::COMMAND).unwrap();
    let ok = pair_app.try_run_with_args(["pair", "--password", "pw", "--confirm", "pw"]);
    assert_eq!(ok.exit_code, ExitCode::from(0), "stderr: {}", ok.stderr);

    let vacant = pair_app.try_run_with_args(["pair", "--confirm", "pw"]);
    assert_eq!(vacant.exit_code, ExitCode::from(2), "{}", vacant.stderr);
    assert!(
        vacant.stderr.contains("does not match password field"),
        "{}",
        vacant.stderr
    );

    let both_absent = pair_app.try_run_with_args(["pair"]);
    assert_eq!(
        both_absent.exit_code,
        ExitCode::from(0),
        "{}",
        both_absent.stderr
    );

    println!("command-validation fixture PASS");
}
