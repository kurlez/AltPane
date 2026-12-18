//! Standalone microbenchmark. Only the matcher runs inside the measured loop.
//! Build with rustc --edition 2024 -O tools/measure_search.rs
#[allow(dead_code)]
#[path = "../src/model.rs"]
mod model;

use model::{Entry, Model};
use std::hint::black_box;
use std::time::Instant;

const QUERIES: [&str; 10] = [
    "p",
    "pr",
    "pro",
    "proj",
    "project",
    "project w",
    "project wd",
    "document",
    "文档",
    "explorer",
];

fn main() {
    for count in [100, 1000] {
        let windows = (0..count)
            .map(|i| Entry {
                hwnd: i + 1,
                pid: 10,
                title: format!("本地项目 工作区 文档 {i} — Project workspace folder"),
                process: "explorer".into(),
                folder: true,
                minimized: false,
            })
            .collect();
        let mut model = Model::new(windows, 1);
        model.filter("p");
        let mut times = Vec::with_capacity(51);
        for _ in 0..51 {
            let start = Instant::now();
            for query in QUERIES {
                model.filter(black_box(query));
                black_box(model.selected());
            }
            times.push(start.elapsed().as_nanos() / QUERIES.len() as u128);
        }
        times.sort_unstable();
        println!(
            "{count} sample windows, median {} ns/filter, p95 {} ns/filter",
            times[25], times[48]
        );
    }
}
