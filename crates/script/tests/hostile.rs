// SPDX-License-Identifier: GPL-3.0-only

//! Scripts that nobody should write, and memory that is too small. Whatever comes, the engine answers, and what it answers
//! is right or an error.

extern crate alloc;

mod shell;

use oxiflipper_script::{Event, Failure, Fault, Function, PAGE, Reading, Script, Text, Value};
use proptest::prelude::*;
use shell::{Outcome, Shell, cases};

fn run(source: &str, memory: usize) -> Outcome {
    shell::run(cases::FILE, source.as_bytes(), &mut vec![0; memory], &cases::file)
}

/// The same as TypeScript. Nobody asks what it does.
fn run_typed(source: &str, memory: usize) {
    shell::run("s.ts", source.as_bytes(), &mut vec![0; memory], &cases::file);
}

/// The end of a script that needs more memory than there is.
fn is_out_of_memory(outcome: &Outcome) -> bool {
    outcome.end.ends_with("out of memory")
}

#[test]
fn too_little_memory_never_changes_what_a_script_does() {
    for topic in cases::TOPICS {
        for case in cases::read(topic) {
            let whole = cases::run_ours(&case.source);
            // Each size has the collector at work in other places.
            for size in (256..2048).step_by(52).chain((2048..8192).step_by(516)) {
                let small = run(&case.source, size);
                if is_out_of_memory(&small) {
                    assert!(whole.printed.starts_with(&small.printed), "{topic} {} in {size} bytes", case.name);
                } else {
                    assert_eq!(small, whole, "{topic} {} in {size} bytes:\n{}", case.name, case.source);
                }
            }
        }
    }
}

#[test]
fn deep_nesting_ends_with_an_error_or_a_value() {
    for depth in [10, 200, 5000, 100_000] {
        for (open, inside, close) in [
            ("(", "1", ")"),
            ("[", "1", "]"),
            ("{a: ", "1", "}"),
            ("!", "1", ""),
            ("-", "1", ""),
            ("typeof ", "1", ""),
            ("function() { return ", "1", "; }"),
            ("a(", "1", ")"),
            ("a[", "1", "]"),
            ("1 ? ", "1", " : 2"),
            ("1 + (", "1", ")"),
            ("a = ", "1", ""),
        ] {
            let source = format!("let a = {}{inside}{};", open.repeat(depth), close.repeat(depth));
            let outcome = run(&source, 32 * 1024);
            assert!(outcome.trace.len() <= 1, "{open} {depth} times: {}", outcome.end);
        }
        for (open, close) in
            [("{", "}"), ("if (1) {", "}"), ("while (0) {", "}"), ("for (let i in a) {", "}"), ("if (0) ", ";")]
        {
            let source = format!("let a = {{}}; {}{} print('end');", open.repeat(depth), close.repeat(depth));
            let outcome = run(&source, 32 * 1024);
            assert_eq!(outcome.trace.is_empty(), outcome.printed == "end \n", "{open} {depth} times: {}", outcome.end);
        }
    }
}

#[test]
fn what_is_too_large_ends_with_an_error() {
    let long = "x".repeat(70_000);
    for source in [
        format!("let {long} = 1; print({long});"),
        format!("let a = '{long}';"),
        format!("let a = {};", "9".repeat(70_000)),
        format!("let a = [{}];", "1,".repeat(70_000)),
        format!("let a = {{{}}};", "a: 1,".repeat(70_000)),
        format!("print({});", "1,".repeat(70_000)),
        format!("function f({}b) {{ }} f();", "a,".repeat(300)),
        "print('hello');\n".repeat(10_000),
        "let a = 'aaaaaaaa'; while (true) { a += a; }".to_owned(),
        "let a = []; while (true) { a.push(a.length); }".to_owned(),
        "let a = {}; let i = 0; while (true) { a['k' + i.toString()] = i++; }".to_owned(),
        "let a = null; while (true) { a = {a: a}; }".to_owned(),
        "let a = []; let i = 0; while (true) { a.splice(0, 0, i++, i++, i++); }".to_owned(),
        "ArrayBuffer(4294967295);".to_owned(),
        "ArrayBuffer(1e300);".to_owned(),
        "let a = []; a[4294967295] = 1;".to_owned(),
        "let a = []; a.length = 1e9;".to_owned(),
        "let f = function() { f(); }; f();".to_owned(),
        "let f = function() { f.apply(null, [1, 2, 3]); }; f();".to_owned(),
        "let a = []; a.length = 20000; let f = function() { }; f.apply(null, a);".to_owned(),
    ] {
        let is_long = source.len() > 1000;
        let outcome = run(&source, if is_long { 256 * 1024 } else { 48 * 1024 });
        let start: String = source.chars().take(60).collect();
        assert!(!outcome.end.is_empty() && outcome.end != "(too long)", "{start}: {}", outcome.end);
    }
}

