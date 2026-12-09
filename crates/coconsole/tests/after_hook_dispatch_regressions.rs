//! Regression probes for #207 after-hook dispatch covering the positions the
//! main integration test does not: an async after-hook failure at the first
//! and last positions in reverse execution order, dependency injection into
//! an awaited async after hook, and help on the asynchronous path.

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
    use coconsole::{CommandError, after, service};

    #[service]
    pub fn token() -> String {
        "tok".to_string()
    }

    #[after]
    pub async fn async_after() -> Result<(), CommandError> {
        record("async_after");
        Ok(())
    }

    #[after]
    pub async fn async_with_token(token: String) -> Result<(), CommandError> {
        record(format!("async_token:{token}"));
        Ok(())
    }

    #[after]
    pub async fn async_fail() -> Result<(), CommandError> {
        record("async_fail");
        Err(CommandError::invalid_usage("async after boom"))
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
fn async_after_hook_dispatch_regressions() {
    // Failure first in reverse execution order (registered last): the
    // remaining after hook still runs and the primary result is preserved.
    let set = Hooks::compose(|hooks| {
        hooks.register(hook_fns::async_after::HOOK);
        hooks.register(hook_fns::async_fail::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(async_leaf::COMMAND)
        .unwrap();
    let outcome = complete(execute_root_async(&app, None, ["tool"])).unwrap();
    assert_eq!(returned(outcome), "async-out");
    assert_eq!(take_calls(), ["handler", "async_fail", "async_after"]);

    // Failure last in reverse execution order (registered first): every
    // earlier-executing hook ran and the primary result is preserved.
    let set = Hooks::compose(|hooks| {
        hooks.register(hook_fns::async_fail::HOOK);
        hooks.register(hook_fns::async_after::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(async_leaf::COMMAND)
        .unwrap();
    let outcome = complete(execute_root_async(&app, None, ["tool"])).unwrap();
    assert_eq!(returned(outcome), "async-out");
    assert_eq!(take_calls(), ["handler", "async_after", "async_fail"]);

    // Injected parameters resolve into an awaited async after hook.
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
    assert_eq!(take_calls(), ["handler", "async_token:tok"]);

    // Help on the asynchronous path runs no after hooks.
    let set = Hooks::compose(|hooks| hooks.register(hook_fns::async_after::HOOK)).unwrap();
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
