//! Regression probes for #206 before-hook dispatch covering the positions the
//! main integration test does not: failure at the first and last hook on the
//! asynchronous path, dependency injection into an awaited async before hook,
//! and help on the asynchronous path.

use std::{
    future::Future,
    pin::pin,
    sync::Mutex,
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};

use coconsole::__internal::{SyncOutcome, execute_root_async};
use coconsole::{Application, FrozenServices, Hooks, Services, command};

static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn record(value: impl Into<String>) {
    CALLS.lock().unwrap().push(value.into());
}

fn take_calls() -> Vec<String> {
    std::mem::take(&mut *CALLS.lock().unwrap())
}

fn complete<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let waker = Waker::noop();
    let mut context = Context::from_waker(waker);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return output;
        }
        assert!(
            Instant::now() < deadline,
            "future did not complete within the block_on deadline"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

mod hook_fns {
    use super::record;
    use coconsole::{CommandError, before, service};

    #[service]
    pub fn token() -> String {
        "tok".to_string()
    }

    #[before]
    pub fn first() -> Result<(), CommandError> {
        record("first");
        Ok(())
    }

    #[before]
    pub async fn async_first() -> Result<(), CommandError> {
        record("async_first");
        Ok(())
    }

    #[before]
    pub async fn async_with_token(token: String) -> Result<(), CommandError> {
        record(format!("async_token:{token}"));
        Ok(())
    }

    #[before]
    pub async fn async_fail() -> Result<(), CommandError> {
        record("async_fail");
        Err(CommandError::invalid_usage("async boom"))
    }
}

#[command]
async fn async_leaf() -> String {
    record("handler");
    "async-out".to_string()
}

fn registry() -> FrozenServices {
    let mut services = Services::new();
    services.register(hook_fns::token::SERVICE).unwrap();
    services.freeze()
}

fn returned(outcome: SyncOutcome) -> String {
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected handler result");
    };
    *value.downcast::<String>().unwrap()
}

#[test]
fn async_before_hook_dispatch_regressions() {
    // Failure at the first async position: nothing else runs.
    let set = Hooks::compose(|hooks| {
        hooks.register(hook_fns::async_fail::HOOK);
        hooks.register(hook_fns::async_first::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(async_leaf::COMMAND)
        .unwrap();
    let error = complete(execute_root_async(&app, None, ["tool"])).unwrap_err();
    assert_eq!(error.message(), "async boom");
    assert_eq!(error.exit_code(), 2);
    assert_eq!(take_calls(), ["async_fail"]);

    // Failure at the last async position: every earlier hook ran.
    let set = Hooks::compose(|hooks| {
        hooks.register(hook_fns::async_first::HOOK);
        hooks.register(hook_fns::first::HOOK);
        hooks.register(hook_fns::async_fail::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(async_leaf::COMMAND)
        .unwrap();
    complete(execute_root_async(&app, None, ["tool"])).unwrap_err();
    assert_eq!(take_calls(), ["async_first", "first", "async_fail"]);

    // Injected parameters resolve into an awaited async before hook.
    let set = Hooks::compose(|hooks| hooks.register(hook_fns::async_with_token::HOOK)).unwrap();
    let app = Application::new("tool")
        .services(registry())
        .hooks(set)
        .root(async_leaf::COMMAND)
        .unwrap();
    assert_eq!(
        returned(complete(execute_root_async(&app, None, ["tool"])).unwrap()),
        "async-out"
    );
    assert_eq!(take_calls(), ["async_token:tok", "handler"]);

    // Help on the asynchronous path runs no hooks.
    let set = Hooks::compose(|hooks| hooks.register(hook_fns::async_first::HOOK)).unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(async_leaf::COMMAND)
        .unwrap();
    assert!(matches!(
        complete(execute_root_async(&app, None, ["tool", "--help"])).unwrap(),
        SyncOutcome::Display(_)
    ));
    assert_eq!(take_calls(), Vec::<String>::new());
}
