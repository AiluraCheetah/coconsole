use coconsole_macro_probe::descriptor_probe;

#[descriptor_probe(descriptor)]
fn handler() {}

// The generated sibling and this function share a name; reject the conflict at this declaration.
fn descriptor() {}

fn main() {}