#[test]
fn every_break_of_a_long_loop_leaves_it() {
    for taken in [0, 254, 255, 256, 599] {
        let breaks: String = (0..600).map(|index| format!("if ({index} === {taken}) break;")).collect();
        let outcome = run(&format!("while (true) {{ {breaks} }} print('end');"), 32 * 1024);
        assert_eq!(outcome.printed, "end \n", "{taken}: {}", outcome.end);
    }
}

/// How many runs a script takes to its end, and how many times the host had to go on with its file.
fn turns(source: &str) -> (usize, usize) {
    let mut memory = vec![0; 128 * 1024];
    let mut script = Script::<Shell>::new(&mut memory).expect("there is memory");
    let mut scratch = vec![0; shell::SCRATCH];
    let mut reader = script.open(b"long.js", &mut scratch, None).expect("there is memory");
    let reading = || shell::read(&mut script, &mut reader, source.as_bytes(), 97, PAGE);
    let reads = std::iter::repeat_with(reading).take_while(|reading| *reading != Reading::Done).count();
    script.start(reader);
    let runs = std::iter::from_fn(|| match script.run(97) {
        Event::Paused => Some(()),
        Event::Returned(_) => None,
        event => panic!("{event:?}: {source:.200}"),
    })
    .count();
    (reads, runs)
}

/// A step that goes over a long text or many objects takes as long as many steps, and so it has to count as many. Without
/// that a loop of such steps keeps the device busy for seconds in a single run.
#[test]
fn what_takes_long_uses_up_a_run() {
    const TIMES: usize = 50;
    let list = "let a = []; a.length = 4000; let f = function() { };";
    let texts = "let t = 'ab'; while (t.length < 16000) { t += t; } let u = 'a' + t.slice(1);";
    for (first, long) in [
        (list, "f.apply(null, a)"),
        (list, "let b = []; b.push.apply(b, a)"),
        (list, "a.splice(0, 1, 5)"),
        (list, "a.splice(0, 4000); a.length = 4000"),
        (list, "Uint8Array(a)"),
        (list, "for (let key in a) { }"),
        (list, "gc()"),
        ("let a = {}; for (let i = 0; i < 1000; i++) { a = Object.create(a); }", "a.nobody"),
        ("let a = {}; for (let i = 0; i < 1000; i++) { a = Object.create(a); }", "({}).__p = a"),
        ("let a = {}; for (let i = 0; i < 2000; i++) { a[i] = i; }", "a.nobody"),
        (
            "let p = print.apply; let a = [print, [1]]; a = [isNaN, a]; for (let i = 0; i < 200; i++) { a = [p, a]; }",
            "p.apply(p, a)",
        ),
        (texts, "t === u"),
        (texts, "t + u"),
        (texts, "t.slice(1)"),
        (texts, "t.toUpperCase()"),
        (texts, "t.indexOf('c')"),
        ("let zeros = '0'; while (zeros.length < 16000) { zeros += zeros; }", "parseInt(zeros)"),
        ("", "ArrayBuffer(50000)"),
        ("let o = {};", "o[1.2345e300]; (1.2345e300).toString()"),
    ] {
        let around = |inside: &str| turns(&format!("{first} for (let i = 0; i < {TIMES}; i++) {{ {inside}; }}")).1;
        let runs = around(long) - around("");
        assert!(runs > TIMES / 2, "{first} {long}, {TIMES} times: {runs} runs");
    }
    let names = |of: fn(usize) -> usize| -> String { (0..4000).map(|index| format!("n{:04};", of(index))).collect() };
    let file = |of| turns(&format!("if (0) {{ {} }}", names(of))).0;
    assert!(file(|index| index) > 3 * file(|_| 1), "a name is looked for among all the others");
}

