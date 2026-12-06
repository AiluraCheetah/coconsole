// A local module with the same name as the aliased dependency must not
// capture absolute generated-code paths.
mod renamed_console {
    #[allow(dead_code)]
    pub struct CommandDeclaration<T>(T);
}

// The renamed dependency must expose the same hidden ABI for an asynchronous invoker.
pub fn uses_hidden_command_contract() {
    let declaration = ::renamed_console::__internal::CommandDeclaration::new("greet");
    let invoker = ::renamed_console::__internal::AsyncInvoker::new(|| async { "ok" });
    let command = ::renamed_console::__internal::AsyncCommand::new(declaration, invoker);

    let _: &str = *command.declaration().meta();
    let _handler = *command.invoker().handler();
    let _mode: ::renamed_console::__internal::ExecutionMode = command.execution_mode();
}
