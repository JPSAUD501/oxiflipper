// SPDX-License-Identifier: GPL-3.0-only

//! Walks through the code that the reader writes, and checks what the machine counts on: wherever a step stands, there are
//! as many values on the stack and as many scopes open on every way to it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::vec::Vec;
use std::{format, fs, string::String, thread, vec};

use proptest::prelude::*;

use crate::code::{Count, FILE_NAME, Step, TEXT_HEAD};
use crate::language::{Grammar, JavaScript, Language, TypeScript};
use crate::memory::Memory;
use crate::reader::{File, PAGE, Reader, Reading};
use crate::{Classes, Device, Event, Fault, Loaded, Part, Script};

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
            Step::Call | Step::New | Step::SuperCall | Step::Join | Step::FieldsBut | Step::Gather => {
                takes += byte as usize;
            }
            Step::Reach | Step::Element | Step::Others => {
                takes += byte as usize;
                gives += byte as usize;
            }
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
            Step::And | Step::Or | Step::Nullish | Step::Defined => self.go(place, before, frame)?,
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

/// What is in the operand of a step, beside plain bytes: a name or a place in the code, and where.
fn halves(step: Step) -> &'static [(usize, bool)] {
    const NAME: &[(usize, bool)] = &[(1, true)];
    const PLACE: &[(usize, bool)] = &[(1, false)];
    match step {
        Step::Literal | Step::Global | Step::SetGlobal | Step::TypeofGlobal | Step::Declare => NAME,
        Step::Check | Step::Constant | Step::PrivateKey | Step::ClassMethod => NAME,
        Step::Get | Step::GetKeep | Step::Set | Step::Method => NAME,
        Step::Field | Step::Getter | Step::Setter => NAME,
        Step::Regex => &[(1, true), (3, true)],
        Step::Body => &[(5, true)],
        Step::Link => &[(2, false), (4, true), (6, true), (8, true)],
        Step::Module | Step::Jump | Step::JumpUnless | Step::And | Step::Or | Step::Nullish | Step::Defined => PLACE,
        Step::Optional | Step::OptionalCall | Step::NextKey | Step::Next | Step::NextResult => PLACE,
        Step::Try | Step::Aside | Step::Function | Step::Arrow | Step::Closure | Step::Tagged => PLACE,
        Step::Given => &[(2, false)],
        _ => &[],
    }
}

/// The steps of a file, without the lines and with every place as the number of the step there.
fn steps(code: &[u8]) -> Vec<String> {
    let checker = Checker { code, steps: BTreeMap::new(), left: Vec::new() };
    let mut places = Vec::new();
    let mut at = FILE_NAME as usize;
    while at < code.len() {
        let (step, next) = checker.step(at);
        places.push((at, next, step));
        at = next;
        if step == Step::End {
            break;
        }
    }
    let is_silent = |step| matches!(step, Step::Text | Step::WideText | Step::RawText | Step::Line | Step::Lines);
    let index = |place: u16| {
        let before = places.iter().filter(|other| other.0 < place as usize && !is_silent(other.2)).count();
        format!("->{before}")
    };
    let text = |name: u16| match checker.code.get(name as usize + TEXT_HEAD..) {
        Some(text) if name >= FILE_NAME => {
            let length = checker.half(name as usize + 3) as usize;
            String::from_utf8_lossy(text.get(..length).unwrap_or_default()).into_owned()
        }
        _ => format!("{name:x}"),
    };
    let mut all = Vec::new();
    for (at, next, step) in places.iter().copied().filter(|place| !is_silent(place.2)) {
        let mut operand = String::new();
        let mut here = at + 1;
        let tail: Vec<_> = match step {
            Step::Names => (at + 3..next).step_by(3).map(|at| (at, true)).collect(),
            Step::Texts => (at + 2..next).step_by(2).map(|at| (at, true)).collect(),
            _ => halves(step).iter().map(|(offset, is_name)| (at + offset, *is_name)).collect(),
        };
        for (place, is_name) in tail {
            operand += &format!("{:?}", &code[here..place]);
            let half = checker.half(place);
            operand += &if is_name { text(half) } else { index(half) };
            here = place + 2;
        }
        all.push(format!("{step:?} {operand}{:?}", &code[here..next]));
    }
    all
}

/// Reads a file with the least work at a time. It gives what the longest turn did, and whether the code is right.
fn read(name: &[u8], source: &[u8]) -> Result<(u32, Result<(), String>), String> {
    let (longest, code) = read_code(name, source)?;
    Ok((longest, Checker::check(&code)))
}

fn read_code(name: &[u8], source: &[u8]) -> Result<(u32, Vec<u8>), String> {
    match Language::of(name) {
        Language::JavaScript => read_code_as::<JavaScript>(name, source),
        Language::TypeScript => read_code_as::<TypeScript>(name, source),
    }
}