/// The host of these tests has no memory of a fixed size, and a random script finds that out.
#[test]
fn a_script_cannot_print_without_an_end() {
    for source in [
        "let a = []; for (let i = 0; i < 100; i++) { a.push(a); } show(a);",
        "let a = []; for (let i = 0; i < 100; i++) { a.push(a); } a;",
        "let text = 'a'; while (text.length < 16000) { text += text; } while (true) { print(text); }",
    ] {
        assert_eq!(run(source, 48 * 1024).end, "(too long)", "{source}");
    }
}

#[test]
fn numbers_at_their_limits_are_no_trouble() {
    let limits = [
        "0",
        "1",
        "(-1)",
        "2147483647",
        "2147483648",
        "(-2147483648)",
        "4294967295",
        "4294967296",
        "1073741823",
        "1073741824",
        "(-1073741824)",
        "(-1073741825)",
        "9223372036854775807",
        "(-9223372036854775808)",
        "1e300",
        "(-1e300)",
        "5e-324",
        "NaN",
        "(1e300 * 1e300)",
        "65535",
        "65536",
        "0.5",
    ];
    for one in limits {
        let mut source = format!("let a = [1, 2, 3]; let b = Uint8Array([1, 2]); let n = {one}; n++; ~{one};\n");
        for other in limits {
            for operation in ["+", "-", "*", "/", "%", "<<", ">>", ">>>", "&", "|", "^", "<", "===", "&&"] {
                source += &format!("{one} {operation} {other};");
            }
            source +=
                &format!("'abc'.slice({one}, {other}); b.buffer.slice({one}, {other}); a.splice({one}, {other});\n");
        }
        source += &format!("show(({one}).toString(), a[{one}], b[{one}], 'abc'.at({one})); print({one}, 'end');");
        let outcome = run(&source, 128 * 1024);
        assert!(outcome.printed.ends_with(" end \n"), "{one}: {outcome:?}");
        for call in ["chr", "Uint8Array", "ArrayBuffer", "isNaN", "a.push", "(5).toString", "'abc'.indexOf", "parseInt"]
        {
            run(&format!("let a = [1]; {call}({one}); parseInt('zz', {one});"), 4096);
        }
        for change in ["a.length = N", "a[N] = 1", "b[N] = N", "b[0] = N"] {
            run(&format!("let a = [1]; let b = Uint8Array(2); {};", change.replace('N', one)), 4096);
        }
    }
}

#[test]
fn an_object_can_reach_itself() {
    let outcome = run(
        "let kept = {name: 'kept'}; kept.me = kept; kept.list = [kept, [kept]];
         for (let i = 0; i < 2000; i++) { let a = {}; let b = [a]; a.b = b; a.a = a; }
         print(kept.me.list[1][0].name);",
        2048,
    );
    assert_eq!(outcome.printed, "kept \n");
    let outcome = run("let a = {}; let b = Object.create(a); a.__p = b; print(a.nobody);", 4096);
    assert!(outcome.trace.len() == 1 || outcome.printed == "undefined \n", "{outcome:?}");
}

#[test]
fn a_loop_without_an_end_can_be_left_at_any_time() {
    for source in [
        "while (true) { }",
        "for (;;) { }",
        "let f = function() { return 1; }; while (f()) { f.apply(null, []); }",
        "let p = print.apply; let a = [p]; a.push(a); p.apply(p, a);",
    ] {
        let mut memory = vec![0; 2048];
        let mut script = Script::<Shell>::new(&mut memory).expect("there is memory");
        shell::start(&mut script, "loop.js", source.as_bytes(), None, 97).expect("there is memory");
        for _ in 0..10_000 {
            assert_eq!(script.run(10), Event::Paused, "{source}");
        }
        // Whoever has the memory can use it for the next script.
        assert_eq!(shell::run("next.js", b"print(1);", &mut memory, &cases::file).printed, "1 \n");
    }
}

