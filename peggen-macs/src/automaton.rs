use proc_macro2::{Literal, TokenStream};
use quote::quote;
use regex_automata::dfa::{Automaton, StartKind, dense};
use regex_automata::util::primitives::StateID;
use regex_automata::util::start;
use regex_automata::{Anchored, MatchKind};
use std::collections::{HashMap, HashSet};
use syn::LitStr;

/// The most bytes a regex's DFA may take while it is built; a regex past it fails to compile.
const DFA_LIMIT: usize = 1 << 22;

/// `::peggen::Regex::new(…)` for the regex `text`: its DFA built here, anchored at the front and leftmost-first,
/// lowered to tables. Errors at `text` for a regex that does not parse, has a Unicode word boundary, or whose DFA
/// passes `DFA_LIMIT`.
pub fn compile(text: &LitStr) -> syn::Result<TokenStream> {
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
        .dfa_size_limit(Some(DFA_LIMIT))
        .determinize_size_limit(Some(DFA_LIMIT));
    let dfa = dense::Builder::new().configure(config).build(&pattern)
        .map_err(|error| fail(format!("peggen cannot build this regex's DFA: {error}")))?;
    let first = dfa.start_state(&start::Config::new().anchored(Anchored::Yes))
        .map_err(|error| fail(format!("peggen cannot start this regex's DFA: {error}")))?;
    let mut order = states(&dfa, first);
    order.sort_by_key(|&id| dfa.is_match_state(id));
    if order.iter().any(|&id| dfa.is_quit_state(id)) {
        return Err(fail(String::from("peggen cannot build this regex's DFA: it gives up on some input")));
    }
    let classes = dfa.byte_classes();
    let width = classes.alphabet_len();
    let rows = |place: usize| (place as u32 + 1) * width as u32;
    let number: HashMap<StateID, u32> = order.iter().enumerate().map(|(place, &id)| (id, rows(place))).collect();
    let index = |id: StateID| if dfa.is_dead_state(id) { 0 } else { number[&id] };
    let mark = rows(order.iter().take_while(|&&id| !dfa.is_match_state(id)).count());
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
    let (width, start) = (Literal::usize_unsuffixed(width), index(first));
    Ok(quote!(::peggen::Regex::new(&[#(#class),*], &[#(#table),*], #width, #start, #mark)))
}

/// The bytes a match of the regex `text` can start with, bit `b % 64` of word `b / 64`: those on which its DFA's
/// start state moves to a live state. Every byte if the DFA does not build, which `compile` reports.
pub fn first(text: &LitStr) -> [u64; 4] {
    let config = dense::Config::new()
        .start_kind(StartKind::Anchored)
        .match_kind(MatchKind::LeftmostFirst)
        .dfa_size_limit(Some(DFA_LIMIT))
        .determinize_size_limit(Some(DFA_LIMIT));
    let Ok(dfa) = dense::Builder::new().configure(config).build(&text.value()) else {
        return [u64::MAX; 4];
    };
    let Ok(start) = dfa.start_state(&start::Config::new().anchored(Anchored::Yes)) else {
        return [u64::MAX; 4];
    };
    let mut out = [0u64; 4];
    for byte in (0..=255u8).filter(|&byte| !dfa.is_dead_state(dfa.next_state(start, byte))) {
        out[usize::from(byte / 64)] |= 1 << (byte % 64);
    }
    out
}

/// The states reachable from `start` in `dfa` other than the dead state, by breadth-first search, `start` first;
/// `compile` moves the match states last and numbers them by row after the dead row 0.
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