fn read_code_as<G: Grammar>(name: &[u8], source: &[u8]) -> Result<(u32, Vec<u8>), String> {
    let mut bytes = vec![0; 128 * 1024];
    let mut memory = Memory::new(&mut bytes).map_err(|_| "no room")?;
    memory.begin_whole();
    let unit = memory.add_unit(64).map_err(|_| "no room")?;
    let mut scratch = vec![0; 64 * 1024];
    let mut reader = Reader::<G>::new(&mut memory, unit, &mut scratch, name, false).map_err(|_| "no room")?;
    memory.task.end();
    let mut longest = 0;
    let mut turns = 0;
    loop {
        turns += 1;
        assert!(turns < 400 * (source.len() + 100), "it never ends:\n{}", String::from_utf8_lossy(source));
        match reader.read(&mut memory, 1) {
            Reading::Paused => {}
            Reading::Page(at) => reader.give(&source[at as usize..source.len().min(at as usize + PAGE)]),
            Reading::Done => break,
        }
        longest = longest.max(reader.work(&memory));
    }
    reader.result().map_err(|wrong| {
        let fault = wrong.fault.expect("what is wrong has a fault");
        format!("{fault:?} at line {}, near {}", wrong.line, String::from_utf8_lossy(wrong.near()))
    })?;
    let start = memory.unit_start(unit);
    Ok((longest, memory.at(start..start + reader.length()).to_vec()))
}

