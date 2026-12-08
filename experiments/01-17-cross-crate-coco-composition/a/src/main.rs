use coco_a as c;
use coconsole::{Application, Commands};
use std::process::ExitCode;

fn main() -> ExitCode {
    let commands = Commands::compose(c::register).unwrap();
    let app = Application::new("coco-a")
        .commands(commands)
        .expect("valid composition");
    app.run()
}
