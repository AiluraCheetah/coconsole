use super::styling::styling_decision;
use super::vt_activation::VtRestore;
use super::*;
use std::io;

fn capabilities(
    terminal: bool,
    no_color: Option<&str>,
    term: Option<&str>,
    clicolor: Option<&str>,
    clicolor_force: Option<&str>,
    force_color: Option<&str>,
) -> TerminalCapabilities {
    TerminalCapabilities::new(
        terminal,
        terminal,
        terminal,
        TerminalEnvironment::new(
            no_color.map(str::to_owned),
            term.map(str::to_owned),
            clicolor.map(str::to_owned),
            clicolor_force.map(str::to_owned),
            force_color.map(str::to_owned),
        ),
    )
}

fn decide(capabilities: &TerminalCapabilities, choice: ColorChoice, terminal: bool) -> bool {
    styling_decision(capabilities, choice, terminal)
}

#[test]
fn machine_mode_never_styles_even_with_every_force_variable_set() {
    let caps = capabilities(
        true,
        Some(""),
        Some("xterm-256color"),
        Some("1"),
        Some("1"),
        Some("3"),
    );
    assert!(!decide(&caps, ColorChoice::Machine, true));
    assert!(!decide(&caps, ColorChoice::Machine, false));
}

#[test]
fn force_variables_beat_override_no_color_and_a_pipe() {
    // CLICOLOR_FORCE non-"0" forces on above Never, NO_COLOR
    // and a non-terminal stream.
    let caps = capabilities(false, Some(""), None, None, Some("1"), None);
    assert!(decide(&caps, ColorChoice::Never, false));
    // FORCE_COLOR non-"0" likewise.
    let caps = capabilities(false, Some("1"), None, None, None, Some("2"));
    assert!(decide(&caps, ColorChoice::Never, false));
}

#[test]
fn clicolor_force_zero_falls_through_to_force_color() {
    // "0" forces nothing from CLICOLOR_FORCE; FORCE_COLOR then
    // decides the slot.
    let caps = capabilities(false, None, None, None, Some("0"), Some("1"));
    assert!(decide(&caps, ColorChoice::Auto, false));
    let caps = capabilities(false, None, None, None, Some("0"), Some("0"));
    assert!(!decide(&caps, ColorChoice::Always, false));
}

#[test]
fn force_color_zero_forces_off_above_an_explicit_always() {
    let caps = capabilities(true, None, None, None, None, Some("0"));
    assert!(!decide(&caps, ColorChoice::Always, true));
}

#[test]
fn explicit_override_beats_no_color_clicolor_term_and_pipe_state() {
    let caps = capabilities(false, Some(""), Some("dumb"), Some("0"), None, None);
    assert!(decide(&caps, ColorChoice::Always, false));
    let caps = capabilities(true, None, None, None, None, None);
    assert!(!decide(&caps, ColorChoice::Never, true));
}

#[test]
fn no_color_presence_alone_forces_off() {
    // Present-but-empty NO_COLOR is still present.
    let caps = capabilities(true, Some(""), None, None, None, None);
    assert!(!decide(&caps, ColorChoice::Auto, true));
}

#[test]
fn clicolor_zero_and_term_dumb_force_off_below_no_color() {
    let caps = capabilities(true, None, None, Some("0"), None, None);
    assert!(!decide(&caps, ColorChoice::Auto, true));
    let caps = capabilities(true, None, Some("dumb"), None, None, None);
    assert!(!decide(&caps, ColorChoice::Auto, true));
}

#[test]
fn the_stream_terminal_flag_is_the_last_signal() {
    let caps = capabilities(true, None, Some("xterm"), Some("1"), None, None);
    assert!(decide(&caps, ColorChoice::Auto, true));
    // CLICOLOR="1" does not force onto a pipe: capability wins.
    assert!(!decide(&caps, ColorChoice::Auto, false));
}

#[test]
fn injected_streams_are_not_process_owned() {
    let injected = Streams::new(
        io::Cursor::new(Vec::new()),
        io::Cursor::new(Vec::new()),
        io::Cursor::new(Vec::new()),
    );
    assert!(!injected.is_process_owned());
    assert!(Streams::process().is_process_owned());
}

#[test]
fn vt_activation_never_fires_for_injected_streams() {
    // The ownership gate: without composition ownership there is no
    // activation on any platform, so injected-stream tests can
    // never mutate a real console mode.
    let restore = VtRestore::enable(false, true, true);
    assert!(!restore.is_active());
}
