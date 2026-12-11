//! Slice C structured machine errors (#22 / 06.12, decision package P3).
//!
//! These cases pin the machine error document decided for P3 (maintainer
//! decision via the stage coordinator, 2026-12-11; recorded as the ADR-28
//! proposal): one versioned JSON document as the whole stderr payload in
//! machine mode, `version` a semver string starting at `1.0.0`, the primary
//! error mapped from core `CommandError`, secondary failures and
//! diagnostics folded into the same document, and kinds spelled from the
//! existing core values with no new taxonomy.
//!
//! Mode activation plumbing and the activation cases of this target belong
//! to #20; the cases here cover only the structured-error document, its
//! mapping, and its folding, and must not be overwritten by #20's cases.

use std::error::Error;
use std::fmt;

use coconsole::{
    CommandError, LifecyclePhase, MachineDiagnostic, MachineErrorDocument, MessageLevel,
    SecondaryFailure,
};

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
    let document =
        MachineErrorDocument::new(Some(&CommandError::custom(7, "policy rejected")), &[], &[]);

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
            CommandError::custom(7, "cleanup a failed"),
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
        CommandError::custom(3, "after failed"),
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
