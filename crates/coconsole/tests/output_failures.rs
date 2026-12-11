//! Slice D exit-status matrix (#24 / 06.14, decisions D24-D26).
//!
//! Enumerated cases owned by 06.14:
//! - custom codes are validated at construction against the
//!   per-platform range (Unix `3..=127`; Windows `3..=255` excluding
//!   `141`); codes `0`/`1`/`2` and the platform signal reserves
//!   (Unix `128+n`; Windows `141`) are rejected with
//!   [`InvalidCustomCode`];
//! - standard meanings are unchanged (`general` -> 1,
//!   `invalid_usage` -> 2) in the machine truth table;
//! - a validated custom code keeps its value in the machine error
//!   document;
//! - a native `ExitCode` return reduces to binary success/failure
//!   (status 0 on `SUCCESS`, status 1 otherwise) in both text and
//!   machine rendering (D25), while a validated `custom` failure
//!   keeps its code.
//!
//! Broken-pipe, partial-write, and flush-failure classes are owned
//! by 06.17 (#27): the only status mapping shared with 06.14 is
//! that a general failure (and, per D36, other write/render
//! failures) maps to status 1; this target asserts that mapping
//! for the failure classes it covers and leaves the stream-failure
//! rows to #27. Machine stderr stays the single ADR-28 document
//! for every failure row: construction validation makes an
//! out-of-range custom code unrepresentable through `custom`, so
//! no second stderr line and no post-document collapse can occur.

use std::process::ExitCode;

use coconsole::__internal::{normalize_native_return, render_text};
use coconsole::{CommandError, InvalidCustomCode, MachineErrorDocument};

/// Codes that must construct on the host platform and keep their
/// value as the failure's exit code.
#[cfg(not(windows))]
const HOST_VALID: [u16; 4] = [3, 7, 42, 127];

#[cfg(windows)]
const HOST_VALID: [u16; 5] = [3, 7, 42, 140, 255];

/// Codes that must be rejected at construction on the host
/// platform: the standard meanings `0`/`1`/`2`, the platform
/// signal reserves, and everything above the platform maximum.
#[cfg(not(windows))]
const HOST_INVALID: [u16; 8] = [0, 1, 2, 128, 141, 255, 256, u16::MAX];

#[cfg(windows)]
const HOST_INVALID: [u16; 6] = [0, 1, 2, 141, 256, u16::MAX];

#[test]
fn valid_custom_codes_construct_and_keep_their_value() {
    for code in HOST_VALID {
        let error = CommandError::custom(code, "policy rejected")
            .unwrap_or_else(|invalid| panic!("custom({code}) must construct: {invalid}"));
        assert_eq!(error.exit_code(), code, "custom({code})");
    }
}

#[test]
fn invalid_custom_codes_are_rejected_at_construction_with_the_code() {
    for code in HOST_INVALID {
        let invalid = CommandError::custom(code, "policy rejected")
            .expect_err(&format!("custom({code}) must be rejected at construction"));
        assert_eq!(invalid.code(), code, "custom({code})");
        assert_eq!(
            invalid.to_string(),
            format!("invalid custom exit code: {code}"),
            "custom({code})"
        );
        let _: &dyn std::error::Error = &invalid;
    }
    // The rejection is the typed error, matchable by name.
    assert!(matches!(
        CommandError::custom(1, "clash"),
        Err(InvalidCustomCode { .. })
    ));
}

#[test]
fn native_exit_code_reduces_to_binary_in_text_rendering() {
    // D25: a native ExitCode return yields 0 on SUCCESS and 1 for
    // any non-zero code; a validated custom failure keeps its code.
    let render = |outcome| {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let status = render_text(outcome, &mut out, &mut err).unwrap();
        (status, out, err)
    };
    assert_eq!(
        render(normalize_native_return(Box::new(ExitCode::SUCCESS))),
        (ExitCode::SUCCESS, Vec::new(), Vec::new())
    );
    assert_eq!(
        render(normalize_native_return(Box::new(ExitCode::from(7)))),
        (ExitCode::FAILURE, Vec::new(), Vec::new())
    );
    let custom = CommandError::custom(7, "policy rejected").unwrap();
    assert_eq!(
        render(coconsole::__internal::CommandOutcome::Failure(custom)),
        (ExitCode::from(7), Vec::new(), b"policy rejected\n".to_vec())
    );
}

#[test]
fn standard_codes_keep_their_meanings() {
    assert_eq!(CommandError::general("boom").exit_code(), 1);
    assert_eq!(CommandError::invalid_usage("bad flag").exit_code(), 2);
}

#[test]
fn machine_document_rows_for_standard_and_custom_codes() {
    let general = MachineErrorDocument::new(Some(&CommandError::general("boom")), &[], &[]);
    assert_eq!(
        general.render_json(),
        "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"general_failure\",\
         \"message\":\"boom\",\"exit_code\":1},\
         \"secondary_failures\":[],\"diagnostics\":[]}"
    );

    let usage = MachineErrorDocument::new(Some(&CommandError::invalid_usage("bad flag")), &[], &[]);
    assert_eq!(
        usage.render_json(),
        "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"invalid_usage\",\
         \"message\":\"bad flag\",\"exit_code\":2},\
         \"secondary_failures\":[],\"diagnostics\":[]}"
    );

    let custom = CommandError::custom(7, "policy rejected").expect("7 is valid everywhere");
    let document = MachineErrorDocument::new(Some(&custom), &[], &[]);
    assert_eq!(
        document.render_json(),
        "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"custom\",\
         \"message\":\"policy rejected\",\"exit_code\":7},\
         \"secondary_failures\":[],\"diagnostics\":[]}"
    );
}
