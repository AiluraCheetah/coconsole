use ::renamed_facade::command;

// A direct false cfg removes both the original function and its companion.
#[command]
#[cfg(any())]
fn disabled() {}

// Nested cfg_attr must gate the companion just like a direct cfg.
#[command]
#[cfg_attr(all(), cfg_attr(all(), cfg(any())))]
fn disabled_nested() {}

mod private_scope {
    // This private handler's companion must not become public.
    #[::renamed_facade::command]
    fn private() {}
}

fn main() {
    // The handler and descriptor are checked separately so a leaked companion cannot pass.
    disabled();
    let _ = disabled::COMMAND;
    // The two lookups are repeated for a nested conditional declaration.
    disabled_nested();
    let _ = disabled_nested::COMMAND;
    // A caller outside the defining module cannot access its private descriptor.
    let _ = private_scope::private::COMMAND;
}
