use clap::{Parser, ValueEnum};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// `peggen-bench-json-simd [WORKLOAD] [--runs N] [--data DIR]`: `simd_json::to_owned_value` on a copy of the text.
/// Prints one record per file, tab-separated: workload, accepted (0 or 1), bytes, fastest seconds, name.
#[derive(Parser)]
#[command(name = "peggen-bench-json-simd")]
struct Args {
    /// One workload; every workload when absent.
    #[arg(value_enum)]
    load: Option<Load>,
    /// Runs per file; the fastest counts.
    #[arg(long, default_value_t = 10)]
    runs: usize,
    /// The folder of the workload files; `peggen-bench/data`, which `peggen-bench/fetch.sh` fills, when absent.
    #[arg(long)]
    data: Option<PathBuf>,
}

/// The JSON workloads: the serde-rs/json-benchmark files.
#[derive(Clone, Copy, ValueEnum)]
enum Load {
    Canada,
    #[value(name = "citm_catalog")]
    Citm,
    Twitter,
}

/// Whether simd-json reads a copy of `text` as an `OwnedValue`; it needs the copy, as it rewrites its input in place.
fn accepts(text: &str) -> bool {
    simd_json::to_owned_value(&mut text.as_bytes().to_vec()).is_ok()
}

/// `peggen-bench/data`.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data")
}

/// The file `<load>.json` under `data`, with its name. Panics with a hint to run `fetch.sh` when it is missing.
fn read(load: Load, data: &Path) -> Vec<(String, String)> {
    let name = load.to_possible_value().expect("peggen-bench: every Load has a name");
    let path = data.join(format!("{}.json", name.get_name()));
    let text = std::fs::read_to_string(&path);
    let hint = "run `sh peggen-bench/fetch.sh` to download it";
    let text = text.unwrap_or_else(|error| panic!("peggen-bench: {}: {error}; {hint}", path.display()));
    vec![(path.display().to_string(), text)]
}

/// Whether `accepts` holds for `text`, and its fastest of `runs` runs, in seconds.
fn time(text: &str, runs: usize) -> (bool, f64) {
    let (mut okay, mut best) = (false, f64::INFINITY);
    for _ in 0..runs.max(1) {
        let start = Instant::now();
        okay = std::hint::black_box(accepts(std::hint::black_box(text)));
        best = best.min(start.elapsed().as_secs_f64());
    }
    (okay, best)
}

/// Reads `Args`, then, on a thread with a 1 GiB stack, prints a record for each file of each chosen workload.
fn main() {
    let args = Args::parse();
    let task = move || {
        let data = args.data.clone().unwrap_or_else(folder);
        let loads = args.load.map_or_else(|| Load::value_variants().to_vec(), |load| vec![load]);
        for load in loads {
            let label = load.to_possible_value().expect("peggen-bench: every Load has a name");
            for (name, text) in read(load, &data) {
                let (okay, best) = time(&text, args.runs);
                println!("{}\t{}\t{}\t{best:e}\t{name}", label.get_name(), okay as u8, text.len());
            }
        }
    };
    let thread = std::thread::Builder::new().stack_size(1 << 30).spawn(task);
    let thread = thread.expect("peggen-bench: the system starts a thread");
    thread.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic));
}
