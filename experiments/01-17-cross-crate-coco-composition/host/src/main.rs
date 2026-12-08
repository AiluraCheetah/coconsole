use coco_a as a;
use coco_b as b;
use coconsole::{Application, Commands};
use std::process::ExitCode;

fn main() -> ExitCode {
    let commands = Commands::compose(|c| {
        a::register(c);
        b::register(c);
    })
    .unwrap();
    let app = Application::new("coco-host")
        .commands(commands)
        .expect("valid composition");
    app.run()
}