#[test]
fn a_script_that_failed_stays_that_way() {
    let mut memory = vec![0; 2048];
    let mut script = Script::<Shell>::new(&mut memory).expect("there is memory");
    shell::start(&mut script, "a.js", b"let a = 1;\nzork;\nprint(a);", None, 97).expect("there is memory");
    assert_eq!(script.run(100), Event::Failed(Failure::Script(Fault::NotDefined)));
    assert_eq!(script.run(100), Event::Idle);
    assert_eq!((script.subject(), script.place(0).map(|place| place.line)), (&b"zork"[..], Some(2)));
}

/// What was thrown away leaves its memory whole, also when it was a great many small things.
#[test]
fn garbage_takes_no_memory_from_what_comes_later() {
    for garbage in [
        "x = x + 1",
        "x = 'abc'.slice(0, 2)",
        "x = {}",
        "x = [i]",
        "x = function() { return i; }",
        "x = Uint8Array(100)",
    ] {
        for times in [0, 20_000] {
            let source = format!(
                "let x = 0.5; for (let i = 0; i < {times}; i++) {{ {garbage}; }} print(ArrayBuffer(47000).byteLength);"
            );
            assert_eq!(run(&source, 48 * 1024).printed, "47000 \n", "{garbage}, {times} times");
        }
    }
}

/// mJS counts it with 8 bits, and never ends with more than 255.
#[test]
fn a_typed_array_takes_a_list_of_any_length() {
    let source =
        "let a = []; for (let i = 0; i < 300; i++) { a.push(i); } let v = Uint16Array(a); print(v.length, v[299]);";
    assert_eq!(run(source, 48 * 1024).printed, "300 299 \n");
}

/// A radio or a timer can want something of a script that is in the middle of a loop.
#[test]
fn what_the_host_makes_lives_until_the_next_run() {
    let source = "let join = function(a, b) { return a + b; }; let i = 0.5;
        while (true) { i = i + 1; let text = 'at ' + i.toString(); if (text !== 'at ' + i.toString()) { die(text); } }";
    let mut calls = 0;
    for size in (700..3000).step_by(28) {
        let mut memory = vec![0; size];
        let mut script = Script::<Shell>::new(&mut memory).expect("there is memory");
        shell::start(&mut script, "loop.js", source.as_bytes(), None, 97).expect("there is memory");
        for _ in 0..100 {
            assert_eq!(script.run(61), Event::Paused, "in {size} bytes");
            let (first, second) = (script.new_text(b"first text here, "), script.new_text(b"second text is here"));
            let (number, list) = (script.new_number(0.25), script.new_list());
            let (Ok(first), Ok(second), Ok(number), Ok(list)) = (first, second, number, list) else { continue };
            if script.append(list, number).and_then(|()| script.append(list, second)).is_err() {
                continue;
            }
            let read = |value| script.read_as(value).map(|text| script.text(text).to_vec()).unwrap_or_default();
            assert_eq!((&*read(first), &*read(second)), (&b"first text here, "[..], &b"second text is here"[..]));
            assert_eq!(script.element(list, 0), number);
            assert_eq!(script.read_as(number), Some(0.25));
            let global = script.global();
            let Ok(join) = script.field::<Function>(global, "join") else { continue };
            script.call(join, Value::UNDEFINED, &[first, second]);
            let end = std::iter::repeat_with(|| script.run(5)).find(|event| *event != Event::Paused);
            match end {
                Some(Event::Returned(whole)) => {
                    let whole: Text = script.read_as(whole).expect("it is a text");
                    assert_eq!(script.text(whole), b"first text here, second text is here");
                    calls += 1;
                }
                end => {
                    assert_eq!(end, Some(Event::Failed(Failure::Script(Fault::Memory))));
                    break;
                }
            }
        }
    }
    assert!(calls > 5000, "{calls}");
}

