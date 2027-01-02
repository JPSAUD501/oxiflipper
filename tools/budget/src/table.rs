// SPDX-License-Identifier: GPL-3.0-only

//! The numbers as Markdown, which a terminal shows as well as the page of a pull request.

use std::cmp::Reverse;

use oxiflipper_pack::{number, stack::Depth};

use crate::measure::{Crates, Measure, Part, Ways};
use crate::oversized::{Oversized, Region, Thing};
use crate::parts::{PLANNED, kind_of};
use crate::{FLASH, PLACES};

/// With what changed since `before`, when there is one.
pub fn write(now: &Measure, before: Option<&Measure>) -> String {
    let (image, old) = (&now.image, before.map(|before| &before.image));
    let deep = |name: &str, now: Depth, old: Option<Depth>| row([name, &depth(now, old), "", ""]);
    let limited = |name: &str, takes: String, bytes, most| row([name, &takes, &number(most), &left(bytes, most)]);
    let (stack, places) = (image.stack.all(), image.places.len() as u64);
    let mut lines = vec![
        "## Budget".to_owned(),
        String::new(),
        row(["The firmware", "Takes", "At most", "Left"]),
        "| --- | ---: | ---: | ---: |".to_owned(),
        limited("Flash", cell(image.flash, old.map(|old| old.flash)), image.flash, FLASH),
        row(["Memory from the start on", &cell(image.memory, old.map(|old| old.memory)), "", ""]),
        limited("Stack", depth(stack, old.map(|old| old.stack.all())), stack.bytes, image.room),
        deep("the start, which is over before any task runs", image.stack.start, old.map(|old| old.stack.start)),
        deep("or `main` while they run", image.stack.main, old.map(|old| old.stack.main)),
        deep(
            &format!("on that, the deepest task: `{}`", image.stack.task_name),
            image.stack.task,
            old.map(|old| old.stack.task),
        ),
        deep("on either, the interrupts", image.stack.interrupts, old.map(|old| old.stack.interrupts)),
        deep("or the part of the start without them", image.stack.alone, old.map(|old| old.stack.alone)),
        deep("on that, a panic", image.stack.panic, old.map(|old| old.stack.panic)),
        limited(
            "Stack of the card, with the interrupts",
            depth(image.card.0, old.map(|old| old.card.0)),
            image.card.0.bytes,
            image.card.1,
        ),
        limited(
            "Stack of the errands, with the interrupts",
            depth(image.errands.0, old.map(|old| old.errands.0)),
            image.errands.0.bytes,
            image.errands.1,
        ),
        row(["Largest future", &cell(image.future, old.map(|old| old.future)), "", ""]),
        limited("Places in the source", cell(places, old.map(|old| old.places.len() as u64)), places, PLACES),
        String::new(),
        row(["Part from the card", "Memory", "At most", "Left", "Stack", "A work"]),
        "| --- | ---: | ---: | ---: | ---: | ---: |".to_owned(),
    ];
    lines.extend(
        now.parts
            .iter()
            .map(|(name, part)| line_of(name, part, image.arena, before.and_then(|before| before.parts.get(name)))),
    );
    let missing: Vec<_> = PLANNED.iter().map(|(name, _)| *name).filter(|name| !now.parts.contains_key(*name)).collect();
    if !missing.is_empty() {
        lines.extend([String::new(), format!("Not there yet: {}.", missing.join(", "))]);
    }
    lines.extend([
        String::new(),
        crates(&now.crates, before.map(|before| &before.crates)),
        String::new(),
        "In bytes. A function counts for the crate that has its source, and what the compiler put inside of another one \
         counts there. Constants are only in the flash of the whole firmware. The stack is the deepest way through the \
         calls that can be read, whether it is ever taken or not. `+`: someone is called there through a pointer, or \
         calls itself, and that is not in the number."
            .to_owned(),
    ]);
    lines.join("\n")
}

/// By how much each region is too small, and what is large in them.
pub fn oversized(firmware: &Oversized) -> String {
    let mut lines = vec![
        "## The firmware, with room for anything".to_owned(),
        String::new(),
        row(["Region", "Takes", "Has", "Left"]),
        "| --- | ---: | ---: | ---: |".to_owned(),
    ];
    let regions = firmware.regions.iter();
    lines.extend(regions.map(|one| row([one.name, &number(one.takes), &number(one.most), &left(one.takes, one.most)])));
    lines.extend([String::new(), crates(&firmware.crates, None)]);
    lines.push(row(["constants without a name", &number(firmware.nameless)]));
    for (title, things) in [("flash", &firmware.largest), ("memory", &firmware.largest_in_memory)] {
        lines.extend([String::new(), format!("### The largest in the {title}"), String::new()]);
        lines.extend([row(["Bytes", "Crate", "What"]), "| ---: | --- | --- |".to_owned()]);
        lines.extend(things.iter().map(thing));
    }
    if !firmware.pieces.is_empty() {
        lines.extend([String::new(), "### On the card, and not here".to_owned(), String::new()]);
        lines.push(firmware.pieces.clone());
    }
    lines.join("\n")
}

