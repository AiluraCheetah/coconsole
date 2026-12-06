// A local module with the same name as the canonical dependency must not
// capture absolute generated-code paths.
mod coconsole {
    #[allow(dead_code)]
    pub struct CommandDeclaration<T>(T);
}

// The canonical consumer exercises a typed synchronous invoker through the hidden ABI.
pub fn uses_hidden_command_contract() {
    let declaration = ::coconsole::__internal::CommandDeclaration::new("greet");
    let invoker = ::coconsole::__internal::SyncInvoker::new(|| "ok");
    let command = ::coconsole::__internal::SyncCommand::new(declaration, invoker);

    let _: &str = *command.declaration().meta();
    let _: fn() -> &'static str = *command.invoker().handler();
    let _mode: ::coconsole::__internal::ExecutionMode = command.execution_mode();
}
