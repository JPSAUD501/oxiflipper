// SPDX-License-Identifier: GPL-3.0-only

//! The numbers as Markdown, which a terminal shows as well as the page of a pull request.

use crate::measure::{Measure, Part, Whole};
use crate::stack::Depth;
use crate::{FLASH_LIMIT, MEMORY_LIMIT};

/// With what changed since `base`, when there is one.
pub fn write(now: &Measure, base: Option<&Measure>) -> String {
    let mut lines = vec![
        "## Budget".to_owned(),
        String::new(),
        row(["Whole image", "Flash", "Static memory", "Deepest stack", "Memory in all", "Largest future"]),
        "| --- | ---: | ---: | ---: | ---: | ---: |".to_owned(),
        whole("the firmware", &now.image, base.map(|base| &base.image)),
        whole("with all that the crates offer", &now.together, base.map(|base| &base.together)),
        row(["*its limit*", &number(FLASH_LIMIT), "", "", &number(MEMORY_LIMIT), ""]),
        String::new(),
        row(["Crate", "Code", "Constants", "Static memory", "Largest future", "Deepest stack", "Code in the whole"]),
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: |".to_owned(),
    ];
    let find = |name: &str| base.and_then(|base| base.crates.iter().find(|one| one.name == name));
    lines.extend(now.crates.iter().map(|one| part(one, base.map(|_| find(&one.name)))));
    let gone =
        base.iter().flat_map(|base| &base.crates).filter(|old| now.crates.iter().all(|one| one.name != old.name));
    lines.extend(gone.map(|old| row([&format!("~~{}~~", old.name), "", "", "", "", "", ""])));
    lines.extend(now.others.iter().zip(0..).map(|((name, code), at)| {
        let before = base.and_then(|base| base.others.get(at)).map(|(_, code)| *code);
        row([&format!("*{name}*"), "", "", "", "", "", &cell(*code, before)])
    }));
    lines.extend([
        String::new(),
        "In bytes. Each crate is measured alone with what it depends on, over a program that does nothing, so what two of \
         them share is in both. The last column is the code of the image with all of them, by the crate that has the \
         source of each function. What the compiler put inside of another function counts there. A stack is the \
         deepest way through the calls that can be read, whether it is ever taken or not. `+` after it: someone is called \
         there through a pointer, or calls itself, and that is not in the number. The stack of an image is that of \
         `main`, the deepest task, the deepest interrupt of each urgency on top of the others, and a panic at the end."
            .to_owned(),
    ]);
    lines.join("\n")
}

pub fn number(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

fn whole(name: &str, now: &Whole, base: Option<&Whole>) -> String {
    row([
        name,
        &cell(now.size.flash(), base.map(|base| base.size.flash())),
        &cell(now.size.memory, base.map(|base| base.size.memory)),
        &deep(now.stack, base.map(|base| base.stack)),
        &cell(now.memory(), base.map(Whole::memory)),
        &cell(now.future, base.map(|base| base.future)),
    ])
}

/// `base` is None without anything to compare with, and Some(None) for a crate that is new.
fn part(now: &Part, base: Option<Option<&Part>>) -> String {
    let before = |get: fn(&Part) -> u64| base.map(|base| base.map_or(0, get));
    row([
        &now.name,
        &cell(now.size.code, before(|one| one.size.code)),
        &cell(now.size.constants, before(|one| one.size.constants)),
        &cell(now.size.memory, before(|one| one.size.memory)),
        &cell(now.future, before(|one| one.future)),
        &deep(now.stack, base.map(|base| base.map_or(Depth::default(), |one| one.stack))),
        &cell(now.within, before(|one| one.within)),
    ])
}

fn row<const COUNT: usize>(cells: [&str; COUNT]) -> String {
    format!("| {} |", cells.join(" | "))
}

fn deep(now: Depth, before: Option<Depth>) -> String {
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
