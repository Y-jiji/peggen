use clap::{Parser, ValueEnum};
use peggen_examples::json::Json;
use pest::Parser as _;
use pest::iterators::Pair;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// pest's parser of `json.pest`; `Rule::json` reads a JSON text.
#[derive(pest_derive::Parser)]
#[grammar = "bin/jsonpest/json.pest"]
struct JsonParser;

/// `peggen-bench-json-pest [WORKLOAD] [--runs N] [--data DIR]`: `json.pest`, read by pest, built into a `Json`.
/// Prints one record per file, tab-separated: workload, accepted (0 or 1), bytes, fastest seconds, name.
#[derive(Parser)]
#[command(name = "peggen-bench-json-pest")]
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

/// Whether pest reads `text` as `Rule::json`; builds the `Json` it stands for, as peggen does.
fn accepts(text: &str) -> bool {
    let Ok(mut pairs) = JsonParser::parse(Rule::json, text) else { return false };
    value(pairs.next().expect("peggen-bench: a JSON text holds a value"));
    true
}

/// The `Json` that `pair`, a `value` of `json.pest`, stands for.
fn value(pair: Pair<Rule>) -> Json {
    let body = |pair: Pair<Rule>| {
        let inner = pair.into_inner().next().expect("peggen-bench: a string holds a body");
        unescape(inner.as_str())
    };
    match pair.as_rule() {
        Rule::null => Json::Null,
        Rule::boolean => Json::Bool(pair.as_str() == "true"),
        Rule::number => Json::Number(pair.as_str().parse().expect("peggen-bench: a JSON number reads as an f64")),
        Rule::string => Json::String(body(pair)),
        Rule::array => Json::Array(pair.into_inner().map(value).collect()),
        Rule::object => Json::Object(pair.into_inner().map(|member| {
            let mut parts = member.into_inner();
            let name = parts.next().expect("peggen-bench: a member holds a name");
            let item = parts.next().expect("peggen-bench: a member holds a value");
            (body(name), value(item))
        }).collect()),
        rule => unreachable!("peggen-bench: {rule:?} is no value of json.pest"),
    }
}

/// Decodes the escapes in the body of a JSON string; a lone surrogate becomes U+FFFD.
/// Caller obligation: `body` matched `body` of `json.pest`, so every escape is complete.
fn unescape(body: &str) -> String {
    let mut text = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(at) = rest.find('\\') {
        text.push_str(&rest[..at]);
        let (code, len) = match rest.as_bytes()[at + 1] {
            b'b' => (0x08, 2),
            b'f' => (0x0C, 2),
            b'n' => (0x0A, 2),
            b'r' => (0x0D, 2),
            b't' => (0x09, 2),
            b'u' => unicode(&rest[at..]),
            other => (other as u32, 2),
        };
        text.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
        rest = &rest[at + len..];
    }
    text.push_str(rest);
    text
}

/// The code point of the `\uXXXX` escape at the front of `escape`, joining a surrogate pair, and its byte length.
fn unicode(escape: &str) -> (u32, usize) {
    let hex = |at: usize| u32::from_str_radix(&escape[at..at + 4], 16).unwrap();
    let high = hex(2);
    if (0xD800..0xDC00).contains(&high) && escape[6..].starts_with("\\u") {
        let low = hex(8);
        if (0xDC00..0xE000).contains(&low) {
            return (0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00), 12);
        }
    }
    (high, 6)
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
