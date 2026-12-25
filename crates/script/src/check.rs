// SPDX-License-Identifier: GPL-3.0-only

//! Walks through the code that the reader writes, and checks what the machine counts on: wherever a step stands, there are
//! as many values on the stack and as many scopes open on every way to it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::vec::Vec;
use std::{format, fs, string::String, vec};

use crate::code::{Count, FILE_NAME, Step};
use crate::memory::Memory;
use crate::reader::{File, PAGE, Reader, Reading};
use crate::{Classes, Event, Fault, Script};

/// What there is before a step: values, and scopes that were entered.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Heights {
    values: usize,
    scopes: usize,
}

const NOTHING: Heights = Heights { values: 0, scopes: 0 };

struct Checker<'c> {
    code: &'c [u8],
    /// The places where a step starts.
    steps: BTreeMap<usize, Option<Heights>>,
    /// What was not gone through yet: a place, and the names that the frame has there.
    left: Vec<(usize, (u8, u8))>,
}

impl<'c> Checker<'c> {
    fn half(&self, at: usize) -> u16 {
        self.code.get(at..at + 2).map_or(0, |half| u16::from_le_bytes([half[0], half[1]]))
    }

    fn step(&self, at: usize) -> (Step, usize) {
        let step = Step::from_byte(self.code[at]);
        (step, at + 1 + step.size() + step.tail(self.half(at + 1), self.half(at + 3)))
    }

    fn check(code: &'c [u8]) -> Result<(), String> {
        let mut checker = Self { code, steps: BTreeMap::new(), left: Vec::new() };
        let mut at = FILE_NAME as usize;
        while at < code.len() {
            checker.steps.insert(at, None);
            let (step, next) = checker.step(at);
            at = next;
            if step == Step::End {
                break;
            }
        }
        checker.go(FILE_NAME as usize, NOTHING, (0, 0))?;
        while let Some((at, frame)) = checker.left.pop() {
            checker.walk(at, frame).map_err(|wrong| format!("{:?} at {at}: {wrong}", checker.step(at).0))?;
        }
        Ok(())
    }

    /// The code goes on at a place.
    fn go(&mut self, at: usize, heights: Heights, frame: (u8, u8)) -> Result<(), String> {
        match self.steps.get_mut(&at) {
            None => return Err(format!("no step starts at {at}")),
            Some(Some(there)) if *there != heights => return Err(format!("{at} has {there:?} and {heights:?}")),
            Some(Some(_)) => {}
            Some(there) => {
                *there = Some(heights);
                self.left.push((at, frame));
            }
        }
        Ok(())
    }

    fn walk(&mut self, at: usize, frame: (u8, u8)) -> Result<(), String> {
        let Some(Some(before)) = self.steps.get(&at).copied() else { return Ok(()) };
        let (step, next) = self.step(at);
        let (byte, place) = (self.code.get(at + 1).copied().unwrap_or(0), self.half(at + 1) as usize);
        let (mut takes, mut gives) = step.heights();
        match step {
            Step::Call | Step::New | Step::SuperCall | Step::Join | Step::FieldsBut => takes += byte as usize,
            Step::Count => {
                takes += Count::from_byte(byte).below as usize;
                gives += Count::from_byte(byte).below as usize;
            }
            _ => {}
        }
        let below = before.values.checked_sub(takes).ok_or_else(|| format!("{takes} of {before:?}"))?;
        let mut after = Heights { values: below + gives, ..before };
        let mut frame = frame;
        match step {
            Step::Body => frame = (byte, self.code[at + 2]),
            Step::Enter => after.scopes += 1,
            Step::Leave => {
                after.scopes = before.scopes.checked_sub(byte as usize).ok_or("more scopes than there are")?;
            }
            Step::Renew if before.scopes == 0 => return Err("no scope".into()),
            Step::Local | Step::SetLocal | Step::Blank if byte >= frame.1 => return Err("no such name".into()),
            Step::Argument | Step::SetArgument | Step::Given if byte >= frame.0 => {
                return Err("no such parameter".into());
            }
            Step::End if before != NOTHING => return Err(format!("the file ends with {before:?}")),
            _ => {}
        }
        // Where else it can go on.
        let with = |values| Heights { values, ..before };
        match step {
            Step::Jump => return self.go(place, after, frame),
            Step::JumpUnless => self.go(place, after, frame)?,
            Step::And | Step::Or | Step::Nullish => self.go(place, before, frame)?,
            Step::Optional | Step::NextKey | Step::Next => self.go(place, before, frame)?,
            Step::OptionalCall | Step::NextResult => self.go(place, with(before.values - 1), frame)?,
            Step::Try | Step::Aside => self.go(place, with(before.values + 1), frame)?,
            Step::Given => self.go(self.half(at + 2) as usize, before, frame)?,
            Step::Function | Step::Arrow => {
                self.go(next, NOTHING, (0, 0))?;
                return self.go(place, after, frame);
            }
            Step::Closure => self.go(place, NOTHING, (0, 0))?,
            Step::End | Step::Return | Step::Throw | Step::Back | Step::Misplaced => return Ok(()),
            _ => {}
        }
        self.go(next, after, frame)
    }
}

