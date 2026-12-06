// Control: a fixed canonical path works without an alias and fails when Cargo renames it.
use RUNTIME_IMPORT::fixed_path;

#[fixed_path] // primary
pub fn identity(value: u8) -> u8 {
    value
}

pub fn compare(value: u8) -> (u8, u8) {
    (identity(value), identity::invoke(value))
}
