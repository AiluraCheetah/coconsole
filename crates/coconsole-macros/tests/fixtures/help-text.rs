use ::renamed_facade::{__internal::FlagInput, command};

#[command]
fn greet(
    #[arg(help = "Name to greet")] name: String,
    #[flag(short = 's', help = "Shout the greeting")] shout: bool,
    #[flag] quiet: bool,
) -> String {
    let _ = quiet;
    if shout {
        format!("HELLO {name}")
    } else {
        format!("Hello {name}")
    }
}

fn main() {
    let declaration = greet::COMMAND.__typed();
    let inputs = declaration.declaration().meta().inputs();
    let help: Vec<Option<&str>> = inputs.iter().map(|input| input.help()).collect();
    assert_eq!(
        help,
        [Some("Name to greet"), Some("Shout the greeting"), None]
    );
    let (name,) = greet::COMMAND.__parse_positionals(["Ada"]).unwrap();
    let (shout, quiet) = greet::COMMAND
        .__parse_flags(|input| (input == "shout").then_some(FlagInput::Present))
        .unwrap();
    assert_eq!(greet(name, shout, quiet), "HELLO Ada");
}
