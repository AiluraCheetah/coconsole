use ::renamed_facade::command;

// A struct with a handwritten lookalike marker is not an Args declaration.
// Both the metadata and the binder must require the actual group descriptor.
struct Handwritten;

impl Handwritten {
    const __COCONSOLE_ARGS: () = ();
}

#[command]
fn manual(#[args] group: Handwritten) {}

fn main() {}
