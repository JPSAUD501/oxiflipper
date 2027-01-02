// SPDX-License-Identifier: GPL-3.0-only

//! How a file is read: in pieces of any size, with little room, and with a great many names in it.

extern crate alloc;

#[allow(dead_code, reason = "the other tests need the rest")]
mod shell;

use oxiflipper_script::{Classes, Event, Fault, File, JavaScript, PAGE, Reading, Script};
use shell::{Outcome, Pieces, SCRATCH, cases};

fn run(source: &str, memory: usize) -> Outcome {
    shell::run(cases::FILE, source.as_bytes(), &mut vec![0; memory], &cases::file)
}

/// What a script prints that has to come to its end.
fn printed(source: &str) -> String {
    let outcome = run(source, 48 * 1024);
    assert!(outcome.trace.is_empty(), "{source:.80}: {}", outcome.end);
    outcome.printed
}

fn many(count: usize, one: impl Fn(usize) -> String) -> String {
    (0..count).map(one).collect()
}

#[test]
fn a_file_is_the_same_in_pieces_of_any_size() {
    let pieces = [(1, 1), (1, PAGE), (2, 3), (5, 64), (97, 7), (97, 511), (100_000, 2), (100_000, PAGE)];
    for topic in cases::TOPICS {
        for case in cases::read(topic) {
            let whole = cases::run_ours(&case.source);
            for (steps, page) in pieces {
                let mut memory = vec![0; 128 * 1024];
                let pieces = Pieces { steps, page, scratch: SCRATCH };
                let outcome = shell::run_in(cases::FILE, case.source.as_bytes(), &mut memory, &cases::file, pieces);
                assert_eq!(outcome, whole, "{topic} {} with {steps} and {page}:\n{}", case.name, case.source);
            }
        }
    }
}

#[test]
fn too_little_room_for_the_reader_is_an_error() {
    let mut ran = 0;
    for case in cases::read("momentum") {
        let whole = cases::run_ours(&case.source);
        for scratch in (0..8192).step_by(68) {
            let mut memory = vec![0; 128 * 1024];
            let pieces = Pieces { steps: 97, page: PAGE, scratch };
            let outcome = shell::run_in(cases::FILE, case.source.as_bytes(), &mut memory, &cases::file, pieces);
            if !outcome.end.ends_with("too large") {
                assert_eq!(outcome, whole, "{} with {scratch}", case.name);
                ran += 1;
            }
        }
        // Whatever Momentum brings can be read with this much.
        assert!(ran > 0, "{}", case.name);
        ran = 0;
    }
}

#[test]
fn a_file_that_changes_between_the_reads_is_not_run() {
    let read_both = |first: &str, second: &str| {
        let mut memory = vec![0; 8192];
        let classes = Classes::new(&[shell::CLASSES]);
        let mut script = Script::new(&mut memory, &classes).expect("there is memory");
        while !script.ready_to_read() {
            script.run(97);
        }
        let mut scratch = [0; 4096];
        let mut reader =
            File::<JavaScript>::open(script.pause(), b"a.js", &mut scratch, None).expect("there is a script");
        let mut file = None;
        while let reading @ (Reading::Paused | Reading::Page(_)) = reader.read(97) {
            if let Reading::Page(at) = reading {
                // It starts again at 0.
                file = if at == 0 && file.is_some() { Some(second) } else { file.or(Some(first)) };
                reader.give(&file.unwrap_or_default().as_bytes()[at as usize..]);
            }
        }
        let mut script = Script::resume(reader.close(), &classes).expect("there is a script");
        script.start();
        script.run(1000)
    };
    let changed = Event::Failed(Fault::Changed);
    assert_eq!(read_both("let a = 1; a;", "let a = 1; a; a;"), changed);
    assert_eq!(read_both("let a = 1; a;", "let b = 1; b;"), changed);
    assert_eq!(read_both("let f = (a) => a;", "let f = [a] => a;"), Event::Failed(Fault::Syntax));
    assert!(matches!(read_both("let a = 1; a;", "let a = 1; a;"), Event::Returned(..)));
}

#[test]
fn many_names_are_no_trouble() {
    let names = many(400, |n| format!("let name{n} = {n};\n"));
    let uses = many(400, |n| format!("sum += name{n};\n"));
    assert_eq!(printed(&format!("{names} let sum = 0; {uses} print(sum);")), "79800 \n");
    let inside = format!("function f() {{ {names} let sum = 0; {uses} return sum; }} print(f(), f());");
    assert_eq!(printed(&inside), "79800 79800 \n");

    let (names, sum) = (many(250, |n| format!("let name{n} = {n};")), many(250, |n| format!("+ name{n}")));
    let captured = format!("let f = () => {{ {names} return () => 0 {sum}; }}; print(f()());");
    assert_eq!(printed(&captured), "31125 \n");

    let names = many(200, |n| format!("let name{n} = {n};\n"));
    let beside = format!("{names} let sum = 0; for (let i = 0; i < 1000; i++) {{ sum += i; }} print(sum);");
    assert_eq!(printed(&beside), "499500 \n");
}

