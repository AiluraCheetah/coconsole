use ::renamed_facade::service;

pub struct Database;

// A direct false cfg removes both the original constructor and its companion.
#[service]
#[cfg(any())]
fn disabled() -> Database {
    Database
}

// Nested cfg_attr must gate the companion just like a direct cfg.
#[service]
#[cfg_attr(all(), cfg_attr(all(), cfg(any())))]
fn disabled_nested() -> Database {
    Database
}

fn main() {
    // The constructor and descriptor are checked separately so a leaked companion cannot pass.
    disabled();
    let _ = disabled::SERVICE;
    // The two lookups are repeated for a nested conditional declaration.
    disabled_nested();
    let _ = disabled_nested::SERVICE;
}
