use clap::{Parser, ValueEnum};
use std::path::{Path, PathBuf};

/// `peggen-bench <LANG> <IMPL[:IMPL]> [WORKLOAD] [--runs N] [--data DIR]`: runs `peggen-bench-<lang>-<impl>` for
/// each implementation, one after the other, and prints a throughput row per workload and implementation; with two
/// implementations, also their ratio over the files both accept, and each file one accepts and the other rejects.
#[derive(Parser)]
#[command(name = "peggen-bench")]
struct Cli {
    /// The language.
    #[arg(value_enum)]
    lang: Lang,
    /// One implementation, or two to compare: `peggen`, `peggen:pest`.
    #[arg(value_parser = split)]
    pair: Pair,
    /// One workload of the language, e.g. `registry`, `twitter`, `sqllogictest:mutant`; all of them when absent.
    load: Option<String>,
    /// Runs per file; the fastest counts. Defaults to 3 for rust, 10 for json and sql.
    #[arg(long)]
    runs: Option<usize>,
    /// The folder of the workload's files. Defaults to the cargo registry's `src` for rust, `peggen-bench/data`
    /// for json, `peggen-bench/data/sqllogictest` for sql.
    #[arg(long)]
    data: Option<PathBuf>,
}

/// A language.
#[derive(Clone, Copy, ValueEnum)]
enum Lang {
    Rust,
    Json,
    Sql,
}

/// An implementation that reads a language.
#[derive(Clone, Copy, ValueEnum)]
enum Impl {
    Peggen,
    Pest,
    Syn,
    Serde,
    Simd,
    Sqlparser,
    Sqlite,
}

/// One implementation, and the one to compare it with.
#[derive(Clone, Copy)]
struct Pair {
    /// The implementation measured first.
    head: Impl,
    /// The implementation compared with `head`.
    tail: Option<Impl>,
}

/// One record a benchmark binary prints per file: these fields, tab-separated, in this order.
struct Record {
    /// The workload.
    load: String,
    /// Whether the implementation accepts the file.
    okay: bool,
    /// The file's size in bytes.
    size: usize,
    /// The fastest run, in seconds.
    time: f64,
    /// The file's path, for sql with its record's line, and for a mutant the line and kind of its edit: unique
    /// within a workload.
    name: String,
}

/// Reads `impl` or `impl:impl` as a `Pair`.
fn split(text: &str) -> Result<Pair, String> {
    let named = |name: &str| Impl::from_str(name, true);
    match text.split_once(':') {
        Some((head, tail)) => Ok(Pair { head: named(head)?, tail: Some(named(tail)?) }),
        None => Ok(Pair { head: named(text)?, tail: None }),
    }
}

/// The binary `peggen-bench-<lang>-<impl>` next to this one. Exits with a usage error when `lang` has no such
/// implementation; panics with a hint to build peggen-bench when the binary is missing.
fn binary(lang: Lang, tool: Impl) -> PathBuf {
    let known = match lang {
        Lang::Rust => matches!(tool, Impl::Peggen | Impl::Pest | Impl::Syn),
        Lang::Json => matches!(tool, Impl::Peggen | Impl::Pest | Impl::Serde | Impl::Simd),
        Lang::Sql => matches!(tool, Impl::Peggen | Impl::Sqlparser | Impl::Sqlite),
    };
    let lang = lang.to_possible_value().expect("peggen-bench: every Lang has a name");
    let tool = tool.to_possible_value().expect("peggen-bench: every Impl has a name");
    let (lang, tool) = (lang.get_name(), tool.get_name());
    if !known {
        let text = format!("{lang} has no implementation `{tool}`");
        <Cli as clap::CommandFactory>::command().error(clap::error::ErrorKind::InvalidValue, text).exit();
    }
    let path = std::env::current_exe().expect("peggen-bench: the system names this binary");
    let path = path.with_file_name(format!("peggen-bench-{lang}-{tool}"));
    let hint = "build it with `cargo build --release -p peggen-bench`";
    assert!(path.is_file(), "peggen-bench: {} is missing; {hint}", path.display());
    path
}

