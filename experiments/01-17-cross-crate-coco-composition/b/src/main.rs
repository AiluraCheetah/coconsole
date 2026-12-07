use coconsole::{Application, Commands};
use coco_b as c;
use std::process::ExitCode;

fn main() -> ExitCode {
    let commands = Commands::compose(c::register).unwrap();
    let app = Application::new("coco-b").commands(commands);
    app.run()
}
