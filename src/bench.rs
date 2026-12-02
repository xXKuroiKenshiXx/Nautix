//! Micro-benchmarks for the hot paths (only built with `--features bench`):
//! `nautix --bench` prints median / min timings for listing, sorting and searching
//! big folders, so every optimization can be checked before and after.

use crate::core::browser::{Browser, Location};
use crate::core::fsops;
use crate::core::settings::Settings;
use std::path::PathBuf;
use std::time::Instant;

const RUNS: usize = 21;

fn stats(mut v: Vec<f64>) -> (f64, f64) {
    v.sort_by(|a, b| a.total_cmp(b));
    (v[v.len() / 2], v[0])
}

fn time(mut f: impl FnMut()) -> (f64, f64) {
    f(); // warm the OS cache
    stats(
        (0..RUNS)
            .map(|_| {
                let t = Instant::now();
                f();
                t.elapsed().as_secs_f64() * 1000.0
            })
            .collect(),
    )
}

pub fn run() {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "/usr".into());
    let dirs: Vec<PathBuf> = [format!("{windir}\\System32"), format!("{windir}\\WinSxS"), "/usr/lib".into(), "/usr/share".into()]
        .into_iter()
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .collect();
    let s = Settings::default();
    println!("{:<34} {:>8} {:>10} {:>10}", "case", "items", "median ms", "min ms");
    for dir in dirs {
        let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let n = fsops::list_dir(&dir).map(|v| v.len()).unwrap_or(0);
        let (m, lo) = time(|| {
            let _ = std::hint::black_box(fsops::list_dir(&dir));
        });
        println!("{:<34} {:>8} {:>10.3} {:>10.3}", format!("list {name}"), n, m, lo);
        let mut b = Browser::new(Location::Dir(dir.clone()), &s);
        let (m, lo) = time(|| b.refilter(&s));
        println!("{:<34} {:>8} {:>10.3} {:>10.3}", format!("sort {name}"), n, m, lo);
        b.search = "dll".into();
        let (m, lo) = time(|| b.refilter(&s));
        println!("{:<34} {:>8} {:>10.3} {:>10.3}", format!("search 'dll' {name}"), b.visible.len(), m, lo);
        let (m, lo) = time(|| {
            let _ = std::hint::black_box(Browser::new(Location::Dir(dir.clone()), &s));
        });
        println!("{:<34} {:>8} {:>10.3} {:>10.3}", format!("open folder {name}"), n, m, lo);
    }
}
