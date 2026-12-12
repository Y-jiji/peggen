use clap::{Parser, ValueEnum};
use sqlite3_parser::{Bump, FallibleIterator};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The seed that picks and edits the records of `sqllogictest:mutant`.
const SEED: u64 = 0x2545_F491_4F6C_DD1D;
/// How many bytes of records `sqllogictest:mutant` edits.
const BUDGET: usize = 1 << 16;
/// The bytes an edit drops or doubles as a punctuation.
const PUNCT: &[u8] = b";,()[]<>=.&|+-*!?'\"/%~:@$";

/// `peggen-bench-sql-sqlite [WORKLOAD] [--runs N] [--data DIR]`: sqlite3-parser, SQLite's `parse.y` through Lemon
/// in Rust. Prints one record per sqllogictest record, tab-separated: workload, accepted (0 or 1), bytes, fastest
/// seconds, name.
#[derive(Parser)]
#[command(name = "peggen-bench-sql-sqlite")]
struct Args {
    /// One workload; every workload when absent.
    #[arg(value_enum)]
    load: Option<Load>,
    /// Runs per record; the fastest counts.
    #[arg(long, default_value_t = 10)]
    runs: usize,
    /// The sqllogictest `test` folder; `peggen-bench/data/sqllogictest` when absent.
    #[arg(long)]
    data: Option<PathBuf>,
}

/// The SQL workloads.
#[derive(Clone, Copy, ValueEnum)]
enum Load {
    /// The SQL of each record of `select1.test` to `select5.test` and `evidence/*.test` that SQLite runs.
    Sqllogictest,
    /// `BUDGET` bytes of those records picked by `SEED`, each edited 3 times: a punctuation dropped, a word
    /// dropped, a punctuation doubled.
    #[value(name = "sqllogictest:mutant")]
    Mutant,
}

/// Whether sqlite3-parser reads every command of `text`, each into a tree in one `Bump`.
fn accepts(text: &str) -> bool {
    let bump = Bump::new();
    let mut parser = sqlite3_parser::lexer::sql::Parser::new(&bump, text.as_bytes());
    loop {
        match parser.next() {
            Ok(Some(_)) => {}
            Ok(None) => return true,
            Err(_) => return false,
        }
    }
}

/// `peggen-bench/data/sqllogictest`, which `fetch.sh` fills.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data").join("sqllogictest")
}

/// The records of `load` under `data`, each named by its file and line, sorted by name. Panics with the folder's
/// name when there are none.
fn read(load: Load, data: &Path) -> Vec<(String, String)> {
    let mut paths = Vec::new();
    walk(data, &mut paths);
    paths.sort();
    let mut files = Vec::new();
    for path in &paths {
        let Ok(text) = std::fs::read_to_string(path) else { continue };
        let name = path.strip_prefix(data).unwrap_or(path).display().to_string();
        records(&name, &text, &mut files);
    }
    assert!(!files.is_empty(), "peggen-bench: no sqllogictest record under {}", data.display());
    if let Load::Sqllogictest = load {
        files.sort();
        return files;
    }
    let (mut seed, mut order): (u64, Vec<usize>) = (SEED, (0..files.len()).collect());
    for at in (1..order.len()).rev() {
        order.swap(at, random(&mut seed) as usize % (at + 1));
    }
    let (mut size, mut out) = (0, Vec::new());
    for index in order {
        if size >= BUDGET {
            break;
        }
        let (name, text) = &files[index];
        size += text.len();
        for kind in 0..3 {
            if let Some((mutant, spot)) = edit(text, kind, &mut seed) {
                let line = mutant[..spot].matches('\n').count() + 1;
                let what = ["punctuation dropped", "word dropped", "punctuation doubled"][kind as usize];
                out.push((format!("{name}:{line} ({what})"), mutant));
            }
        }
    }
    out.sort();
    out
}

/// Pushes the `.test` files under `dir`, at any depth, onto `out`.
fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    for entry in read.flatten() {
        let path = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => walk(&path, out),
            Ok(kind) if kind.is_file() && path.extension().is_some_and(|ext| ext == "test") => out.push(path),
            _ => {}
        }
    }
}

/// Pushes the SQL of each record of the sqllogictest file `text`, named `name:line`, that SQLite runs: no
/// `skipif sqlite`, no `onlyif` of another engine, none after a `halt` that SQLite runs.
fn records(name: &str, text: &str, out: &mut Vec<(String, String)>) {
    let mut lines = text.lines().enumerate();
    let mut skip = false;
    while let Some((at, line)) = lines.next() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            ["skipif", engine, ..] => skip |= *engine == "sqlite",
            ["onlyif", engine, ..] => skip |= *engine != "sqlite",
            ["halt", ..] if !skip => return,
            ["statement" | "query", ..] => {
                let (mut sql, mut result) = (Vec::new(), false);
                for (_, line) in lines.by_ref() {
                    if line.trim().is_empty() {
                        break;
                    }
                    result |= line.starts_with("----");
                    if !result {
                        sql.push(line);
                    }
                }
                if !skip {
                    out.push((format!("{name}:{}", at + 1), sql.join("\n")));
                }
                skip = false;
            }
            [] => skip = false,
            _ => {}
        }
    }
}

/// A xorshift step.
fn random(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}

/// The spans of the ASCII words of `bytes`: a letter or `_`, then letters, digits and `_`.
fn words(bytes: &[u8]) -> Vec<(usize, usize)> {
    let (mut spans, mut at) = (Vec::new(), 0);
    while at < bytes.len() {
        let start = at;
        at += 1;
        if bytes[start].is_ascii_alphabetic() || bytes[start] == b'_' {
            while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_') {
                at += 1;
            }
            spans.push((start, at));
        }
    }
    spans
}

/// `text` with one edit at a spot picked by `seed`, and the spot: `kind` 0 drops a `PUNCT` byte, 1 drops a word,
/// 2 doubles a `PUNCT` byte. `None` if `text` has no such spot.
fn edit(text: &str, kind: u64, seed: &mut u64) -> Option<(String, usize)> {
    let bytes = text.as_bytes();
    let spans = match kind {
        1 => words(bytes),
        _ => (0..bytes.len()).filter(|&at| PUNCT.contains(&bytes[at])).map(|at| (at, at + 1)).collect(),
    };
    let &(start, end) = spans.get(random(seed) as usize % spans.len().max(1))?;
    Some(match kind {
        2 => (format!("{}{}", &text[..end], &text[start..]), start),
        _ => (format!("{}{}", &text[..start], &text[end..]), start),
    })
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

/// Reads `Args`, then, on a thread with a 1 GiB stack, prints a record for each record of each chosen workload.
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
