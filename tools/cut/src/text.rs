// SPDX-License-Identifier: GPL-3.0-only

//! The assembler text of a program, as far as it is the compiler's: each instruction, and what has to be known of it before
//! it may run from somewhere else.

use std::collections::{HashMap, HashSet};

/// The address where a caller goes on. What is called from another place finds its own there.
const RETURN: &str = "lr";

/// How an instruction goes on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind<'t> {
    /// With the next one.
    Plain,
    /// It calls this one.
    Call(&'t str),
    /// It calls whoever is in this register.
    Through(&'t str),
    /// It goes on to another function, which returns to whoever called this one.
    Jump(&'t str),
    /// To whoever called this one.
    Return,
    /// It has to stay where it is: it goes elsewhere in its function, it is a part of an `it` that is not whole, or it is none
    /// of the compiler's.
    Fixed,
}

#[derive(Clone, Copy, Debug)]
pub struct Step<'t> {
    /// Its line in the text.
    pub line: usize,
    /// Without what the compiler notes behind it.
    pub text: &'t str,
    pub kind: Kind<'t>,
    /// It is in an `it` that began before it.
    pub is_inside: bool,
    /// Something before it in the same function goes here, so it starts anew.
    pub is_aim: bool,
    /// It reads where the caller goes on, or writes it.
    pub has_return: bool,
    /// It moves the stack.
    pub moves_stack: bool,
    /// Nobody reads any more after it where the caller goes on.
    pub is_free: bool,
}

pub struct Function<'t> {
    pub name: &'t str,
    pub steps: Vec<Step<'t>>,
    /// It has a loop that ends only when nothing came between two of its instructions.
    pub is_exclusive: bool,
}

/// All that the compiler made, without what has assembler of its own as a whole.
pub fn functions(text: &str) -> Vec<Function<'_>> {
    let (mut all, mut name, mut open) = (Vec::new(), "", None::<Reader<'_>>);
    for (line, full) in text.lines().enumerate() {
        if let Some(reader) = &mut open {
            if full == "\t.fnend" {
                all.extend(open.take().map(Reader::finish));
            } else {
                reader.read(line, full);
            }
        } else if full == "\t.fnstart" {
            open = Some(Reader::new(name));
        } else if let Some(label) = full.strip_suffix(':').filter(|label| !label.starts_with(['.', '\t'])) {
            name = label;
        }
    }
    all
}

struct Reader<'t> {
    function: Function<'t>,
    /// Where each label is, by the number of the next step.
    labels: HashMap<&'t str, usize>,
    is_aim: bool,
    /// What is left of an `it`.
    inside: usize,
    is_inline: bool,
}

impl<'t> Reader<'t> {
    fn new(name: &'t str) -> Self {
        let function = Function { name, steps: Vec::new(), is_exclusive: false };
        Self { function, labels: HashMap::new(), is_aim: true, inside: 0, is_inline: false }
    }

    fn read(&mut self, line: usize, full: &'t str) {
        let full = match full.trim_ascii() {
            "@APP" => return self.is_inline = true,
            "@NO_APP" => return self.is_inline = false,
            full => full.split('@').next().unwrap_or_default().trim_ascii_end(),
        };
        if let Some(label) = full.strip_suffix(':') {
            self.labels.insert(label, self.function.steps.len());
            // Those are for a debugger, unless someone wrote them.
            self.is_aim |= self.is_inline || !label.starts_with(".Ltmp") && !label.starts_with(".Lfunc");
            return;
        }
        if full.is_empty() || full.starts_with('.') {
            // Numbers between the instructions.
            self.is_aim |= [".byte", ".short", ".long", ".p2align"].iter().any(|data| full.starts_with(data));
            return;
        }
        let what = full.split_ascii_whitespace().next().unwrap_or_default();
        self.function.is_exclusive |= what.starts_with("ldrex") || what.starts_with("strex") || what == "clrex";
        let is_inside = self.inside > 0;
        let kind = if self.is_inline { Kind::Fixed } else { kind(full, what, is_inside) };
        self.function.steps.push(Step {
            line,
            text: full,
            kind,
            is_inside,
            is_aim: std::mem::take(&mut self.is_aim),
            has_return: has(full, RETURN),
            moves_stack: moves_stack(full, what),
            is_free: false,
        });
        self.inside = self.inside.saturating_sub(1);
        if let Some(more) = what.strip_prefix("it").filter(|more| more.chars().all(|one| matches!(one, 't' | 'e'))) {
            self.inside = more.len() + 1;
        }
    }

    /// Goes back from each end to find where the address of the caller is still needed.
    fn finish(mut self) -> Function<'t> {
        let steps = &mut self.function.steps;
        let aims: HashSet<usize> = self.labels.values().copied().collect();
        // Whether it is needed before each step.
        let mut needed = vec![false; steps.len() + 1];
        loop {
            let mut is_done = true;
            for at in (0..steps.len()).rev() {
                let after = match after(steps[at].text) {
                    After::Next => needed[at + 1],
                    After::Aim(label) => self.labels.get(label).is_none_or(|to| needed[*to]),
                    After::Either(label) => needed[at + 1] || self.labels.get(label).is_none_or(|to| needed[*to]),
                    After::Any => aims.iter().any(|to| needed[*to]),
                    After::Caller => true,
                    After::Nobody => false,
                };
                steps[at].is_free = !after;
                let before = match returns(&steps[at]) {
                    Returns::Writes => false,
                    Returns::Reads => true,
                    Returns::Neither => after,
                };
                is_done &= needed[at] == before;
                needed[at] = before;
            }
            if is_done {
                return self.function;
            }
        }
    }
}

