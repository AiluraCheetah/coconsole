use renamed_facade::before;

// A false cfg removes the hook function and its companion.
#[before]
#[cfg(any())]
fn disabled() -> Result<(), renamed_facade::CommandError> {
    Ok(())
}

// Nested cfg_attr gates the companion too.
#[before]
#[cfg_attr(all(), cfg_attr(all(), cfg(any())))]
fn disabled_nested() -> Result<(), renamed_facade::CommandError> {
    Ok(())
}

mod private_scope {
    use renamed_facade::before;

    // The companion inherits the hook function's private visibility.
    #[before]
    fn private() -> Result<(), renamed_facade::CommandError> {
        Ok(())
    }
}

fn main() {
    disabled();
    let _ = disabled::HOOK;
    disabled_nested();
    let _ = disabled_nested::HOOK;
    let _ = private_scope::private::HOOK;
}
