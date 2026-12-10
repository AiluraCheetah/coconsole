// The declarations below exercise diagnostics through a renamed facade dependency.
use renamed_facade::{service, singleton};

// Constructor generics are unsupported, matching #[service] restrictions.
#[singleton]
fn generic<T>(value: T) -> T { value }

// Dependencies must be owned rather than borrowed.
#[singleton]
fn borrowed(value: &Dep) -> Dep { value.clone() }
struct Dep;

// Service dependencies require simple named bindings.
#[singleton]
fn destructured((a, b): (u8, u8)) -> u8 { a + b }

// Command-input markers are not valid service dependency declarations.
#[singleton]
fn marked(#[arg] value: u8) -> u8 { value }

// Unsafe constructors are rejected by the shared service-analysis pipeline.
#[singleton]
unsafe fn unsafe_constructor() -> u8 { 0 }

// Return types must be explicit and nameable in descriptor metadata.
#[singleton]
fn opaque() -> impl Sized { 0u8 }

// Unknown options cannot enter the singleton binding grammar.
#[singleton(foo)]
fn options() -> u8 { 0 }

// Singleton declarations apply to ordinary constructor functions only.
#[singleton]
struct NotAFunction;

// A function cannot request both lifetimes through two activation macros.
#[singleton]
#[service]
fn double_activated() -> u8 { 0 }

// Repeating the same activation is ambiguous and rejected as well.
#[singleton]
#[singleton]
fn repeated() -> u8 { 0 }

fn main() {}
