use ::renamed_facade::command;

// Only the boolean literal false is accepted: a command can disable
// machine mode but cannot force-enable it.
#[command(machine = true)]
fn forced() {}

// A non-boolean value is rejected at the declaration.
#[command(machine = 1)]
fn counted() {}

// The machine option may be declared only once.
#[command(machine = false, machine = false)]
fn twice() {}

#[command]
fn plain() {}
fn main() {}