/// Runs `path` with the workload and options of `cli`, and reads the records it prints. Panics when it fails.
fn records(path: &Path, cli: &Cli) -> Vec<Record> {
    let mut command = std::process::Command::new(path);
    command.args(&cli.load).stderr(std::process::Stdio::inherit());
    if let Some(runs) = cli.runs {
        command.arg("--runs").arg(runs.to_string());
    }
    if let Some(data) = &cli.data {
        command.arg("--data").arg(data);
    }
    let output = command.output().expect("peggen-bench: the system starts a benchmark binary");
    assert!(output.status.success(), "peggen-bench: {} failed: {}", path.display(), output.status);
    let text = String::from_utf8(output.stdout).expect("peggen-bench: records are UTF-8");
    let field = "peggen-bench: a record has 5 tab-separated fields";
    text.lines().map(|line| {
        let mut fields = line.splitn(5, '\t');
        let mut next = || fields.next().expect(field);
        let (load, okay, size, time, name) = (next(), next(), next(), next(), next());
        Record {
            load: load.to_owned(),
            okay: okay == "1",
            size: size.parse().expect(field),
            time: time.parse().expect(field),
            name: name.to_owned(),
        }
    }).collect()
}

/// Prints the Markdown row of each workload in `records`, for `tool`: files, accepted, MB and MB/s over the
/// files accepted.
fn rows(tool: Impl, records: &[Record]) {
    let tool = tool.to_possible_value().expect("peggen-bench: every Impl has a name");
    let mut loads: Vec<&str> = records.iter().map(|record| record.load.as_str()).collect();
    loads.dedup();
    for load in loads {
        let mine: Vec<&Record> = records.iter().filter(|record| record.load == load).collect();
        let taken: Vec<&&Record> = mine.iter().filter(|record| record.okay).collect();
        let bytes = taken.iter().map(|record| record.size).sum::<usize>() as f64 / 1e6;
        let spent: f64 = taken.iter().map(|record| record.time).sum();
        let (files, tool) = (mine.len(), tool.get_name());
        println!("| {load} | {tool} | {files} | {} | {bytes:.1} | {:.1} |", taken.len(), bytes / spent);
    }
}

/// Prints, per workload, the ratio of `head`'s MB/s to `tail`'s over the files both accept, then each file that
/// one accepts and the other rejects.
/// Panics when a workload names a file twice, or when the two implementations read different files.
fn compare(pair: Pair, head: &[Record], tail: &[Record]) {
    let other = pair.tail.expect("peggen-bench: `compare` gets two implementations");
    let one = pair.head.to_possible_value().expect("peggen-bench: every Impl has a name");
    let two = other.to_possible_value().expect("peggen-bench: every Impl has a name");
    let (one, two) = (one.get_name(), two.get_name());
    let index: std::collections::HashMap<(&str, &str), &Record> =
        tail.iter().map(|record| ((record.load.as_str(), record.name.as_str()), record)).collect();
    let once = index.len() == tail.len() && head.len() == tail.len();
    assert!(once, "peggen-bench: both implementations read the same files, each once");
    let mut loads: Vec<&str> = head.iter().map(|record| record.load.as_str()).collect();
    loads.dedup();
    for load in loads {
        let (mut both, mut mine, mut theirs, mut differ) = (0, 0.0, 0.0, Vec::new());
        for record in head.iter().filter(|record| record.load == load) {
            let found = index.get(&(load, record.name.as_str()));
            let found = found.expect("peggen-bench: both implementations read the same files");
            match (record.okay, found.okay) {
                (true, true) => (both, mine, theirs) = (both + 1, mine + record.time, theirs + found.time),
                (true, false) => differ.push(format!("{}: {one} accepts, {two} rejects", record.name)),
                (false, true) => differ.push(format!("{}: {one} rejects, {two} accepts", record.name)),
                (false, false) => {}
            }
        }
        let (ratio, count) = (theirs / mine, differ.len());
        println!("{load}: {one} reads {ratio:.2}x as fast as {two} on the {both} files both accept; {count} disagree");
        for line in differ {
            println!("    {line}");
        }
    }
}

/// Reads `Cli`, runs the binaries of `pair`, and prints the table and, for two implementations, the comparison.
fn main() {
    let cli = Cli::parse();
    let head = binary(cli.lang, cli.pair.head);
    let tail = cli.pair.tail.map(|tool| (tool, binary(cli.lang, tool)));
    let head = records(&head, &cli);
    let tail = tail.map(|(tool, path)| (tool, records(&path, &cli)));
    println!("| workload | impl | files | accepted | MB | MB/s |");
    println!("|---|---|---|---|---|---|");
    rows(cli.pair.head, &head);
    if let Some((tool, tail)) = &tail {
        rows(*tool, tail);
        println!();
        compare(cli.pair, &head, tail);
    }
}
