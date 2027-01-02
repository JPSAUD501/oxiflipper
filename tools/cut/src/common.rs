// SPDX-License-Identifier: GPL-3.0-only

//! Who gets the numbers of short calls: the functions that are called most, and instructions that several functions have in
//! common. Those become a function of their own, which pays from two instructions on when it takes two bytes to call it.
//!
//! LLVM does the same with calls of four bytes. A second round of its own makes wrong code, because it forgets that the end
//! of a function needs the address of the caller. Here every instruction says whether that is still needed after it
//! ([`Step::is_free`]), and only where it is not can a call go.

use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, HashSet};
use std::fmt::Write;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::RangeInclusive;

use crate::base::Base;
use crate::text::{Function, Kind, Step, functions, size};
use crate::whole::Whole;

/// The table that `firmware/src/short.rs` reads.
pub const TABLE: &str = "_short_calls";
/// What LLVM moved out of several functions. It can be a part of anything.
pub const SHARED: &str = "OUTLINED_FUNCTION_";
/// The instructions that call, each without its number in the table, and the numbers that it can have. The first are `svc`
/// and `udf`, and the last are none that there is. `svc 0` is how an app is entered, and `udf 0` and `udf 254` are faults.
const CALLS: [(u16, RangeInclusive<usize>); 3] =
    [(0xdf00, 1..=255), (0xde00 - 256, 257..=509), (0xb700 - 512, 512..=1023)];
/// A number takes this much of the table.
const WORD: usize = 4;
/// Longer ones are rare, and looking for them takes time.
const LONGEST: usize = 24;

/// Writes the text again with short calls, but for the sections that keep theirs.
pub fn shorten(text: &str, whole: &Whole, base: &Base, keep: &BTreeSet<usize>) -> String {
    let functions = functions(text);
    let names = Names::new(whole, base);
    let all = Tokens::of(&functions, &names, keep);
    let chosen = all.choose();
    all.write(text, &chosen)
}

/// The names of what is in the firmware.
struct Names<'t> {
    sections: HashMap<&'t str, usize>,
    /// The linker joins functions that are the same. Each name has the one that stands for all of them.
    same: HashMap<&'t str, &'t str>,
    here: &'t Base,
}

impl<'t> Names<'t> {
    fn new(whole: &'t Whole, base: &'t Base) -> Self {
        let (mut sections, mut places) = (HashMap::new(), BTreeMap::<&str, u32>::new());
        places.extend(base.others.iter().map(|(name, place)| (&**name, place.address)));
        for (name, (section, value)) in whole.named().filter(|(name, _)| !name.is_empty() && !name.starts_with('$')) {
            sections.insert(name, section);
            match base.places.get(&section) {
                Some(place) => _ = places.insert(name, place.wrapping_add(value)),
                None => _ = places.remove(name),
            }
        }
        let mut first = HashMap::new();
        let same = places.iter().map(|(name, address)| (*name, *first.entry(*address).or_insert(*name))).collect();
        Self { sections, same, here: base }
    }
}

struct Token<'t> {
    step: Step<'t>,
    /// The same for the same instruction.
    id: u32,
    size: usize,
    /// Whether it is in the firmware, and not only in a piece.
    is_here: bool,
}

/// What gets a number.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
enum What<'t> {
    /// A function that is called, or where the caller ends.
    Function { name: &'t str, is_call: bool },
    /// Instructions as they are from this token on.
    Common { from: usize, count: usize },
}

struct Tokens<'t> {
    all: Vec<Token<'t>>,
}

/// What has a number, and where each common one is.
struct Chosen<'t> {
    numbers: BTreeMap<What<'t>, usize>,
    places: HashMap<usize, What<'t>>,
}

