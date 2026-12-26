// SPDX-License-Identifier: GPL-3.0-only

//! The dialogs that were recorded there.

use oxiflipper_golden::{Case, quote, unquote};

use crate::{
    bench::Bench,
    infrared::{hears_a_remote, what_went_out},
};

/// Where we chose another answer, and why.
const WE_CHOSE: &[(&str, &str, &str, &str)] = &[
    // Those that people look for first come first.
    ("the signals of a remote", "ir universal list tv\r", "\tMute\r\n\tPower\r\n", "\tPower\r\n\tMute\r\n"),
];

/// The cases of the areas that have a job here.
const CASES: &[&str] =
    &["light is seen and sent", "remotes for many devices", "the signals of a remote", "signals get a protocol"];

fn play(case: &Case, differ: &mut Vec<String>) {
    let mut bench = Bench::new();
    let mut dialog = case.all("send").zip(case.all("said"));
    while let Some((sent, said)) = dialog.next() {
        let (sent, mut there) = (unquote(sent), String::from_utf8(unquote(said)).expect("text"));
        let line = String::from_utf8_lossy(&sent).into_owned();
        // The files get on the card without the command line, which has tests of its own.
        if let Some(path) = line.strip_prefix("storage write_chunk /ext/") {
            let (content, _) = dialog.next().expect("the content");
            bench.put(path.split(' ').next().expect("a path"), &unquote(content));
            continue;
        }
        if line.starts_with("storage ") {
            continue;
        }
        bench.send(&sent);
        hears_a_remote(&mut bench, &line);
        bench.wait(1_000);
        for (_, _, old, new) in WE_CHOSE.iter().filter(|choice| (choice.0, choice.1) == (case.name(), &line)) {
            there = there.replace(old, new);
        }
        let seen = bench.says();
        if seen != there {
            let (there, seen) = (quote(there.as_bytes()), quote(seen.as_bytes()));
            differ.push(format!("{}: {line}\n  there {there}\n  here  {seen}", case.name()));
        }
    }
    let there: Vec<_> = case.all("did").map(str::to_owned).collect();
    let here = what_went_out(&bench);
    if here != there {
        differ.push(format!("{}\n  there {there:?}\n  here  {here:?}", case.name()));
    }
}

#[test]
fn a_terminal_sees_what_it_saw_there() {
    let mut differ = Vec::new();
    let cases = oxiflipper_golden::open("console/areas").into_cases();
    for name in CASES {
        let case = cases.iter().find(|case| case.name().rsplit(": ").next() == Some(name)).expect("it was recorded");
        play(case, &mut differ);
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}
