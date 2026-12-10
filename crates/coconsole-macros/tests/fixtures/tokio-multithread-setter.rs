use renamed_facade::{Application, Commands, command};

#[command]
fn greet() -> String {
    "hi".to_owned()
}

fn main() {
    let root = Application::new("tool").root(greet::COMMAND).unwrap();
    root.tokio_multithread();
    let commands = Commands::compose(|commands| {
        commands.register(greet::COMMAND);
    })
    .unwrap();
    let app = Application::new("tool").commands(commands).unwrap();
    app.tokio_multithread();
}
