struct Amount(u8);
type Reply = u8;

mod local {
    use coconsole_macro_probe::descriptor_probe;

    // The renamed `renamed_facade` module shadows the Cargo alias at the expansion site.
    mod renamed_facade {
        mod __internal {}
    }

    // Sync argument and return types stay at the handler's lexical depth.
    #[descriptor_probe(sync_descriptor)]
    pub(super) fn sync(value: super::Amount) -> super::Reply {
        value.0 + 1
    }

    // The async adapter must preserve those paths without boxing the future.
    #[descriptor_probe(async_descriptor)]
    pub(super) async fn asynchronous(value: super::Amount) -> super::Reply {
        value.0 + 2
    }
}

// The `complete` helper in this fixture source polls a future
// once and panics if the poll is pending, exercising
// single-poll completion of the generated async descriptor
// invoker without boxing the underlying future.
fn complete<T>(future: impl std::future::Future<Output = T>) -> T {
    let mut future = std::pin::pin!(future);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    match future.as_mut().poll(&mut cx) {
        std::task::Poll::Ready(value) => value,
        std::task::Poll::Pending => panic!("fixture future must complete immediately"),
    }
}

// The generated synchronous descriptor can be instantiated in a const context.
fn main() {
    const MODE: renamed_facade::__internal::ExecutionMode =
        local::sync_descriptor().execution_mode();
    assert_eq!(MODE, ::renamed_facade::__internal::ExecutionMode::Sync);
    let sync = local::sync_descriptor();
    let asynchronous = local::async_descriptor();
    assert_eq!(
        asynchronous.execution_mode(),
        ::renamed_facade::__internal::ExecutionMode::Async
    );
    // Both generated invokers are checked against calls to the unchanged Rust handlers.
    assert_eq!(
        sync.declaration()
            .meta()
            .identity()
            .declared_name()
            .as_str(),
        "sync"
    );
    assert_eq!(
        (sync.invoker().handler())(Amount(4)),
        local::sync(Amount(4))
    );
    assert_eq!(
        complete((asynchronous.invoker().handler())(Amount(4))),
        complete(local::asynchronous(Amount(4))),
    );
}