/// The regions of the same program with one thing or another in it.
pub fn hosts(all: &[(&str, Vec<Region>)]) -> String {
    let names = all.first().into_iter().flat_map(|(_, regions)| regions.iter().map(|region| region.name));
    let mut lines = vec![list(std::iter::once("The whole firmware").chain(names))];
    lines.push(format!("| ---{} |", " | ---:".repeat(lines[0].matches('|').count() - 2)));
    lines.extend(all.iter().map(|(name, regions)| {
        let takes: Vec<_> = regions.iter().map(|region| number(region.takes)).collect();
        list(std::iter::once(*name).chain(takes.iter().map(String::as_str)))
    }));
    lines.join("\n")
}

pub fn list<'t>(cells: impl Iterator<Item = &'t str>) -> String {
    format!("| {} |", cells.collect::<Vec<_>>().join(" | "))
}

fn thing(one: &Thing) -> String {
    /// A name with its generics can fill a page.
    const LONGEST: usize = 160;
    let mut name: String = one.name.chars().take(LONGEST).collect();
    if name.len() < one.name.len() {
        name.push('…');
    }
    row([&number(one.bytes), &one.owner, &format!("`{name}`")])
}

/// Each way with its functions, from the one that starts it to the deepest.
pub fn ways(ways: &Ways) -> String {
    let mut lines = Vec::new();
    if let Some(room) = ways.room.map(number) {
        lines.push(match ways.stack {
            Some(stack) => format!("The stack takes {} bytes of {room}.", depth(stack, None)),
            None => format!("There are {room} bytes for the stack."),
        });
    }
    for (of, stack) in [("the card", ways.card), ("the errands", ways.errands), ("the work itself", ways.own)] {
        if let Some((takes, most)) = stack {
            lines.push(format!("The one of {of} takes {} bytes of {}.", depth(takes, None), number(most)));
        }
    }
    if !lines.is_empty() {
        lines.push(String::new());
    }
    for (title, ways) in &ways.groups {
        lines.extend([format!("## {title}"), String::new()]);
        for way in ways {
            lines.push(format!("{:>7}", number(way.bytes)));
            // One that only passes it on to another takes nothing.
            let steps = way.steps.iter().filter(|(_, bytes)| *bytes > 0);
            lines.extend(steps.map(|(name, bytes)| format!("{:>7}  {name}", format!("+{}", number(*bytes)))));
            lines.push(String::new());
        }
    }
    lines.join("\n")
}

/// The largest first.
pub fn crates(now: &Crates, before: Option<&Crates>) -> String {
    let mut lines = vec![row(["Crate", "Code"]), "| --- | ---: |".to_owned()];
    let mut sorted: Vec<_> = now.iter().collect();
    sorted.sort_by_key(|(_, bytes)| Reverse(**bytes));
    let old = |name: &str| before.map(|before| before.get(name).copied().unwrap_or(0));
    lines.extend(sorted.into_iter().map(|(name, bytes)| row([name, &cell(*bytes, old(name))])));
    let gone = before.into_iter().flatten().filter(|(name, _)| !now.contains_key(*name));
    lines.extend(gone.map(|(name, bytes)| row([name, &cell(0, Some(*bytes))])));
    lines.join("\n")
}

fn line_of(name: &str, now: &Part, arena: u64, before: Option<&Part>) -> String {
    let most = kind_of(name).most(arena);
    row([
        name,
        &cell(now.memory, before.map(|before| before.memory)),
        &number(most),
        &left(now.memory, most),
        &depth(now.stack, before.map(|before| before.stack)),
        &cell(now.work, before.map(|before| before.work)),
    ])
}

pub fn left(takes: u64, most: u64) -> String {
    match most.checked_sub(takes) {
        Some(left) => number(left),
        None => format!("**−{}**", number(takes - most)),
    }
}

pub fn row<const COUNT: usize>(cells: [&str; COUNT]) -> String {
    format!("| {} |", cells.join(" | "))
}

fn depth(now: Depth, before: Option<Depth>) -> String {
    let open = if now.is_open { "+" } else { "" };
    format!("{}{open}{}", number(now.bytes), change(now.bytes, before.map(|before| before.bytes)))
}

fn cell(now: u64, before: Option<u64>) -> String {
    format!("{}{}", number(now), change(now, before))
}

fn change(now: u64, before: Option<u64>) -> String {
    match before {
        Some(before) if now > before => format!(" (**+{}**)", number(now - before)),
        Some(before) if now < before => format!(" (−{})", number(before - now)),
        _ => String::new(),
    }
}