#[test]
fn many_things_inside_one_another_are_no_trouble() {
    let defaults = format!("let f = {}1{}; print(typeof f, f(5));", "(a = ".repeat(300), ") => a".repeat(300));
    assert_eq!(printed(&defaults), "function 5 \n");
    let fields = many(300, |n| format!("name{n}: {n},"));
    let source = format!("let f = () => ({{ {fields} }}); print(f().name0, f().name299);");
    assert_eq!(printed(&source), "0 299 \n");
    let rows = many(250, |n| format!("[{n}, 'row {n}', [{n}, {n}]],\n"));
    let source = format!("let table = [{rows}]; print(table.length, table[249][1], table[7][2][1]);");
    assert_eq!(printed(&source), "250 row 249 7 \n");
    let source = format!("let table = [{}]; print(table.length, table[599]);", many(600, |n| format!("{},", n * n)));
    assert_eq!(printed(&source), "600 358801 \n");
}

/// The form that Momentum's own `load_api.js` has.
#[test]
fn an_object_full_of_functions_is_no_trouble() {
    for count in [40, 120] {
        let functions = many(count, |n| format!("call{n}: function(a, b) {{ return a + b + {n} + kept; }},\n"));
        let source = format!(
            "let make = function(kept) {{ return {{ {functions} }}; }};
             let api = make(1000); print(api.call0(1, 2), api.call{}(1, 2));",
            count - 1
        );
        assert_eq!(printed(&source), format!("1003 {} \n", 1002 + count));
    }
}

/// All the lists together take 120 KB.
#[test]
fn a_function_keeps_only_the_names_that_it_uses() {
    let source = "let make = n => { let list = []; list[999] = n; let last = list[999]; return () => last; };
        let all = []; for (let i = 0; i < 30; i++) { all.push(make(i)); }
        let sum = 0; for (let i = 0; i < 30; i++) { sum += all[i](); } print(sum);";
    assert_eq!(run(source, 16 * 1024).printed, "435 \n");
}

#[test]
fn a_file_can_be_longer_than_its_code() {
    let line = "x = x + 1; // and a few words about what this line does, as people write them\n";
    let long = format!("let x = 0;\n{}print(x);", line.repeat(98 * 1024 / line.len()));
    let mut memory = vec![0; 48 * 1024];
    let pieces = Pieces { steps: 1000, page: PAGE, scratch: 4096 };
    let outcome = shell::run_in(cases::FILE, long.as_bytes(), &mut memory, &cases::file, pieces);
    assert_eq!(outcome.printed, format!("{} \n", 98 * 1024 / line.len()), "{}", outcome.end);
    let long = format!("let x = 0;\n{}", "x = x + 1;\n".repeat(98 * 1024 / 11));
    assert_eq!(run(&long, 256 * 1024).end, "too large");
}

/// Two examples that both begin with `let gui` can load each other.
#[test]
fn each_file_keeps_its_own_names() {
    let files = |name: &str| {
        let source = match name {
            "two.js" => "let name = 'two'; let get = function() { return name; }; get;",
            "asks.js" => "print(name, only); only = 'changed';",
            "writes.js" => "fixed = 2;",
            _ => return None,
        };
        Some(source.as_bytes().to_vec())
    };
    let run = |source: &str| shell::run(cases::FILE, source.as_bytes(), &mut vec![0; 8192], &files);
    let outcome = run(
        "let name = 'one'; let only = 'mine'; load('asks.js');
         let get = load('two.js'); print(name, get(), global.name); load('asks.js'); name = 'new'; print(name, get());",
    );
    assert_eq!(outcome.printed, "one mine \none two two \ntwo changed \nnew two \n", "{}", outcome.end);
    let outcome = run("const fixed = 1; load('writes.js');");
    assert_eq!(outcome.end, "failed to exec file \"writes.js\": [fixed] is constant");
    let outcome = run("let scope = {name: 'mine'}; load('asks.js', scope);");
    assert_eq!(outcome.end, "failed to exec file \"asks.js\": [only] is not defined");
}

#[test]
fn an_arrow_is_told_from_a_bracket() {
    for (source, printed) in [
        ("function f(a, g = () => a) { return g(); } print(f(4));", "4 \n"),
        ("let f = (a, b) => a - b; let a = 9; let c = (a, 5); print(f(3, 1), c, a);", "2 5 9 \n"),
        ("let a = 1; let f = (b = (a = 5, a)) => b; print(a, f(), a);", "1 5 5 \n"),
        ("let a = 1; let g = (a = 7) + a; print(g, a);", "14 7 \n"),
        ("let f = (a, g = () => a, h = (a) => a) => { a = 2; return g() + h(5); }; print(f(1));", "7 \n"),
        ("let f = a => b => c => a + b + c; print(f(1)(2)(3));", "6 \n"),
        ("let f = ((a)) + 1; let g = (() => 3)(); print(typeof g, g);", ""),
        ("let a = 2; let f = a ? (b) : c => d; let b = 3;", ""),
        ("let b = 3; let f = 0 ? (b) : (c) => c + b; print(f(1));", "4 \n"),
        ("let f = (a, (b)) => a;", ""),
        ("let f = (a, a) => a;", ""),
        ("let f = (a\n) => a, g = (a)\n=> a;", ""),
        ("let f = () => { return arguments; };", ""),
        ("let f = function() { return (() => arguments[0])(); }; print(f(8));", "8 \n"),
        ("let x = 1; let f = (a = () => x) => { let x = 2; return a() + x; }; print(f());", "3 \n"),
    ] {
        let outcome = run(source, 16 * 1024);
        assert_eq!(outcome.printed, printed, "{source}: {}", outcome.end);
    }
}