impl<'t> Tokens<'t> {
    fn of(functions: &[Function<'t>], names: &Names<'t>, keep: &BTreeSet<usize>) -> Self {
        // An exception between the two ends of such a loop ends what it began, and it would never come to its end. LLVM can
        // have moved a part of one out.
        let exclusive: HashSet<_> = functions.iter().filter(|one| one.is_exclusive).map(|one| one.name).collect();
        let is_part = |step: &Step<'_>| matches!(step.kind, Kind::Call(name) | Kind::Jump(name) if name.starts_with(SHARED) && exclusive.contains(name));
        let (mut all, mut ids) = (Vec::new(), HashMap::new());
        for function in functions {
            let Some(section) = names.sections.get(function.name) else { continue };
            if keep.contains(section) || function.is_exclusive || function.steps.iter().any(is_part) {
                continue;
            }
            let is_here = names.here.places.contains_key(section);
            for step in &function.steps {
                let mut step = *step;
                let same = |name| names.same.get(name).copied();
                step.kind = match step.kind {
                    Kind::Call(name) => same(name).map_or(Kind::Fixed, Kind::Call),
                    Kind::Jump(name) => same(name).map_or(Kind::Fixed, Kind::Jump),
                    Kind::Plain if step.text.split_once("16:").is_some_and(|(_, name)| same(name).is_none()) => {
                        Kind::Fixed
                    }
                    kind => kind,
                };
                let next = ids.len() as u32;
                let text = if let Kind::Call(_) | Kind::Jump(_) = step.kind { "" } else { step.text };
                let id = *ids.entry((step.kind, text)).or_insert(next);
                all.push(Token { step, id, size: size(&step), is_here });
            }
        }
        Self { all }
    }

    /// How many instructions from here on can be one function, each time up to another one.
    fn ends(&self, from: usize) -> impl Iterator<Item = usize> {
        let mut is_clean = !self.all[from].step.is_inside;
        let mut is_over = !is_clean;
        (1..=LONGEST)
            .map_while(move |count| {
                let Token { step, .. } = self.all.get(from + count - 1).filter(|_| !is_over)?;
                if step.kind == Kind::Fixed || count > 1 && step.is_aim {
                    return None;
                }
                is_over = step.kind != Kind::Plain;
                let can_end = match step.kind {
                    Kind::Plain => {
                        is_clean &= !step.has_return && !step.moves_stack;
                        is_clean && step.is_free
                    }
                    Kind::Call(_) | Kind::Through(_) => is_clean && count > 1,
                    _ => count > 1,
                };
                let is_whole = self.all.get(from + count).is_none_or(|next| !next.step.is_inside);
                Some((can_end && is_whole).then_some(count))
            })
            .flatten()
    }

    fn hash(&self, from: usize, count: usize) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.all[from..from + count].iter().for_each(|token| token.id.hash(&mut hasher));
        hasher.finish()
    }

    fn is_same(&self, one: usize, other: usize, count: usize) -> bool {
        (0..count).all(|at| self.all[one + at].id == self.all[other + at].id)
    }

