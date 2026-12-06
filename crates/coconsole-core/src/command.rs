//! Parser-neutral command contracts.
//!
//! These types preserve static declaration information and keep typed invoker
//! construction separate from parsing, execution, I/O and registration.

/// Static declaration information for a command.
///
/// The metadata type is caller-owned so the effective metadata model can evolve
/// without changing this contract.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CommandDeclaration<M> {
    meta: M,
}

impl<M> CommandDeclaration<M> {
    /// Wrap static declaration metadata.
    pub const fn new(meta: M) -> Self {
        Self { meta }
    }

    /// The preserved declaration metadata.
    pub const fn meta(&self) -> &M {
        &self.meta
    }
}

/// A typed synchronous command invoker.
///
/// Construction is separate from parsing, execution, I/O and registration.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SyncInvoker<H> {
    handler: H,
}

impl<H> SyncInvoker<H> {
    /// Wrap a typed synchronous handler.
    pub const fn new(handler: H) -> Self {
        Self { handler }
    }

    /// The typed synchronous handler.
    pub const fn handler(&self) -> &H {
        &self.handler
    }
}

/// A typed asynchronous command invoker.
///
/// Construction is separate from parsing, execution, I/O and registration.
/// The handler may return a future; this contract does not poll it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AsyncInvoker<H> {
    handler: H,
}

impl<H> AsyncInvoker<H> {
    /// Wrap a typed asynchronous handler.
    pub const fn new(handler: H) -> Self {
        Self { handler }
    }

    /// The typed asynchronous handler.
    pub const fn handler(&self) -> &H {
        &self.handler
    }
}

/// A synchronous command contract: static declaration plus typed invoker.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SyncCommand<M, H> {
    declaration: CommandDeclaration<M>,
    invoker: SyncInvoker<H>,
}

impl<M, H> SyncCommand<M, H> {
    /// Create a synchronous command from declaration metadata and a typed invoker.
    pub const fn new(declaration: CommandDeclaration<M>, invoker: SyncInvoker<H>) -> Self {
        Self {
            declaration,
            invoker,
        }
    }

    /// The static declaration information.
    pub const fn declaration(&self) -> &CommandDeclaration<M> {
        &self.declaration
    }

    /// The typed synchronous invoker.
    pub const fn invoker(&self) -> &SyncInvoker<H> {
        &self.invoker
    }
}

/// An asynchronous command contract: static declaration plus typed invoker.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AsyncCommand<M, H> {
    declaration: CommandDeclaration<M>,
    invoker: AsyncInvoker<H>,
}

impl<M, H> AsyncCommand<M, H> {
    /// Create an asynchronous command from declaration metadata and a typed invoker.
    pub const fn new(declaration: CommandDeclaration<M>, invoker: AsyncInvoker<H>) -> Self {
        Self {
            declaration,
            invoker,
        }
    }

    /// The static declaration information.
    pub const fn declaration(&self) -> &CommandDeclaration<M> {
        &self.declaration
    }

    /// The typed asynchronous invoker.
    pub const fn invoker(&self) -> &AsyncInvoker<H> {
        &self.invoker
    }
}

#[cfg(test)]
mod tests {
    use super::{AsyncCommand, AsyncInvoker, CommandDeclaration, SyncCommand, SyncInvoker};
    use core::future::{Future, Ready, ready};

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    struct Meta {
        name: &'static str,
    }

    fn greet(name: &str) -> String {
        format!("Hello, {name}!")
    }

    fn greet_async(name: &str) -> Ready<String> {
        ready(format!("Hello, {name}!"))
    }

    #[test]
    fn sync_command_constructs_statically_and_preserves_declaration() {
        static DECLARATION: CommandDeclaration<Meta> =
            CommandDeclaration::new(Meta { name: "greet" });
        static COMMAND: SyncCommand<Meta, fn(&str) -> String> =
            SyncCommand::new(DECLARATION, SyncInvoker::new(greet));

        assert_eq!(COMMAND.declaration().meta().name, "greet");
        assert_eq!((COMMAND.invoker().handler())("World"), "Hello, World!");
    }

    #[test]
    fn async_command_constructs_statically_and_keeps_future_unpolled() {
        static DECLARATION: CommandDeclaration<Meta> =
            CommandDeclaration::new(Meta { name: "greet" });
        static COMMAND: AsyncCommand<Meta, fn(&str) -> Ready<String>> =
            AsyncCommand::new(DECLARATION, AsyncInvoker::new(greet_async));

        assert_eq!(COMMAND.declaration().meta().name, "greet");

        let future = (COMMAND.invoker().handler())("World");
        fn assert_future<F: Future<Output = String>>(_: &F) {}
        assert_future(&future);
        drop(future);
    }

    #[test]
    fn sync_and_async_shapes_are_distinct() {
        let declaration = CommandDeclaration::new(Meta { name: "greet" });
        let sync = SyncCommand::new(declaration, SyncInvoker::new(greet));
        let async_command = AsyncCommand::new(declaration, AsyncInvoker::new(greet_async));

        let sync_handler: fn(&str) -> String = *sync.invoker().handler();
        let async_handler: fn(&str) -> Ready<String> = *async_command.invoker().handler();

        assert_eq!(sync_handler("World"), "Hello, World!");

        let future = async_handler("World");
        fn assert_future<F: Future<Output = String>>(_: &F) {}
        assert_future(&future);
        drop(future);

        fn accepts_sync<M, H>(_: &SyncCommand<M, H>) {}
        fn accepts_async<M, H>(_: &AsyncCommand<M, H>) {}
        accepts_sync(&sync);
        accepts_async(&async_command);
    }
}
