// The declarations below exercise diagnostics through a renamed facade dependency.
use renamed_facade::{service, singleton};

// Unknown options cannot enter the singleton binding grammar.
#[singleton(foo)]
fn options() -> u8 {
    0
}

// Singleton declarations apply to ordinary constructor functions only.
#[singleton]
struct NotAFunction;

// A function cannot request both lifetimes through two activation macros.
#[singleton]
#[service]
fn double_activated() -> u8 {
    0
}

// Repeating the same activation is ambiguous and rejected as well.
#[singleton]
#[singleton]
fn repeated() -> u8 {
    0
}

fn main() {}