    /// Everything that may be worth a number, with where it is.
    fn candidates(&self) -> HashMap<What<'t>, Vec<usize>> {
        let mut counts = HashMap::<_, (usize, usize)>::new();
        for from in (0..self.all.len()).filter(|from| self.all[*from].is_here) {
            for count in self.ends(from) {
                counts.entry((self.hash(from, count), count)).or_insert((from, 0)).1 += 1;
            }
        }
        counts.retain(|_, (_, times)| *times > 1);
        let mut all = HashMap::<_, Vec<_>>::new();
        for (from, token) in self.all.iter().enumerate() {
            if let Some(function) = function(token) {
                all.entry(function).or_default().push(from);
            }
            for count in self.ends(from) {
                if let Some((first, _)) = counts.get(&(self.hash(from, count), count))
                    && self.is_same(*first, from, count)
                {
                    all.entry(What::Common { from: *first, count }).or_default().push(from);
                }
            }
        }
        all
    }

    /// Takes the best one again and again. What a number gains only gets less with what was taken before it, so the best one
    /// of before is looked at again first.
    fn choose(&self) -> Chosen<'t> {
        let all = self.candidates();
        let mut best: BinaryHeap<_> = all.keys().map(|what| (i64::MAX, *what)).collect();
        let most = CALLS.into_iter().map(|(_, numbers)| numbers.count()).sum();
        let (mut taken, mut chosen, mut places) = (vec![false; self.all.len()], HashMap::new(), HashMap::new());
        while chosen.len() < most
            && let Some((before, what)) = best.pop()
        {
            let free = self.free(what, &all[&what], &taken);
            let gain = self.gain(what, &free, &chosen);
            if gain <= 0 {
                continue;
            }
            if gain < before && best.peek().is_some_and(|(next, _)| *next > gain) {
                best.push((gain, what));
                continue;
            }
            if let What::Common { count, .. } = what {
                for from in &free {
                    taken[*from..from + count].fill(true);
                    places.insert(*from, what);
                }
            }
            chosen.insert(what, free.iter().filter(|from| self.all[**from].is_here).count());
        }
        let mut most: Vec<_> = chosen.into_iter().map(|(what, times)| (std::cmp::Reverse(times), what)).collect();
        most.sort();
        // `svc` takes less time than `udf`.
        let numbers = CALLS.into_iter().flat_map(|(_, numbers)| numbers);
        Chosen { numbers: most.into_iter().map(|(_, what)| what).zip(numbers).collect(), places }
    }

    /// The places of it that nothing else took, and that do not lie over each other.
    fn free(&self, what: What<'t>, places: &[usize], taken: &[bool]) -> Vec<usize> {
        let count = if let What::Common { count, .. } = what { count } else { 1 };
        let mut next = 0;
        let is_free = |from: &usize| {
            let is_free = *from >= next && !taken[*from..from + count].contains(&true);
            if is_free {
                next = from + count;
            }
            is_free
        };
        places.iter().copied().filter(is_free).collect()
    }

    /// How many bytes less the firmware takes with a number for it.
    fn gain(&self, what: What<'t>, places: &[usize], chosen: &HashMap<What<'t>, usize>) -> i64 {
        let takes = |token: &Token<'t>| match function(token) {
            Some(function) if chosen.contains_key(&function) => 2,
            _ => token.size,
        };
        let times = places.iter().filter(|from| self.all[**from].is_here).count();
        let (before, body) = match what {
            What::Function { .. } => (4, 0),
            What::Common { from, count } => {
                let tokens = &self.all[from..from + count];
                let before = tokens.iter().map(takes).sum();
                (before, before + if tokens[count - 1].step.kind == Kind::Plain { 2 } else { 0 })
            }
        };
        ((before - 2) * times) as i64 - (body + WORD) as i64
    }

    fn write(&self, text: &str, chosen: &Chosen<'t>) -> String {
        let Chosen { numbers, places } = chosen;
        // What comes in the place of a line.
        let mut instead = HashMap::new();
        let mut from = 0;
        while let Some(token) = self.all.get(from) {
            let (what, count) = match places.get(&from) {
                Some(what @ What::Common { count, .. }) => (Some(*what), *count),
                _ => (function(token), 1),
            };
            if let Some(number) = what.and_then(|what| numbers.get(&what)) {
                instead.insert(token.step.line, Some(*number));
                instead.extend(self.all[from + 1..from + count].iter().map(|token| (token.step.line, None)));
            }
            from += count;
        }
        let mut out = String::with_capacity(text.len());
        for (line, full) in text.lines().enumerate() {
            match instead.get(&line) {
                None => out += full,
                Some(None) => continue,
                Some(Some(number)) => out += &call(*number),
            }
            out.push('\n');
        }
        self.write_common(&mut out, numbers);
        self.write_table(&mut out, numbers);
        out
    }

    /// The functions that were none before. They have such names as those of LLVM, as nobody wrote them either.
    fn write_common(&self, out: &mut String, numbers: &BTreeMap<What<'t>, usize>) {
        for (what, number) in numbers {
            let What::Common { from, count } = *what else { continue };
            let name = common(*number);
            _ = writeln!(out, "\t.section\t.text.{name},\"ax\",%progbits\n\t.p2align\t1\n\t.type\t{name},%function");
            _ = writeln!(out, "\t.code\t16\n\t.thumb_func\n{name}:");
            let tokens = &self.all[from..from + count];
            for token in tokens {
                _ = match token.step.kind {
                    // The one who is called last returns to where this was called.
                    Kind::Call(name) | Kind::Jump(name) => {
                        match numbers.get(&What::Function { name, is_call: false }) {
                            Some(number) => writeln!(out, "{}", call(*number)),
                            None => writeln!(out, "\tb\t{name}"),
                        }
                    }
                    Kind::Through(register) => writeln!(out, "\tbx\t{register}"),
                    _ => writeln!(out, "\t{}", token.step.text),
                };
            }
            if tokens[count - 1].step.kind == Kind::Plain {
                *out += "\tbx\tlr\n";
            }
            _ = writeln!(out, "\t.size\t{name}, . - {name}");
        }
    }

    /// A word for each number. That of a jump is the address without its lowest bit, which every function has.
    fn write_table(&self, out: &mut String, numbers: &BTreeMap<What<'t>, usize>) {
        let words: BTreeMap<_, _> = numbers.iter().map(|(what, number)| (*number, *what)).collect();
        _ = writeln!(out, "\t.section\t.rodata.{TABLE},\"a\",%progbits\n\t.p2align\t2\n\t.type\t{TABLE},%object");
        _ = writeln!(out, "\t.globl\t{TABLE}\n{TABLE}:");
        for number in 0..=words.keys().next_back().copied().unwrap_or(0) {
            _ = match words.get(&number) {
                Some(what) => {
                    let name = match what {
                        What::Function { name, .. } => (*name).to_owned(),
                        What::Common { .. } => common(number),
                    };
                    writeln!(out, "\t.word\t{name}{}", if self.is_called(*what) { "" } else { "-1" })
                }
                None => writeln!(out, "\t.word\t0"),
            };
        }
        _ = writeln!(out, "\t.size\t{TABLE}, . - {TABLE}");
    }

    fn is_called(&self, what: What<'t>) -> bool {
        match what {
            What::Function { is_call, .. } => is_call,
            What::Common { from, count } => {
                !matches!(self.all[from + count - 1].step.kind, Kind::Jump(_) | Kind::Return)
            }
        }
    }
}

fn function<'t>(token: &Token<'t>) -> Option<What<'t>> {
    match token.step.kind {
        Kind::Call(name) => Some(What::Function { name, is_call: true }),
        Kind::Jump(name) => Some(What::Function { name, is_call: false }),
        _ => None,
    }
}

fn call(number: usize) -> String {
    let first = CALLS.iter().find(|(_, numbers)| numbers.contains(&number)).map_or(0, |(first, _)| *first);
    format!("\t.inst.n\t{:#x}", usize::from(first) + number)
}

fn common(number: usize) -> String {
    format!("{SHARED}short_{number}")
}
