// SPDX-License-Identifier: GPL-3.0-only

//! What everything takes: each crate alone, and all of them in one image with the firmware.

use std::collections::BTreeMap;
use std::error::Error;

use crate::checkout::{Build, Checkout, Crate};
use crate::program::{Function, Program, Size};
use crate::stack::{Depth, Stack};

/// The files that call the crates. What they call is what is measured, and not the calls.
const CALLS: &str = "crates/everything/src/";
/// What the core puts on the stack before a handler runs: 26 words with the ones of the FPU, and one to align them.
const ENTRY: Depth = Depth { bytes: 27 * 4, is_open: false };
/// The places in the vector table of the first handler that is not for something that went wrong, and of the first one
/// that is not of the core.
const FIRST_HANDLER: usize = 10;
const FIRST_INTERRUPT: usize = 15;

pub struct Measure {
    pub image: Whole,
    pub together: Whole,
    pub crates: Vec<Part>,
    /// The code of the image with all crates that is of none of them, by where it comes from.
    pub others: Vec<(&'static str, u64)>,
}

/// A whole image.
pub struct Whole {
    pub size: Size,
    pub future: u64,
    pub stack: Depth,
}

/// A crate, alone.
pub struct Part {
    pub name: String,
    /// What it adds to a program that does nothing.
    pub size: Size,
    pub future: u64,
    pub stack: Depth,
    /// How much code of the image with all crates was written in this one. What only that image has of a generic function
    /// is in it, and what two crates share is in the crate that has the source.
    pub within: u64,
}

impl Whole {
    pub const fn memory(&self) -> u64 {
        self.size.memory + self.stack.bytes
    }
}

impl Measure {
    pub fn of(checkout: &Checkout) -> Result<Self, Box<dyn Error>> {
        let nothing = size(&checkout.build(Build::Alone(None))?, &checkout.crates);
        let together = checkout.build(Build::Together)?;
        let mut crates = Vec::new();
        for one in &checkout.crates {
            let program = checkout.build(Build::Alone(Some(one)))?;
            let is_own = |function: &&Function| owner(function, &checkout.crates) == Owner::Crate(&one.name);
            let stack = Stack::of(&program, is_panic);
            let own = program.functions.iter().filter(is_own).map(|function| stack.from(function.address));
            crates.push(Part {
                name: one.name.clone(),
                size: size(&program, &checkout.crates).over(nothing),
                future: program.largest_future,
                stack: Depth::deepest(own),
                within: code_of(&together, &checkout.crates, Owner::Crate(&one.name)),
            });
        }
        let mut others = vec![
            ("the firmware", code_of(&together, &checkout.crates, Owner::Firmware)),
            ("Embassy and other crates", code_of(&together, &checkout.crates, Owner::Outside)),
        ];
        let known = crates.iter().map(|one| one.within).chain(others.iter().map(|(_, code)| *code)).sum();
        others.push(("Rust itself", size(&together, &checkout.crates).code.saturating_sub(known)));
        // The last one that is built stays where `cargo firmware` leaves its own.
        let image = whole(&checkout.build(Build::Image)?, &checkout.crates)?;
        Ok(Self { image, together: whole(&together, &checkout.crates)?, crates, others })
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Owner<'a> {
    Crate(&'a str),
    Firmware,
    Outside,
    Rust,
    /// A list of what to call.
    Calls,
}

fn owner<'a>(function: &Function, crates: &'a [Crate]) -> Owner<'a> {
    let Some(source) = &function.source else { return Owner::Rust };
    let file = source.file.as_str();
    if let Some(name) = file.strip_prefix(CALLS) {
        if function.name.ends_with("::call") {
            return Owner::Calls;
        }
        // Small callers for what is generic. The compiler puts it inside of them, so they are of the crate.
        let one = crates.iter().find(|one| name.strip_suffix(".rs") == Some(&one.name));
        return one.map_or(Owner::Calls, |one| Owner::Crate(&one.name));
    }
    match crates.iter().find(|one| file.starts_with(&one.folder)) {
        Some(one) => Owner::Crate(&one.name),
        None if file.starts_with("firmware/") => Owner::Firmware,
        None if file.contains("/.cargo/") => Owner::Outside,
        None => Owner::Rust,
    }
}

fn code_of(program: &Program, crates: &[Crate], whose: Owner<'_>) -> u64 {
    let own = program.functions.iter().filter(|function| owner(function, crates) == whose);
    own.map(|function| function.size).sum()
}

/// Without the calls that are only there to measure.
fn size(program: &Program, crates: &[Crate]) -> Size {
    let calls = code_of(program, crates, Owner::Calls);
    Size { code: program.size.code - calls, ..program.size }
}

fn is_panic(function: &Function) -> bool {
    ["core::panicking::panic_fmt", "rust_begin_unwind"].iter().any(|name| function.name.ends_with(name))
}

/// The deepest that interrupts go on top of each other. One only interrupts what is less urgent, so of those that are
/// equally urgent there is one at a time.
fn interrupts(program: &Program, stack: &Stack) -> Result<Depth, Box<dyn Error>> {
    let mut deepest = BTreeMap::new();
    for (place, address) in program.handlers.iter().enumerate().skip(FIRST_HANDLER) {
        let handler = program.functions.iter().find(|function| function.address == *address);
        if handler.is_none_or(|handler| handler.name.starts_with("DefaultHandler")) {
            continue;
        }
        let urgency = match place.checked_sub(FIRST_INTERRUPT) {
            Some(number) => *program.urgency.get(number).ok_or("an interrupt has no urgency in the firmware")?,
            // Those of the core stay as a reset leaves them.
            None => 0,
        };
        let one = stack.from(*address);
        deepest.entry(urgency).and_modify(|most: &mut Depth| *most = most.or(one)).or_insert(one);
    }
    Ok(deepest.into_values().fold(Depth::default(), |all, one| one.on(ENTRY).on(all)))
}

fn whole(program: &Program, crates: &[Crate]) -> Result<Whole, Box<dyn Error>> {
    let stack = Stack::of(program, is_panic);
    let main = program.handlers.first().copied().unwrap_or_default();
    // The executor calls a task through a pointer, so the deepest one is what nobody calls by its address.
    let tasks = program.functions.iter().filter(|function| {
        let address = function.address;
        !stack.is_called(address) && !program.handlers.contains(&address) && !is_panic(function)
    });
    let task = Depth::deepest(tasks.map(|task| stack.from(task.address)));
    let panic = Depth::deepest(
        program.functions.iter().filter(|function| is_panic(function)).map(|function| stack.from(function.address)),
    );
    let stack = panic.on(interrupts(program, &stack)?).on(task).on(stack.from(main));
    Ok(Whole { size: size(program, crates), future: program.largest_future, stack })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_more_urgent_interrupt_is_on_top_of_another() {
        // `sub sp, #n`, for 8, 16, 24 and 32 bytes.
        let functions = [2, 4, 6, 8].iter().zip(1..).map(|(words, at)| Function {
            name: String::new(),
            address: at * 16,
            size: 2,
            source: None,
            code: vec![(at * 16, vec![0x80 | words, 0xb0])],
        });
        let mut handlers = vec![0; FIRST_INTERRUPT];
        handlers.extend([16, 32, 48, 64]);
        let program = Program {
            size: Size::default(),
            functions: functions.collect(),
            largest_future: 0,
            handlers,
            urgency: vec![0x80, 0x80, 0x40, 0x80],
        };
        let deepest = interrupts(&program, &Stack::of(&program, |_| false)).expect("all have an urgency");
        assert_eq!(deepest, Depth { bytes: 32 + 24 + 2 * 108, is_open: false });
    }
}
