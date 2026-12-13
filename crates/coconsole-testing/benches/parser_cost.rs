//! Parser build vs parse vs end-to-end invocation cost.
//!
//! Run with `cargo bench -p coconsole-testing --bench parser_cost --locked`.
//! Each scenario reports mean nanoseconds per operation in one
//! process on one host, so the split comparable is the build share
//! of a full invocation (memo: the Tier B parser-caching question).
//! Local regression signal only, not a cross-machine claim.

use std::hint::black_box;
use std::time::Instant;

use coconsole::__internal::{Parser, PublicInput, execute_nested};
use coconsole::{Application, CommandSet, Commands, command};

macro_rules! leaf {
    ($name:ident) => {
        #[command]
        pub fn $name() -> String {
            "ok".to_string()
        }
    };
}

leaf!(leaf0);
leaf!(leaf1);
leaf!(leaf2);
leaf!(leaf3);
leaf!(leaf4);
leaf!(leaf5);
leaf!(leaf6);
leaf!(leaf7);
leaf!(leaf8);
leaf!(leaf9);

const GLOBALS: &[PublicInput<'static>] = &[];

fn measure(label: &str, iterations: u32, mut run: impl FnMut()) {
    run();
    let start = Instant::now();
    for _ in 0..iterations {
        run();
    }
    let elapsed = start.elapsed();
    println!(
        "{label}: {} ns/op over {iterations} iterations",
        elapsed.as_nanos() / u128::from(iterations)
    );
}

fn compose_one() -> CommandSet {
    Commands::compose(|commands| {
        commands.register(leaf0::COMMAND);
    })
    .expect("one leaf composes")
}

fn compose_ten() -> CommandSet {
    Commands::compose(|commands| {
        commands.register(leaf0::COMMAND);
        commands.register(leaf1::COMMAND);
        commands.register(leaf2::COMMAND);
        commands.register(leaf3::COMMAND);
        commands.register(leaf4::COMMAND);
        commands.register(leaf5::COMMAND);
        commands.register(leaf6::COMMAND);
        commands.register(leaf7::COMMAND);
        commands.register(leaf8::COMMAND);
        commands.register(leaf9::COMMAND);
    })
    .expect("ten leaves compose")
}

fn main() {
    let one = compose_one();
    let ten = compose_ten();

    measure("parser_nested_build_1", 5_000, || {
        black_box(Parser::nested("tool", &one, GLOBALS).expect("build"));
    });
    measure("parser_nested_build_10", 5_000, || {
        black_box(Parser::nested("tool", &ten, GLOBALS).expect("build"));
    });

    let prebuilt_one = Parser::nested("tool", &one, GLOBALS).expect("build");
    measure("parser_parse_prebuilt_1", 20_000, || {
        black_box(prebuilt_one.parse(["tool", "leaf0"]).expect("parse"));
    });
    let prebuilt_ten = Parser::nested("tool", &ten, GLOBALS).expect("build");
    measure("parser_parse_prebuilt_10", 20_000, || {
        black_box(prebuilt_ten.parse(["tool", "leaf3"]).expect("parse"));
    });

    measure("execute_nested_end_to_end_1", 5_000, || {
        black_box(
            execute_nested("tool", &one, GLOBALS, None, None, None, ["tool", "leaf0"])
                .expect("exec"),
        );
    });
    measure("execute_nested_end_to_end_10", 5_000, || {
        black_box(
            execute_nested("tool", &ten, GLOBALS, None, None, None, ["tool", "leaf3"])
                .expect("exec"),
        );
    });

    // Cached application path: the parser (version folded in) is built
    // on the first call and lent to every later one.
    let one_app = Application::new("tool")
        .commands(compose_one())
        .expect("one-leaf app composes");
    measure("app_try_run_cached_1", 5_000, || {
        black_box(one_app.try_run_with_args(["tool", "leaf0"]));
    });
    let ten_app = Application::new("tool")
        .commands(compose_ten())
        .expect("ten-leaf app composes");
    measure("app_try_run_cached_10", 5_000, || {
        black_box(ten_app.try_run_with_args(["tool", "leaf3"]));
    });
}