/// A file is read in turns, and a timer can want its function between two of them.
#[test]
fn a_function_can_be_called_while_a_file_is_read() {
    let mut memory = vec![0; 4096];
    let mut script = Script::<Shell>::new(&mut memory).expect("there is memory");
    let until_it_returns = |script: &mut Script<Shell>| {
        let end = std::iter::repeat_with(|| script.run(50)).find(|event| *event != Event::Paused);
        let Some(Event::Returned(value)) = end else { panic!("{end:?}") };
        script.read_as::<f64>(value)
    };
    let timer = b"let count = 0; let tick = function() { gc(); return ++count; };";
    shell::start(&mut script, "timer.js", timer, None, 97).expect("there is memory");
    until_it_returns(&mut script);
    let global = script.global();
    let tick = script.field::<Function>(global, "tick").expect("it is there");
    let source = b"let add = function(a, b) { return a + b; }; let list = [1, 2, 3]; add(list[2], count * 1000);";
    let mut scratch = vec![0; shell::SCRATCH];
    let mut reader = script.open(b"next.js", &mut scratch, None).expect("there is memory");
    let mut turns = 0.0;
    while shell::read(&mut script, &mut reader, source, 1, 1) != Reading::Done {
        script.call(tick, Value::UNDEFINED, &[]);
        turns += 1.0;
        assert_eq!(until_it_returns(&mut script), Some(turns));
    }
    script.start(reader);
    assert_eq!(until_it_returns(&mut script), Some(turns * 1000.0 + 3.0));
}

/// The words that scripts are made of, in no order.
fn soup() -> impl Strategy<Value = String> {
    let words = [
        "let",
        "a",
        "b",
        "f",
        "=",
        "==",
        "===",
        "+",
        "++",
        "--",
        "+=",
        "-",
        "*",
        "/",
        "%",
        "(",
        ")",
        "[",
        "]",
        "{",
        "}",
        ";",
        ",",
        ".",
        ":",
        "?",
        "!",
        "~",
        "&&",
        "||",
        "<",
        "<<",
        ">>>",
        "1",
        "0x",
        "1.5",
        "\"x\"",
        "'",
        "\\",
        "\n",
        "function",
        "return",
        "if",
        "else",
        "while",
        "for",
        "in",
        "of",
        "break",
        "continue",
        "this",
        "typeof",
        "void",
        "null",
        "true",
        "undefined",
        "load",
        "\"three.js\"",
        "\"bad.js\"",
        "print",
        "show",
        "Object",
        "create",
        "__p",
        "length",
        "splice",
        "slice",
        "apply",
        "Uint8Array",
        "buffer",
        "die",
        "gc",
        "chr",
        "toString",
        "//",
        "/*",
        "*/",
        "é",
        "\0",
        "new",
        "var",
        "class",
        "extends",
        "super",
        "static",
        "get",
        "set",
        "#x",
        "constructor",
        "=>",
        "...",
        "?.",
        "??",
        "??=",
        "**",
        "async",
        "await",
        "yield",
        "`",
        "${",
        "import",
        "export",
        "default",
        "from",
        "as",
        "try",
        "catch",
        "finally",
        "throw",
        "switch",
        "case",
        "delete",
        "instanceof",
        "enum",
        "namespace",
        "type",
        "interface",
        "declare",
        "public",
        "readonly",
        "satisfies",
        "abstract",
        "\"use strict\"",
    ];
    proptest::collection::vec(proptest::sample::select(words.to_vec()), 0..60).prop_map(|words| words.join(" "))
}

/// A script that works, with a piece of it somewhere else.
fn broken() -> impl Strategy<Value = String> {
    let all: Vec<String> = cases::TOPICS.iter().flat_map(|topic| cases::read(topic)).map(|case| case.source).collect();
    let place = any::<prop::sample::Index>;
    (proptest::sample::select(all.clone()), proptest::sample::select(all), place(), place(), place(), place()).prop_map(
        |(one, other, from, to, start, end)| {
            let (one, other): (Vec<char>, Vec<char>) = (one.chars().collect(), other.chars().collect());
            let (from, to) = (from.index(one.len()), to.index(one.len()));
            let (start, end) = (start.index(other.len()), end.index(other.len()));
            one[..from].iter().chain(&other[start.min(end)..start.max(end)]).chain(&one[to..]).collect()
        },
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4000))]

    #[test]
    fn words_in_any_order_are_answered(source in soup(), memory in 0usize..6000) {
        run(&source, memory);
        run_typed(&source, memory);
    }

    #[test]
    fn a_broken_script_is_answered(source in broken(), memory in 200usize..6000) {
        run(&source, memory);
        run_typed(&source, memory);
    }

    #[test]
    fn any_bytes_are_answered(source in proptest::collection::vec(any::<u8>(), 0..200)) {
        shell::run(cases::FILE, &source, &mut vec![0; 4096], &cases::file);
    }
}
