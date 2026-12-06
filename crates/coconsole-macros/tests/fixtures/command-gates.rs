use ::renamed_facade::command;

#[command]
#[cfg(any())]
fn disabled() {}

#[command]
#[cfg_attr(all(), cfg_attr(all(), cfg(any())))]
fn disabled_nested() {}

mod private_scope {
    #[::renamed_facade::command]
    fn private() {}
}

fn main() {
    disabled();
    let _ = disabled::COMMAND;
    disabled_nested();
    let _ = disabled_nested::COMMAND;
    let _ = private_scope::private::COMMAND;
}