/// Every script of the tests, also those that others wrote.
fn scripts(folder: &Path, all: &mut Vec<(PathBuf, String)>) {
    for entry in fs::read_dir(folder).expect("the folder is there").flatten() {
        let path = entry.path();
        if path.is_dir() {
            scripts(&path, all);
        } else if path.extension().is_some_and(|extension| extension == "js" || extension == "ts") {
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
        let name = path.to_string_lossy();
        // The rest of the line is the name of the script.
        match read(name.as_bytes(), format!("//{script}").as_bytes()) {
            Ok((_, code)) => {
                taken += 1;
                assert_eq!(code, Ok(()), "{name}:\n{script}");
            }
            Err(why) => assert!(!name.contains("programs"), "{name}: {why}"),
        }
    }
    assert!(taken > 600, "{taken}");
}

/// What TypeScript has beside types gives code, and not always that of TypeScript.
const MAKES_CODE: [&str; 8] =
    ["enum", "namespace", "fields from", "make them fields", "short name", "a.ts", "require as", "a call with types"];

/// Every `.ts` file is taken or not as TypeScript does, and gives the code of what TypeScript makes of it.
#[test]
fn types_give_no_code() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/types");
    let table = fs::read_to_string(folder.join("table.ts")).expect("the table is there");
    let cases = table.split("\n//-- ").skip(1).filter_map(|case| case.split_once('\n'));
    let mut all: Vec<_> = cases.map(|(name, source)| (String::from(name), String::from(source))).collect();
    let judged = oxiflipper_golden::open("script/types");
    let fixtures = oxiflipper_golden::open("script/types/ts-blank-space");
    for case in fixtures.cases() {
        let source = fs::read_to_string(folder.join("ts-blank-space").join(case.name())).expect("the file is there");
        all.push((String::from(case.name()), source));
    }
    let mut wrong = String::new();
    for (name, source) in all {
        let mut cases = judged.cases().iter().chain(fixtures.cases());
        let Some(case) = cases.find(|case| case.name() == name) else { panic!("nobody judged {name}") };
        // There it is the standard that judges, and not TypeScript.
        let is_ours = name.contains("which TypeScript reads as");
        // What is out in every file, and a name that is there twice.
        let source = source.replace("static accessor f1;", "").replace("function foo() {}\ninterface K", "interface K");
        let ours = read_code(b"s.ts", source.as_bytes());
        let (code, js) = match (ours, case.find("js").map(|_| case.quoted("js"))) {
            (Ok((_, code)), Some(js)) => {
                (code, String::from_utf8_lossy(&js).replace("function foo() { }", "").into_bytes())
            }
            (Ok(_), None) if is_ours => continue,
            (Err(_), None) if !is_ours => continue,
            (Ok(_), None) => {
                wrong += &format!("{name}: it is taken\n");
                continue;
            }
            (Err(why), _) => {
                wrong += &format!("{name}: {why}\n");
                continue;
            }
        };
        if let Err(why) = Checker::check(&code) {
            wrong += &format!("{name}: {why}\n");
        }
        if MAKES_CODE.iter().any(|word| name.contains(word)) {
            continue;
        }
        // TypeScript says nothing when it leaves nothing of a module but that it is one.
        let mut js = js;
        if steps(&code).iter().any(|step| step.starts_with("Module")) {
            js.extend(b"\nexport {};");
        }
        let (_, theirs) = read_code(b"s.js", &js).unwrap_or_else(|why| panic!("{name}: {why}"));
        let (ours, theirs) = (steps(&code), steps(&theirs));
        if let Some(at) = (0..ours.len().max(theirs.len())).find(|&at| ours.get(at) != theirs.get(at)) {
            let near = |steps: &[String]| {
                steps
                    .get(at.saturating_sub(3)..)
                    .unwrap_or_default()
                    .iter()
                    .take(8)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("; ")
            };
            wrong += &format!("{name}, step {at}:\n    {}\n    {}\n", near(&ours), near(&theirs));
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// The same for the files of test262, if `tools/script-judges/fetch.sh` was here: every one that makes sense can be read,
/// but for what the engine leaves out.
#[test]
#[ignore = "it needs test262"]
fn test262_can_be_read() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/judges/test262/test");
    let mut all = Vec::new();
    scripts(&root.join("language"), &mut all);
    scripts(&root.join("built-ins"), &mut all);
    let (mut taken, mut wrong) = (0, String::new());
    const OUT: [&str; 7] = [
        "noStrict",
        "raw",
        "phase: parse",
        "decorators",
        "explicit-resource-management",
        "import-defer",
        "source-phase-imports",
    ];
    for (path, script) in all {
        let name = path.to_string_lossy();
        // `await` is no name in any file.
        let is_out = name.contains("_FIXTURE") || name.contains("await");
        if is_out || OUT.iter().any(|word| script.contains(word)) {
            continue;
        }
        let why = match read(b"a.js", script.as_bytes()) {
            Ok((_, Ok(()))) => {
                taken += 1;
                continue;
            }
            Ok((_, code)) => format!("{code:?}"),
            // Some have thousands of names.
            Err(why) if why.starts_with("Unsupported") || why.starts_with("TooLarge") => continue,
            Err(why) => why,
        };
        let path = path.strip_prefix(&root).expect("it is inside").display();
        wrong += &format!("{path}: {why}\n");
    }
    assert!(wrong.is_empty() && taken > 36_000, "{taken} are right, but not these:\n{wrong}");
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
        ("methods", format!("class A {{ {} }}", many(300, &|n| format!("name{n}() {{}} ")))),
        ("private names", format!("class A {{ {} }}", many(200, &|n| format!("#name{n} = {n}; ")))),
        ("elements of a pattern", format!("let [{}] = [];", many(400, &|n| format!("name{n}, ")))),
        ("fields of a pattern", format!("let {{{} ...rest}} = {{}};", many(200, &|n| format!("name{n}: [a{n}], ")))),
        ("names that go out", many(300, &|n| format!("export let name{n} = {n};\n"))),
        ("names that come in", format!("import {{ {} }} from 'a';", many(300, &|n| format!("name{n}, ")))),
        ("pieces of a text", format!("`{}`;", "${1}a".repeat(400))),
        ("types that are nested", format!("let a: {}1{};", "[".repeat(900), "]".repeat(900))),
        ("types beside each other", format!("let a: {} 1;", many(600, &|n| format!("name{n} | ")))),
        ("names that only types use", format!("import {{ {} }} from 'a';", many(300, &|n| format!("Name{n}, ")))),
        ("brackets that are no types", format!("let a = {}1{};", "f < (a, ".repeat(100), ")".repeat(100))),
        ("choices with types", format!("let a = {}1{};", "b ? (c) : d => ".repeat(150), " : 1".repeat(150))),
        ("members of an enum", format!("enum A {{ {} }}", many(300, &|n| format!("Name{n}, ")))),
        ("one enum inside another", {
            format!("{}{}", many(60, &|n| format!("namespace N{n} {{ export enum E {{ A{n} }} ")), "}".repeat(60))
        }),
        ("blocks of a namespace", many(300, &|n| format!("namespace N {{ export let a{n} = print; }}\n"))),
        ("blocks with only types", many(300, &|n| format!("namespace N {{ export type A{n} = 1; }}\n"))),
        ("fields from parameters", {
            format!("class A {{ constructor({}) {{}} }}", many(200, &|n| format!("public name{n}, ")))
        }),
    ];
    for (name, file) in files {
        // Everything but the types means the same there.
        let (longest, code) = read(b"a.ts", file.as_bytes()).unwrap_or_else(|wrong| panic!("{name}: {wrong}"));
        assert_eq!(code, Ok(()), "{name}");
        assert!(longest <= MOST_WORK, "{name}: {longest}");
    }
}

/// Reads a file into a script, which is then at rest.
fn read_in<'m>(mut script: Script<'m>, classes: &'m Classes, source: &str) -> Script<'m> {
    while !script.ready_to_read() {
        script.run(1);
    }
    let mut scratch = vec![0; 16 * 1024];
    let mut file = File::<JavaScript>::open(script.pause(), b"a.js", &mut scratch, None).expect("there is a script");
    loop {
        match file.read(1000) {
            Reading::Paused => {}
            Reading::Page(at) => file.give(&source.as_bytes()[at as usize..source.len().min(at as usize + PAGE)]),
            Reading::Done => break,
        }
    }
    Script::resume(file.close(), classes).expect("there is a script")
}

/// Runs a script one step at a time, up to its end or for so many steps. It gives what the longest one did, and the name
/// of what it ended with.
fn run(source: &str, memory: usize, steps: usize) -> (u32, Event) {
    let mut memory = vec![0; memory];
    let classes = Classes::new(&[]);
    classes.use_device(&Device { random: || 7, now: || Some(0), ahead: |_| -180 });
    let mut script = Script::new(&mut memory, &classes).expect("there is memory");
    for part in Part::ALL {
        script.offer(part, true);
    }
    script = read_in(script, &classes, source);
    script.start();
    let mut longest = 0;
    for _ in 0..steps {
        let event = script.run(1);
        longest = longest.max(script.work());
        match event {
            // What it left to be done later comes after that.
            Event::Paused { .. } | Event::Returned(..) => {}
            Event::NeedsCode(_) => classes.bring(Loaded::ALL),
            Event::NeedsRoom => script.end(Fault::Memory),
            Event::Needs(part) => {
                let code = oxiflipper_script_library::code(part.file());
                loop {
                    match script.room_for_part(code.len()) {
                        Ok(Some(place)) => break place.copy_from_slice(code),
                        Ok(None) => {}
                        Err(fault) => return (longest, Event::Failed(fault)),
                    }
                    script.run(1);
                    longest = longest.max(script.work());
                }
                script.start_part(part);
            }
            event => return (longest, event),
        }
    }
    (longest, Event::Paused { at_rest: false })
}

/// Whatever a script does, and however much memory it has, one step of the machine does not take long.
#[test]
fn a_step_of_the_machine_is_short() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/scripts/hostile.js");
    let all = format!("\n{}", fs::read_to_string(path).expect("a script is a text"));
    let next = Mutex::new(all.split("\n//--").skip(1));
    // It takes the longest by far of all that is in here, so each core takes its share.
    thread::scope(|cores| {
        for _ in 0..thread::available_parallelism().map_or(1, usize::from) {
            cores.spawn(|| {
                while let Some(script) = { next.lock().expect("no thread stopped").next() } {
                    let (name, source) = script.split_once('\n').unwrap_or_default();
                    for kilobytes in [2, 8, 48, 256] {
                        let (longest, end) = run(source, kilobytes * 1024, 2_000_000);
                        let is_right = matches!(end, Event::Paused { .. } | Event::Idle | Event::Failed(Fault::Memory));
                        assert!(is_right, "{name} in {kilobytes} KB: {end:?}");
                        assert!(longest <= MOST_WORK, "{name} in {kilobytes} KB: {longest}");
                    }
                }
            });
        }
    });
}

