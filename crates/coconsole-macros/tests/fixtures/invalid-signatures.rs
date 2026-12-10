use coconsole_macro_probe::signature_probe;

// Generic handlers are outside the supported adapter signature; the generic list is identified.
#[signature_probe("")]
fn generic<T>() {}

// Parentheses and a static lifetime must not hide a borrowed injected service.
#[signature_probe("")]
fn borrowed(service: (&'static u32)) {}

// An unsafe handler must be rejected at the unsafe keyword.
#[signature_probe("")]
unsafe fn unsafe_handler() {}

// Destructuring has no single parameter name for the descriptor.
#[signature_probe("")]
fn destructured((a, b): (u32, u32)) {}

// The second input source marker is reported instead of either marker being selected.
#[signature_probe("")]
fn ambiguous(#[arg] #[flag] value: bool) {}

// An opaque return does not provide a type the generator can preserve.
#[signature_probe("")]
fn opaque() -> impl Sized {}

fn main() {}
