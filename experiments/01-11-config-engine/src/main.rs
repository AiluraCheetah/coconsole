use coconsole_poc_config_engine::source_layers;
use std::{collections::BTreeMap, hint::black_box};

fn main() {
    let iterations: usize = std::env::args().nth(1).map_or(1, |s| s.parse().unwrap());
    let env = BTreeMap::from([("COCO_HOST".into(), "bench.example".into())]);
    for _ in 0..iterations {
        let layers = black_box(source_layers(&env, Some(9000)));
        #[cfg(feature = "with-figment")]
        black_box(coconsole_poc_config_engine::figment(layers).unwrap());
        #[cfg(not(feature = "with-figment"))]
        black_box(coconsole_poc_config_engine::lightweight(layers).unwrap());
    }
    println!("iterations={iterations}");
    if std::env::args().nth(2).as_deref() == Some("--rss") {
        let status = std::fs::read_to_string("/proc/self/status").expect("Linux procfs RSS");
        let peak = status
            .lines()
            .find_map(|line| line.strip_prefix("VmHWM:"))
            .and_then(|row| row.split_whitespace().next())
            .expect("kernel reports VmHWM");
        println!("peak_kib={peak}");
    }
}
