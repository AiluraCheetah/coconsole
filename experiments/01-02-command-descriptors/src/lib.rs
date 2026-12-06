//! Isolated descriptor representation comparison.
//!
//! Copying an originally valid relative type path into a nested adapter changes
//! its meaning:
//! ```compile_fail
//! pub struct Amount;
//! mod command {
//!     fn original(x: super::Amount) -> super::Amount { x }
//!     mod companion {
//!         fn invoke(x: super::Amount) -> super::Amount { super::original(x) }
//!     }
//! }
//! fn main() {}
//! ```

use std::borrow::Cow;

type Invoke = fn(u32) -> u32;

struct Decl {
    name: &'static str,
    about: &'static str,
    invoke: Invoke,
}

struct Overlay {
    declaration: &'static Decl,
    name: Cow<'static, str>,
}

struct Snapshot {
    name: String,
    about: String,
    invoke: Invoke,
}

impl Overlay {
    fn bind(declaration: &'static Decl, name: Option<String>) -> Self {
        Self {
            declaration,
            name: name.map_or(Cow::Borrowed(declaration.name), Cow::Owned),
        }
    }
}

impl Snapshot {
    fn bind(declaration: &'static Decl, name: Option<String>) -> Self {
        Self {
            name: name.unwrap_or_else(|| declaration.name.into()),
            about: declaration.about.into(),
            invoke: declaration.invoke,
        }
    }
}

struct Amount(u32);

mod commands {
    pub(super) fn original(value: super::Amount) -> super::Amount {
        super::Amount(value.0 + 1)
    }

    // This typed wrapper lives in the original lexical scope.
    fn invoke(value: u32) -> u32 {
        original(super::Amount(value)).0
    }

    pub(super) const DECL: super::Decl = super::Decl {
        name: "add",
        about: "add one",
        invoke,
    };
}

fn demonstrate(override_name: String) -> (Overlay, Snapshot, Overlay, Snapshot) {
    (
        Overlay::bind(&commands::DECL, None),
        Snapshot::bind(&commands::DECL, None),
        Overlay::bind(&commands::DECL, Some(override_name.clone())),
        Snapshot::bind(&commands::DECL, Some(override_name)),
    )
}

fn output(group: Option<&str>, name: &str, about: &str, invoke: Invoke) -> (String, String, u32) {
    let path = group.map_or_else(|| name.to_string(), |group| format!("{group} {name}"));
    (path, about.to_string(), invoke(4))
}

/// Return both models' observable command paths, help and results from the same input.
pub fn compare(override_name: String) -> [(String, String, u32); 4] {
    let (root_overlay, root_snapshot, nested_overlay, nested_snapshot) = demonstrate(override_name);
    let render_overlay =
        |group, x: Overlay| output(group, &x.name, x.declaration.about, x.declaration.invoke);
    let render_snapshot = |group, x: Snapshot| output(group, &x.name, &x.about, x.invoke);
    [
        render_overlay(None, root_overlay),
        render_snapshot(None, root_snapshot),
        render_overlay(Some("math"), nested_overlay),
        render_snapshot(Some("math"), nested_snapshot),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equivalent_inputs_keep_root_and_grouped_command_behavior() {
        let observed = compare(String::from("increment"));
        assert_eq!(
            observed[0],
            (String::from("add"), String::from("add one"), 5)
        );
        assert_eq!(observed[0], observed[1]);
        assert_eq!(
            observed[2],
            (String::from("math increment"), String::from("add one"), 5)
        );
        assert_eq!(observed[2], observed[3]);
        assert_eq!(commands::original(Amount(4)).0, 5);
    }

    #[test]
    fn storage_outlives_configuration_and_override_reuses_input_buffer() {
        let (plain, snapshot, changed, snapshot_changed) = {
            let input = String::from("configured");
            let pointer = input.as_ptr();
            let changed = Overlay::bind(&commands::DECL, Some(input));
            assert_eq!(changed.name.as_ptr(), pointer);
            (
                Overlay::bind(&commands::DECL, None),
                Snapshot::bind(&commands::DECL, None),
                changed,
                Snapshot::bind(&commands::DECL, Some("configured".into())),
            )
        };
        assert!(matches!(&plain.name, Cow::Borrowed(_)));
        assert!(matches!(&changed.name, Cow::Owned(_)));
        assert_eq!(
            plain.declaration.about.as_ptr(),
            commands::DECL.about.as_ptr()
        );
        assert_ne!(snapshot.about.as_ptr(), commands::DECL.about.as_ptr());
        assert_eq!(snapshot_changed.name, changed.name);
        eprintln!(
            "inline bytes: overlay {}, snapshot {}; owned metadata buffers: root 0/2, override 1/2",
            size_of::<Overlay>(),
            size_of::<Snapshot>()
        );
    }
}