/// Reads a file with the least work at a time. It gives what the longest turn did, and whether the code is right.
fn read(source: &[u8]) -> Option<(u32, Result<(), String>)> {
    let mut bytes = vec![0; 128 * 1024];
    let mut memory = Memory::new(&mut bytes).ok()?;
    memory.begin_whole();
    let unit = memory.add_unit(64).ok()?;
    let mut scratch = vec![0; 64 * 1024];
    let mut reader = Reader::new(&mut memory, unit, &mut scratch, b"a.js", false).ok()?;
    memory.task.end();
    let mut longest = 0;
    loop {
        match reader.read(&mut memory, 1) {
            Reading::Paused => {}
            Reading::Page(at) => reader.give(&source[at as usize..source.len().min(at as usize + PAGE)]),
            Reading::Done => break,
        }
        longest = longest.max(reader.work(&memory));
    }
    reader.result().ok()?;
    let start = memory.unit_start(unit);
    Some((longest, Checker::check(memory.at(start..start + reader.length()))))
}

/// Every script of the tests, also those that others wrote.
fn scripts(folder: &Path, all: &mut Vec<(PathBuf, String)>) {
    for entry in fs::read_dir(folder).expect("the folder is there").flatten() {
        let path = entry.path();
        if path.is_dir() {
            scripts(&path, all);
        } else if path.extension().is_some_and(|extension| extension == "js") {
            let text = fs::read_to_string(&path).expect("a script is a text");
            all.extend(text.split("\n//--").map(|script| (path.clone(), String::from(script))));
        }
    }
}

#[test]
fn every_way_to_a_step_leaves_the_same_on_the_stack() {
    let mut all = Vec::new();
    scripts(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests"), &mut all);
    let mut taken = 0;
    for (path, script) in all {
        // The rest of the line is the name of the script.
        if let Some((_, code)) = read(format!("//{script}").as_bytes()) {
            taken += 1;
            assert_eq!(code, Ok(()), "{}:\n{script}", path.display());
        }
    }
    assert!(taken > 600, "{taken}");
}

/// What [`Memory::add_work`] counts to for 100,000 instructions.
const MOST_WORK: u32 = 100_000 / 75;

/// Whatever a file has many of, no turn of the reader takes long.
#[test]
fn a_turn_of_the_reader_is_short() {
    let many = |count: usize, one: &dyn Fn(usize) -> String| (0..count).map(one).collect::<Vec<_>>().join("");
    let files = [
        ("names at the top", many(400, &|n| format!("let name{n} = {n};\n"))),
        ("functions at the top", many(400, &|n| format!("function name{n}() {{ return name{}; }}\n", 399 - n))),
        ("names in a function", format!("function f() {{ {} }}", many(400, &|n| format!("let name{n} = {n};\n")))),
        ("captured names", {
            let (names, sum) = (many(250, &|n| format!("let name{n} = {n};")), many(250, &|n| format!("+ name{n}")));
            format!("let f = () => {{ {names} return () => 0 {sum}; }};")
        }),
        ("names of nobody", many(400, &|n| format!("print(name{n});\n"))),
        ("default values", format!("let f = {}1{};", "(a = ".repeat(300), ") => a".repeat(300))),
        ("brackets", format!("let f = {}1{};", "(".repeat(900), ")".repeat(900))),
        ("operators", format!("let a = 1; {}1;", "a *= ".repeat(300))),
        ("breaks", format!("while (1) {{ {} }}", "break;".repeat(600))),
        ("fields", format!("let f = () => ({{ {} }});", many(300, &|n| format!("name{n}: {n},")))),
        ("texts", format!("let f = [{}];", many(600, &|n| format!("'text{n}',")))),
        ("if", format!("{};", "if (1) ".repeat(300))),
    ];
    for (name, file) in files {
        let (longest, code) = read(file.as_bytes()).unwrap_or_else(|| panic!("{name} can be read"));
        assert_eq!(code, Ok(()), "{name}");
        assert!(longest <= MOST_WORK, "{name}: {longest}");
    }
}

/// Runs a script one step at a time, up to its end or for so many steps. It gives what the longest one did, and the name
/// of what it ended with.
fn run(source: &str, memory: usize, steps: usize) -> (u32, Event) {
    let mut memory = vec![0; memory];
    let classes = Classes::new(&[]);
    let mut script = Script::new(&mut memory, &classes).expect("there is memory");
    while !script.ready_to_read() {
        script.run(1);
    }
    let mut scratch = vec![0; 16 * 1024];
    let mut file = File::open(script.pause(), b"a.js", &mut scratch, None).expect("there is a script");
    loop {
        match file.read(1000) {
            Reading::Paused => {}
            Reading::Page(at) => file.give(&source.as_bytes()[at as usize..source.len().min(at as usize + PAGE)]),
            Reading::Done => break,
        }
    }
    let mut script = Script::resume(file.close(), &classes).expect("there is a script");
    script.start();
    let mut longest = 0;
    for _ in 0..steps {
        let event = script.run(1);
        longest = longest.max(script.work());
        if !matches!(event, Event::Paused { .. }) {
            return (longest, event);
        }
    }
    (longest, Event::Paused { at_rest: false })
}

/// Whatever a script does, and however much memory it has, one step of the machine does not take long.
#[test]
fn a_step_of_the_machine_is_short() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/scripts/hostile.js");
    let all = format!("\n{}", fs::read_to_string(path).expect("a script is a text"));
    for script in all.split("\n//--").skip(1) {
        let (name, source) = script.split_once('\n').unwrap_or_default();
        for kilobytes in [2, 8, 48, 256] {
            let (longest, end) = run(source, kilobytes * 1024, 2_000_000);
            let is_right = matches!(end, Event::Paused { .. } | Event::Returned(..) | Event::Failed(Fault::Memory));
            assert!(is_right, "{name} in {kilobytes} KB: {end:?}");
            assert!(longest <= MOST_WORK, "{name} in {kilobytes} KB: {longest}");
        }
    }
}