/// A script with a piece of another one in it. Whatever comes out, both reads see the same, and the code is right.
fn mixed() -> impl Strategy<Value = String> {
    let mut all = Vec::new();
    for folder in ["tests/types", "tests/modern"] {
        scripts(&Path::new(env!("CARGO_MANIFEST_DIR")).join(folder), &mut all);
    }
    let all: Vec<Vec<String>> = all.into_iter().map(|(_, script)| words(&script)).collect();
    let place = any::<prop::sample::Index>;
    let one = proptest::sample::select(all);
    (one.clone(), one, place(), place(), place(), place()).prop_map(|(one, other, from, to, start, end)| {
        let (from, to) = (from.index(one.len()), to.index(one.len()));
        let start = start.index(other.len());
        let end = other.len().min(start + end.index(20));
        one[..from].iter().chain(&other[start..end]).chain(&one[to..]).map(String::as_str).collect()
    })
}

/// The words, signs and spaces of a script. The line with its name is out.
fn words(script: &str) -> Vec<String> {
    let mut words = Vec::from([String::new()]);
    let mut last = ' ';
    for letter in script.split_once('\n').map_or(script, |script| script.1).chars() {
        let is_word = |letter: char| letter.is_alphanumeric() || letter == '_';
        if !is_word(letter) || !is_word(last) {
            words.push(String::new());
        }
        words.last_mut().expect("there is one").push(letter);
        last = letter;
    }
    words
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4000))]

    #[test]
    fn both_reads_see_the_same(source in mixed()) {
        for name in [&b"a.ts"[..], b"a.js"] {
            match read(name, source.as_bytes()) {
                Ok((_, code)) => prop_assert_eq!(code, Ok(())),
                Err(why) => prop_assert!(!why.starts_with("Changed"), "{}", why),
            }
        }
    }
}
