use coconsole::Commands;
use coco_a as a;
use coco_b as b;

#[test]
fn host_combines_a_and_b() {
    let commands = Commands::compose(|c| { a::register(c); b::register(c); }).unwrap();
    let names: Vec<_> = commands.names().collect();
    assert!(names.contains(&"status"));
    assert!(names.contains(&"base"));
    assert!(names.contains(&"own-a"));
    assert!(names.contains(&"own-b"));
}

#[test]
fn collision_rejected() {
    let err = Commands::compose(|c| {
        a::register(c);
        // duplicate status via base
        c.register(coco_base::commands::status::COMMAND);
    }).unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("status"), "{msg}");
}

#[test]
fn reexport_through_intermediate() {
    // a re-exports status module
    let _ = a::commands::status::COMMAND;
    let _ = a::status::COMMAND;
}

#[test]
fn standalone_root_reuse() {
    use coconsole::Application;
    let root = Application::new("status").root(coco_base::commands::status::COMMAND).unwrap();
    assert_eq!(root.name(), "status");
}
