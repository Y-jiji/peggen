use proc_macro2::{Literal, TokenStream};
use quote::quote;
use regex_automata::dfa::{Automaton, StartKind, dense};
use regex_automata::util::primitives::StateID;
use regex_automata::util::start;
use regex_automata::{Anchored, MatchKind};
use std::collections::{HashMap, HashSet};
use syn::LitStr;

/// **DFALIMIT** the most bytes a regex's DFA may take while it is built; a regex past it fails to compile
const DFALIMIT: usize = 1 << 22;

/// **compile** the regex `text` as `::peggen::Regex::new(…)`: a DFA anchored at the front, leftmost-first, as tables
/// - `text` the regex; an error at it if it does not parse, has a Unicode word boundary, or its DFA passes `DFALIMIT`
/// - `@return` the expression
pub fn compile(text: &LitStr) -> syn::Result<TokenStream> {
    let (dfa, first) = build(text)?;
    let mut order = states(&dfa, first);
    if order.iter().any(|&id| dfa.is_quit_state(id)) {
        let message = "peggen cannot build this regex's DFA: it gives up on some input";
        return Err(syn::Error::new(text.span(), message));
    }
    let classes = dfa.byte_classes();
    let width = classes.alphabet_len();
    order.sort_by_key(|&id| dfa.is_match_state(id));
    let row = |i: usize| ((i + 1) * width) as u32;
    let marks = row(order.partition_point(|&id| !dfa.is_match_state(id)));
    let rows: HashMap<_, _> = order.iter().enumerate().map(|(i, &id)| (id, row(i))).collect();
    let index = |id: StateID| if dfa.is_dead_state(id) { 0 } else { rows[&id] };
    let class: Vec<u8> = (0..=255u8).map(|byte| classes.get(byte)).collect();
    let samples: Vec<u8> = (0..width - 1)
        .map(|wanted| (0..=255u8).find(|&byte| usize::from(classes.get(byte)) == wanted))
        .map(|byte| byte.expect("peggen: every byte class has a byte"))
        .collect();
    let mut table: Vec<u32> = vec![0; width];
    for &id in &order {
        table.extend(samples.iter().map(|&byte| index(dfa.next_state(id, byte))));
        table.push(index(dfa.next_eoi_state(id)));
    }
    let paths = if cfg!(feature = "fuzz") {
        let steps = distances(&table, width, marks);
        quote!(.paths(&[#(#steps),*]))
    } else {
        TokenStream::new()
    };
    let (width, start) = (Literal::usize_unsuffixed(width), index(first));
    Ok(quote!(::peggen::Regex::new(&[#(#class),*], &[#(#table),*], #width, #start, #marks) #paths))
}

/// **distances** shortest completions for sampling, by breadth-first search along reversed transitions
/// - `table` row offsets, including the dead row
/// - `width` columns per row, the last for end of input
/// - `marks` the first accepting row offset
/// - `@return` byte counts per row, or `u32::MAX` for rows with no completion
fn distances(table: &[u32], width: usize, marks: u32) -> Vec<u32> {
    let mut steps = vec![u32::MAX; table.len() / width];
    let mut back = vec![Vec::new(); steps.len()];
    let mut queue = std::collections::VecDeque::new();
    for (index, row) in table.chunks_exact(width).enumerate() {
        // [1] lookahead or EOF
        if row.iter().any(|&next| next >= marks) {
            steps[index] = 0;
            queue.push_back(index);
        }
        for &next in &row[..width - 1] {
            if next != 0 {
                back[next as usize / width].push(index);
            }
        }
    }
    while let Some(to) = queue.pop_front() {
        for &from in &back[to] {
            if steps[from] == u32::MAX {
                steps[from] = steps[to] + 1;
                queue.push_back(from);
            }
        }
    }
    steps
}

/// **leadbyte** each byte that a match of `text`, other than an empty one, can start with
/// The prediction reserves `0xFF` for EOF. A regex never consumes it in UTF-8.
/// - `text` the regex
/// - `@return` byte `b` at bit `b % 8` of `[b / 8]`; an error as `compile` gives
pub fn leadbyte(text: &LitStr) -> syn::Result<[u8; 32]> {
    let (dfa, first) = build(text)?;
    let (mut back, mut good) = (HashMap::<StateID, Vec<StateID>>::new(), Vec::new());
    for id in states(&dfa, first) {
        let next: Vec<StateID> = (0..=255u8).map(|byte| dfa.next_state(id, byte)).collect();
        // [1] matches show one byte late
        if next.iter().chain([&dfa.next_eoi_state(id)]).any(|&to| dfa.is_match_state(to)) {
            good.push(id);
        }
        next.into_iter().for_each(|to| back.entry(to).or_default().push(id));
    }
    let mut seen: HashSet<StateID> = good.iter().copied().collect();
    while let Some(id) = good.pop() {
        good.extend(back.get(&id).into_iter().flatten().filter(|&&from| seen.insert(from)));
    }
    let mut bytes = [0; 32];
    for byte in (0..u8::MAX).filter(|&byte| seen.contains(&dfa.next_state(first, byte))) {
        bytes[usize::from(byte / 8)] |= 1 << (byte % 8);
    }
    Ok(bytes)
}

/// **nullable** whether `text` can match the empty string
/// - `text` the regex
/// - `@return` whether its shortest match is empty; an error at `text` if it does not parse
pub fn nullable(text: &LitStr) -> syn::Result<bool> {
    let hir = regex_syntax::parse(&text.value()).map_err(|error| syn::Error::new(text.span(), error))?;
    Ok(hir.properties().minimum_len() == Some(0))
}

/// **build** the DFA of `text` and its start state, as `compile` describes them
/// - `text` the regex
/// - `@return` the DFA and its anchored start state; an error at `text` as `compile` gives
fn build(text: &LitStr) -> syn::Result<(dense::DFA<Vec<u32>>, StateID)> {
    let pattern = text.value();
    let fail = |message: String| syn::Error::new(text.span(), message);
    let hir = regex_syntax::parse(&pattern).map_err(|error| fail(error.to_string()))?;
    if hir.properties().look_set().contains_word_unicode() {
        return Err(fail(String::from(
            "a peggen regex is a DFA, which cannot match a Unicode word boundary \
             (`\\b`, `\\B`, `\\b{…}`, `\\<`, `\\>`); write `(?-u:\\b)` for an ASCII one",
        )));
    }
    let config = dense::Config::new()
        .start_kind(StartKind::Anchored)
        .match_kind(MatchKind::LeftmostFirst)
        .minimize(true)
        .dfa_size_limit(Some(DFALIMIT))
        .determinize_size_limit(Some(DFALIMIT));
    let dfa = dense::Builder::new().configure(config).build(&pattern)
        .map_err(|error| fail(format!("peggen cannot build this regex's DFA: {error}")))?;
    let first = dfa.start_state(&start::Config::new().anchored(Anchored::Yes))
        .map_err(|error| fail(format!("peggen cannot start this regex's DFA: {error}")))?;
    Ok((dfa, first))
}

/// **states** the live states of `dfa` reachable from `start`, breadth first, `start` first
/// - `dfa` the DFA
/// - `start` its start state
/// - `@return` the states, which `compile` lays out after the dead row, with match rows last
fn states(dfa: &dense::DFA<Vec<u32>>, start: StateID) -> Vec<StateID> {
    let mut order = Vec::new();
    let mut seen = HashSet::new();
    if !dfa.is_dead_state(start) {
        order.push(start);
        seen.insert(start);
    }
    let mut place = 0;
    while place < order.len() {
        let id = order[place];
        let next = (0..=255u8).map(|byte| dfa.next_state(id, byte)).chain([dfa.next_eoi_state(id)]);
        for to in next {
            if !dfa.is_dead_state(to) && seen.insert(to) {
                order.push(to);
            }
        }
        place += 1;
    }
    order
}
