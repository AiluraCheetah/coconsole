//! `#[flag(conflicts/requires)]` projects `FlagRules` through the macro surface.
//! Reproduce with `cargo test -p coconsole --test flag_rule_attributes --locked`.

use std::sync::atomic::{AtomicUsize, Ordering};

use coconsole::{
    __internal::{SyncOutcome, execute_root},
    Application, command,
};

#[test]
fn conflicts_are_rejected_before_the_handler_runs() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);

    #[command]
    fn publish(#[flag(conflicts = ["format"])] publish: bool, #[flag] format: String) -> String {
        CALLS.fetch_add(1, Ordering::Relaxed);
        format!("publish={publish} format={format}")
    }

    let app = Application::new("tool").root(publish::COMMAND).unwrap();
    let err = execute_root(&app, None, ["tool", "--publish", "--format", "json"]).unwrap_err();
    assert_eq!(err.exit_code(), 2);
    assert!(
        err.to_string().contains("conflicts with '--format'"),
        "{err}"
    );
    assert_eq!(CALLS.load(Ordering::Relaxed), 0);

    let outcome = execute_root(&app, None, ["tool", "--format", "json"]).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result");
    };
    assert_eq!(
        *value.downcast::<String>().unwrap(),
        "publish=false format=json"
    );
    assert_eq!(CALLS.load(Ordering::Relaxed), 1);
}

#[test]
fn requires_are_enforced_before_the_handler_runs() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);

    #[command]
    fn refresh(#[flag(requires = ["download"])] refresh: bool, #[flag] download: bool) -> String {
        CALLS.fetch_add(1, Ordering::Relaxed);
        format!("refresh={refresh} download={download}")
    }

    let app = Application::new("tool").root(refresh::COMMAND).unwrap();
    let err = execute_root(&app, None, ["tool", "--refresh"]).unwrap_err();
    assert_eq!(err.exit_code(), 2);
    assert!(err.to_string().contains("requires '--download'"), "{err}");
    assert_eq!(CALLS.load(Ordering::Relaxed), 0);

    let outcome = execute_root(&app, None, ["tool", "--refresh", "--download"]).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result");
    };
    assert_eq!(
        *value.downcast::<String>().unwrap(),
        "refresh=true download=true"
    );
    assert_eq!(CALLS.load(Ordering::Relaxed), 1);
}
