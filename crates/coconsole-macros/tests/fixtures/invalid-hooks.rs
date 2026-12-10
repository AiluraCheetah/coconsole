use renamed_facade::{CommandError, after, before, command, finally};

#[before]
pub fn generic<T>(value: T) -> Result<(), CommandError> {
    Ok(())
}

#[before]
pub fn borrowed(value: &u32) -> Result<(), CommandError> {
    Ok(())
}

#[before]
pub unsafe fn unsafe_hook() -> Result<(), CommandError> {
    Ok(())
}

#[before]
pub fn marked(#[flag] value: u32) -> Result<(), CommandError> {
    Ok(())
}

#[before]
pub fn wrong_unit() -> u32 { 0 }

#[before]
pub fn wrong_return() -> String {
    String::new()
}

#[before]
pub extern "C" fn abi_hook() -> Result<(), CommandError> {
    Ok(())
}

#[before(extra)]
pub fn with_option() -> Result<(), CommandError> {
    Ok(())
}

#[before]
#[after]
pub fn stacked() -> Result<(), CommandError> {
    Ok(())
}

#[before]
pub fn destructured((a, b): (u32, u32)) -> Result<(), CommandError> {
    let _ = (a, b);
    Ok(())
}

#[before]
pub fn self_hook(self) -> Result<(), CommandError> {
    Ok(())
}

#[finally]
pub struct NotAFunction;

#[command]
#[before]
pub fn cross_command() -> Result<(), CommandError> {
    Ok(())
}

#[before]
pub fn context_param(context: &renamed_facade::ExecutionContext) -> Result<(), CommandError> {
    let _ = context;
    Ok(())
}

#[before]
pub fn wrong_error() -> Result<(), String> {
    Ok(())
}

#[before]
pub fn wrong_ok() -> Result<u8, CommandError> {
    Ok(0)
}

type Alias = CommandError;
#[before]
pub fn alias_error() -> Result<(), Alias> {
    Ok(())
}

#[before]
pub fn inferred(value: _) -> Result<(), CommandError> {
    let _ = value;
    Ok(())
}

#[before]
pub fn where_clause() -> Result<(), CommandError>
where
    u32: Sized,
{
    Ok(())
}

#[before]
pub const fn const_hook() -> Result<(), CommandError> {
    Ok(())
}

#[before]
pub fn cfg_param(#[cfg(any())] value: u32) -> Result<(), CommandError> {
    let _ = value;
    Ok(())
}

#[before]
#[before]
pub fn twice() -> Result<(), CommandError> {
    Ok(())
}

#[before]
pub unsafe extern "C" fn variadic(values: ...) -> Result<(), CommandError> {
    Ok(())
}

#[before]
pub fn custom_arc(value: custom::Arc<u32>) -> Result<(), CommandError> {
    let _ = value;
    Ok(())
}

fn main() {}
