use coconsole_macro_probe::signature_probe;

#[signature_probe("")]
fn generic<T>() {}

#[signature_probe("")]
fn borrowed(service: (&'static u32)) {}

#[signature_probe("")]
unsafe fn unsafe_handler() {}

#[signature_probe("")]
fn destructured((a, b): (u32, u32)) {}

#[signature_probe("")]
fn ambiguous(#[arg] #[flag] value: bool) {}

#[signature_probe("")]
fn opaque() -> impl Sized {}

fn main() {}
