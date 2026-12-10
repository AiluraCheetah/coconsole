use coconsole_macro_probe::descriptor_probe;

#[descriptor_probe(descriptor)]
fn handler() {}

// The generated sibling and this function share a name; the conflict is rejected at this declaration.
fn descriptor() {}

fn main() {}