fn kind<'t>(full: &'t str, what: &str, is_inside: bool) -> Kind<'t> {
    let rest = full.split_ascii_whitespace().nth(1).unwrap_or_default();
    let is_elsewhere = !rest.is_empty() && !rest.starts_with('.');
    match what {
        "bl" if is_elsewhere => Kind::Call(rest),
        "blx" if rest != RETURN => Kind::Through(rest),
        "b" | "b.w" if is_elsewhere => Kind::Jump(rest),
        "bx" if rest == RETURN => Kind::Return,
        "pop" | "pop.w" if has(full, "pc") => Kind::Return,
        // A condition that is not taken goes on with the next one.
        _ if is_inside
            && (what.starts_with('b') && !what.starts_with("bi") && !what.starts_with("bf") || has(full, "pc")) =>
        {
            Kind::Fixed
        }
        _ if is_inside => Kind::Plain,
        "cbz" | "cbnz" | "tbb" | "tbh" | "udf" | "bkpt" | "adr" | "adr.w" | "svc" => Kind::Fixed,
        _ if what.starts_with('b') && !["bic", "bfi", "bfc"].iter().any(|other| what.starts_with(other)) => Kind::Fixed,
        // A number beside the function, which is not beside another one.
        _ if full.contains(".L") || has(full, "pc") => Kind::Fixed,
        _ => Kind::Plain,
    }
}

/// Where the core can be after an instruction.
enum After<'t> {
    Next,
    Aim(&'t str),
    Either(&'t str),
    Any,
    /// Behind the one who called.
    Caller,
    Nobody,
}

fn after(full: &str) -> After<'_> {
    let mut words = full.split_ascii_whitespace();
    let (what, rest) = (words.next().unwrap_or_default(), words.next_back().unwrap_or_default());
    match what {
        "b" | "b.w" if rest.starts_with('.') => After::Aim(rest),
        "b" | "b.w" | "bx" => After::Caller,
        "pop" | "pop.w" | "ldr" | "ldm.w" if has(full, "pc") && !full.contains('[') => After::Nobody,
        "ldr" | "ldr.w" | "mov" if full.split_ascii_whitespace().nth(1) == Some("pc,") => After::Caller,
        "tbb" | "tbh" => After::Any,
        "udf" => After::Nobody,
        _ if what.starts_with('b') || what.starts_with("cb") => match rest {
            rest if rest.starts_with('.') => After::Either(rest),
            _ => After::Next,
        },
        _ => After::Next,
    }
}

enum Returns {
    Writes,
    Reads,
    Neither,
}

/// What an instruction does with the address where the caller goes on. When in doubt it reads it.
fn returns(step: &Step<'_>) -> Returns {
    let what = step.text.split_ascii_whitespace().next().unwrap_or_default();
    if !step.is_inside && matches!(what, "bl" | "blx") && !step.has_return {
        return Returns::Writes;
    }
    if !step.has_return {
        return Returns::Neither;
    }
    let base = what.trim_end_matches(".w");
    let is_first =
        step.text[what.len()..].trim_ascii_start().starts_with("lr,") && step.text.match_indices(RETURN).count() == 1;
    let writes = matches!(
        base,
        "ldr"
            | "ldrb"
            | "ldrh"
            | "ldrd"
            | "mov"
            | "movs"
            | "movw"
            | "mvn"
            | "mvns"
            | "add"
            | "adds"
            | "addw"
            | "sub"
            | "subs"
            | "and"
            | "ands"
            | "orr"
            | "orrs"
            | "bic"
            | "bics"
            | "lsl"
            | "lsls"
            | "lsr"
            | "lsrs"
            | "ubfx"
            | "udiv"
            | "mul"
            | "mla"
            | "mls"
    );
    if !step.is_inside && (is_first && writes || base == "pop") { Returns::Writes } else { Returns::Reads }
}

fn moves_stack(full: &str, what: &str) -> bool {
    let base = what.trim_end_matches(".w");
    let first = full[what.len()..].trim_ascii_start();
    ["push", "pop", "vpush", "vpop"].iter().any(|one| base.starts_with(one))
        || first.starts_with("sp,")
        || full.contains("[sp, ") && full.contains("]!")
        || full.contains("[sp],")
        || full.contains("sp!")
}

/// Whether a register is among the words.
fn has(full: &str, register: &str) -> bool {
    full.split(|one: char| !one.is_ascii_alphanumeric() && one != '_' && one != '.' && one != '$')
        .any(|word| word == register)
}

/// How many bytes it takes, as far as the text says. Only what is chosen hangs on it, and never whether that is right.
pub fn size(step: &Step<'_>) -> usize {
    let what = step.text.split_ascii_whitespace().next().unwrap_or_default();
    let is_long = match step.kind {
        Kind::Call(_) | Kind::Jump(_) => true,
        Kind::Through(_) | Kind::Return => what.ends_with(".w"),
        Kind::Plain | Kind::Fixed => {
            what.ends_with(".w")
                || what.starts_with('v')
                || step.text.contains("]!")
                || step.text.contains("], #")
                || LONG.iter().any(|long| what.starts_with(long))
                || ["and", "orr", "eor", "bic", "mvn", "rsb", "adc", "sbc", "mul"].contains(&what)
        }
    };
    if is_long { 4 } else { 2 }
}

/// How those begin that only take four.
const LONG: [&str; 24] = [
    "movw", "movt", "addw", "subw", "ldrd", "strd", "ubfx", "sbfx", "bfi", "bfc", "clz", "rbit", "mla", "mls", "umull",
    "smull", "umlal", "smlal", "udiv", "sdiv", "uxtab", "uxtah", "orn", "qadd",
];
