//! Durable verifier probes for #201 (S1-S3): the flavor tag defaults to
//! `current_thread`, opting in does not change the caller-polled path, and
//! the declared flavor is stable across repeated invocations.

#![cfg(feature = "tokio-multithread")]

use coconsole::{
    __internal::{SyncOutcome, TokioFlavor, execute_root_async, execute_root_tokio},
    Application, command,
};
use tokio::runtime::{Handle, RuntimeFlavor};

#[test]
fn flavor_defaults_to_current_thread() {
    assert_eq!(TokioFlavor::default(), TokioFlavor::CurrentThread);
}

#[test]
fn opt_in_does_not_change_the_caller_polled_path() {
    #[command]
    async fn show() -> String {
        format!("{:?}", Handle::current().runtime_flavor())
    }

    let app = Application::new("tool")
        .tokio_multithread()
        .root(show::COMMAND)
        .unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    runtime.block_on(async {
        let SyncOutcome::Returned(value) = execute_root_async(&app, None, ["tool"]).await.unwrap()
        else {
            panic!("expected handler result")
        };
        assert_eq!(*value.downcast::<String>().unwrap(), "CurrentThread");
    });
}

#[test]
fn flavor_is_stable_across_repeated_invocations() {
    #[command]
    async fn show() -> String {
        format!("{:?}", Handle::current().runtime_flavor())
    }

    let app = Application::new("tool")
        .tokio_multithread()
        .root(show::COMMAND)
        .unwrap();
    for _ in 0..2 {
        let SyncOutcome::Returned(value) = execute_root_tokio(&app, None, ["tool"]).unwrap() else {
            panic!("expected handler result")
        };
        assert_eq!(*value.downcast::<String>().unwrap(), "MultiThread");
    }
}
