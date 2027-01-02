// SPDX-License-Identifier: GPL-3.0-only

//! Scripts that nobody should write, and memory that is too small. Whatever comes, the engine answers, and what it answers
//! is right or an error.

extern crate alloc;

mod shell;

use oxiflipper_script::{
    CallId, Classes, Event, Fault, FileDoor, Function, Loaded, PAGE, Part, Reading, Script, Text, Value, resize,
};
use proptest::prelude::*;
use shell::turns::{self, Names, Pace, Source, Steps};
use shell::{Outcome, SCRATCH, cases};

fn run(source: &str, memory: usize) -> Outcome {
    shell::run(cases::FILE, source.as_bytes(), &mut vec![0; memory], &cases::file)
}

fn source<'s>(name: &'s str, text: &'s str) -> Source<'s> {
    Source { name, bytes: text.as_bytes(), names: Names::Global, page: PAGE, scratch: SCRATCH }
}

/// A script with one file, which runs next.
fn started<'m>(memory: &'m mut [u8], classes: &'m Classes, text: &str) -> (Script<'m>, CallId) {
    let script = Script::new(memory, classes).expect("there is memory");
    turns::load(script, classes, &source("a.js", text), &mut Steps(97))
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
        for (open, close) in [
            ("try {", "} catch { }"),
            ("try { } finally {", "}"),
            ("{", "}"),
            ("if (1) {", "}"),
            ("while (0) {", "}"),
            ("for (let i in a) {", "}"),
            ("if (0) ", ";"),
        ] {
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
        "let f = function() { try { f(); } catch { f(); } finally { f(); } }; f();".to_owned(),
        format!("{}{}", "try {".repeat(5000), "} finally { }".repeat(5000)),
        format!("throw {}1;", "new ".repeat(5000)),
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

/// Counts the turns that a script takes.
#[derive(Default)]
struct Turns {
    reads: usize,
    runs: usize,
}

impl Pace for Turns {
    fn read(&mut self, file: &mut dyn FileDoor) -> Reading {
        self.reads += 1;
        file.read(97)
    }

    fn run(&mut self, script: &mut Script) -> Event {
        self.runs += 1;
        script.run(97)
    }
}

/// How many turns a file takes to its end, to be read and to run.
fn turns(text: &str) -> Turns {
    let mut memory = vec![0; 128 * 1024];
    let classes = turns::classes(&[shell::CLASSES]);
    let mut script = Script::new(&mut memory, &classes).expect("there is memory");
    for part in Part::ALL {
        script.offer(part, true);
    }
    let mut turns = Turns::default();
    let (mut script, _) = turns::load(script, &classes, &source("long.js", text), &mut turns);
    loop {
        match turns.run(&mut script) {
            Event::Paused { .. } => {}
            Event::NeedsCode(_) => classes.bring(Loaded::ALL),
            Event::NeedsRoom => script.end(Fault::Memory),
            Event::Needs(part) => turns::load_part(&mut script, part, &mut turns).expect("there is room"),
            Event::Failed(fault) => panic!("{fault:?}: {text:.200}"),
            _ => return turns,
        }
    }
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
        (list, "a.splice(0, 1); a.push(5)"),
        (list, "a.splice(0, 4000); a.length = 4000"),
        (list, "Uint8Array(a)"),
        (list, "for (let key in a) { }"),
        (list, "gc()"),
        ("let a = {}; for (let i = 0; i < 1000; i++) { a = Object.create(a); }", "a.nobody"),
        ("let a = {}; for (let i = 0; i < 2000; i++) { a[i] = i; }", "a.nobody"),
        (
            "let p = print.apply; let a = [print, [1]]; a = [isNaN, a]; for (let i = 0; i < 200; i++) { a = [p, a]; }",
            "p.apply(p, a)",
        ),
        ("let f = function(n) { if (n) { f(n - 1); } throw n; };", "try { f(400); } catch { }"),
        ("let f = function(n) { if (n) { new f(n - 1); } throw n; };", "try { new f(400); } finally { continue; }"),
        (texts, "t === u"),
        (texts, "t + u"),
        (texts, "t.slice(1)"),
        (texts, "t.toUpperCase()"),
        (texts, "t.indexOf('c')"),
        ("let zeros = '0'; while (zeros.length < 16000) { zeros += zeros; }", "parseInt(zeros)"),
        ("", "ArrayBuffer(50000)"),
        ("let o = {};", "o[1.2345e300]; (1.2345e300).toString()"),
        (
            "let s = new Set(); for (let i = 0; i < 3000; i++) { s.add(i); } for (let i = 0; i < 2999; i++) { s.delete(i); }",
            "s.forEach(isNaN)",
        ),
        (
            "let c = 'x'; while (c.length < 64) { c += c; } let s = new Set(); for (let i = 0; i < 900; i++) { s.add(c + (1000 + i).toString()); }",
            "s.has(c + '9999')",
        ),
        ("let v = new Uint8Array(20000); let w = new Uint16Array(5000);", "v.set(w)"),
        ("let v = new Uint8Array(40000);", "v.set(v)"),
        (texts, "JSON.stringify(t)"),
        (texts, "try { JSON.parse('\"' + t) } catch { }"),
        (texts, "new TextEncoder().encode(t)"),
        ("let t = ' '; while (t.length < 16000) { t += t; } t += '1';", "JSON.parse(t)"),
    ] {
        let around = |inside: &str| turns(&format!("{first} for (let i = 0; i < {TIMES}; i++) {{ {inside}; }}")).runs;
        let runs = around(long) - around("");
        assert!(runs > TIMES / 2, "{first} {long}, {TIMES} times: {runs} runs");
    }
    let names = |of: fn(usize) -> usize| -> String { (0..4000).map(|index| format!("n{:04};", of(index))).collect() };
    let file = |of| turns(&format!("if (0) {{ {} }}", names(of))).reads;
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
        "while (true) { try { throw new Error('a'); } catch { continue; } finally { [1]; } }",
        "let o = {}; o.toString = function() { return o; }; while (true) { try { '' + o; } catch { } }",
        "for (;;) { }",
        "let f = function() { return 1; }; while (f()) { f.apply(null, []); }",
        "let p = print.apply; let a = [p]; a.push(a); p.apply(p, a);",
    ] {
        let mut memory = vec![0; 2048];
        let classes = Classes::new(&[shell::CLASSES]);
        let (mut script, _) = started(&mut memory, &classes, source);
        for _ in 0..10_000 {
            let event = script.run(10);
            assert!(matches!(event, Event::Paused { .. }), "{source}: {event:?}");
        }
        // Whoever has the memory can use it for the next script.
        assert_eq!(shell::run("next.js", b"print(1);", &mut memory, &cases::file).printed, "1 \n");
    }
}

#[test]
fn a_script_that_failed_stays_that_way() {
    let mut memory = vec![0; 2048];
    let classes = Classes::new(&[shell::CLASSES]);
    let (mut script, _) = started(&mut memory, &classes, "let a = 1;\nzork;\nprint(a);");
    assert_eq!(script.run(100), Event::Failed(Fault::NotDefined));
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

/// Runs a script up to where it does not pause.
fn until_it_stops(script: &mut Script, steps: u32) -> Event {
    let events = std::iter::repeat_with(|| script.run(steps));
    events.take(1_000_000).find(|event| !matches!(event, Event::Paused { .. })).expect("it stops")
}

/// A radio or a timer can want something of a script that has just been looking for memory.
#[test]
fn what_the_host_makes_lives_until_the_script_runs() {
    let text = "let join = function(a, b) { return a + b; }; let i = 0.5; let done = false;
        while (true) { i = i + 1; let text = 'at ' + i.toString(); if (text !== 'at ' + i.toString()) { die(text); }
        delay(1); }";
    let mut calls = 0;
    for size in (1000..3400).step_by(28) {
        let mut memory = vec![0; size];
        let classes = Classes::new(&[shell::CLASSES]);
        let (mut script, _) = started(&mut memory, &classes, text);
        for _ in 0..100 {
            let event = until_it_stops(&mut script, 61);
            let Event::Call(delay, ..) = event else {
                assert!(matches!(event, Event::NeedsRoom | Event::Failed(Fault::Memory)), "{event:?} in {size} bytes");
                break;
            };
            if turns::make_room(&mut script, &mut Steps(3), 64, 4).is_err() {
                break;
            }
            let values = script.values().expect("it is at rest");
            let first = values.new_text(b"first text here, ").expect("there is room");
            let second = values.new_text(b"second text is here").expect("there is room");
            let (number, list) = (values.new_number(0.25).expect("room"), values.new_list().expect("room"));
            values.append(list, number).and_then(|()| values.append(list, second)).expect("there is room");
            // Another collection, with these four in the hands of the host.
            script.park(delay);
            script.collect();
            while script.values().is_none() {
                script.run(1);
            }
            let values = script.values().expect("it is at rest");
            let read = |value| values.read_as(value).map(|text| values.text(text).to_vec()).unwrap_or_default();
            assert_eq!((&*read(first), &*read(second)), (&b"first text here, "[..], &b"second text is here"[..]));
            assert_eq!((values.element(list, 0), values.number(number)), (number, Some(0.25)));
            let global = values.global();
            let join = values.field::<Function>(global, "join").expect("it is there");
            let join = script.call(join, Value::UNDEFINED, &[first, second]).expect("there is room");
            match until_it_stops(&mut script, 5) {
                Event::Returned(call, whole) => {
                    assert_eq!(call, join);
                    let values = script.values().expect("it is at rest");
                    let whole: Text = values.read_as(whole).expect("it is a text");
                    assert_eq!(values.text(whole), b"first text here, second text is here");
                    assert!(script.answer(delay, Value::UNDEFINED));
                    calls += 1;
                }
                event => {
                    assert_eq!(event, Event::Failed(Fault::Memory));
                    break;
                }
            }
        }
    }
    assert!(calls > 5000, "{calls}");
}

/// Two timers ring while the script is busy. Each has its turn when nothing of the script runs any more, in the order in
/// which they rang.
#[test]
fn a_call_waits_until_no_code_runs() {
    let mut memory = vec![0; 4096];
    let classes = Classes::new(&[shell::CLASSES]);
    let text = "let seen = 0; let tick = function(by) { seen = seen * 10 + by; return seen; };
        delay(1); let before = seen; for (let i = 0; i < 500; i++) { [i]; } delay(2); before;";
    let (mut script, file) = started(&mut memory, &classes, text);
    let Event::Call(first, ..) = until_it_stops(&mut script, 9) else { panic!("it waits") };
    let values = script.values().expect("it is at rest");
    let global = values.global();
    let tick = values.field::<Function>(global, "tick").expect("it is there");
    let tick = values.keep(tick.into()).expect("there is room");
    assert!(script.answer(first, Value::UNDEFINED));
    assert!(!script.answer(first, Value::UNDEFINED), "it has its answer");
    let mut calls = Vec::new();
    let end = loop {
        match script.run(9) {
            Event::Paused { at_rest: true } if calls.len() < 2 => {
                let values = script.values().expect("it is at rest");
                let tick = values.read_as(values.kept(&tick)).expect("it is a function");
                let by = values.new_number(calls.len() as f64 + 1.0).expect("there is room");
                calls.push(script.call(tick, Value::UNDEFINED, &[by]).expect("there is room"));
            }
            Event::Paused { .. } => {}
            event => break event,
        }
    };
    let returned = |script: &mut Script| match until_it_stops(script, 9) {
        Event::Returned(call, value) => (call, script.values().and_then(|values| values.number(value))),
        event => panic!("{event:?} and no value"),
    };
    let Event::Call(second, ..) = end else { panic!("{end:?} and not the second wait") };
    assert_eq!(script.run(9), Event::Idle, "only a parked script can be called");
    assert!(script.park(second));
    for (call, seen) in calls.into_iter().zip([1.0, 12.0]) {
        assert_eq!(returned(&mut script), (call, Some(seen)));
    }
    assert!(script.answer(second, Value::UNDEFINED));
    assert_eq!(returned(&mut script), (file, Some(0.0)));
}

/// What the library does and what only it can call, with the collector at work in other places for each size.
#[test]
fn too_little_memory_never_changes_what_the_library_does() {
    for topic in ["library", "objects", "ours"] {
        for case in shell::judged::cases(&format!("modern/{topic}.js")) {
            let whole = run(&case.source, 256 * 1024);
            for size in (3000..40_000).step_by(1012) {
                let small = run(&case.source, size);
                if is_out_of_memory(&small) {
                    assert!(whole.printed.starts_with(&small.printed), "{topic} {} in {size} bytes", case.name);
                } else {
                    assert_eq!(small, whole, "{topic} {} in {size} bytes", case.name);
                }
            }
        }
    }
}

/// Each of these takes many turns, and is cut wherever a turn ends. The collector is at work in between.
#[test]
fn what_is_cut_in_parts_comes_to_the_same() {
    let before =
        "let a = []; for (let i = 0; i < 3000; i++) { a.push(i); } let t = 'ab'; while (t.length < 8000) { t += t; }";
    for (source, printed) in [
        (
            "let b = a.splice(10, 700, 'x', 'y'); print(b.length, b[0], b[699], a.length, a[9], a[10], a[11], a[12], a[2301]);",
            "700 10 709 2302 9 x y 710 2999",
        ),
        ("a.splice(1, 0, 'x', 'y', 'z'); print(a.length, a[0], a[3], a[4], a[3002]);", "3003 0 z 1 2999"),
        ("let b = ['b']; b.push.apply(b, a); print(b.length, b[0], b[1], b[3000]);", "3001 b 0 2999"),
        ("let f = function(a, b) { return arguments.length + b; }; print(f.apply(null, a));", "3001"),
        ("a.length = 5; a.length = 2000; print(a.length, a[4], a[5], a[1999]);", "2000 4 undefined undefined"),
        (
            "let v = Uint16Array(a); let w = Uint8Array(v.buffer.slice(5000, 5002)); print(v[2999], w[0], w[1]);",
            "2999 196 9",
        ),
        ("let sum = 0; for (let key in a) { sum += a[key]; } print(sum);", "4498500"),
        (
            "let f = function(n) { if (n === 0) { throw 'deep'; } try { [f(n - 1)]; } finally { a.pop; f.n = n; } };
             try { f(200); } catch (error) { print(error, f.n, a.length); }",
            "deep 200 3000",
        ),
        (
            "let o = {toString: function() { a.splice(0, 1); return t + t; }}; print((o + o).length, (t + o).length, a.length);",
            "32768 24576 2997",
        ),
        (
            "let o = {}; for (let i = 0; i < 900; i++) { o['k' + a[i].toString()] = i; } print(o.k0, o.k899, o.k900);",
            "0 899 undefined",
        ),
        (
            "let o = {deep: 'yes'}; for (let i = 0; i < 1500; i++) { o = Object.create(o); } print(o.deep, o.high);",
            "yes undefined",
        ),
        (
            "let u = t.slice(0, 8191) + 'c'; print(t < u, t === u, u.indexOf('c'), u.indexOf('bc'), t.indexOf('bc'));",
            "true false 8191 -1 -1",
        ),
        (
            "let u = t.slice(1) + 'cab'; print(u.length, u.indexOf('bcab'), u.indexOf('ac'), u.toUpperCase().slice(-6));",
            "8194 8190 -1 BABCAB",
        ),
        (
            "let u = t + t.slice(0, 5000); let o = {}; o[u] = 1; print(o[t + t.slice(0, 5000)], o[t + t.slice(1, 5001)]);",
            "1 undefined",
        ),
        (
            "let z = '0'; while (z.length < 8000) { z += z; } print(parseInt(z + '12'), parseInt(z), parseInt(z + 'ff', 16));",
            "12 0 255",
        ),
        (
            "let m = new Map(); for (let i = 0; i < 700; i++) { m.set(i, a[i]); m.set('k' + i.toString(), i); if (i % 3) m.delete(i - 1); }
             let sum = 0; m.forEach(value => { sum += value; }); print(m.size, sum, m.get(0), m.get(1), m.get(699), m.get('k699'));",
            "934 326899 undefined undefined 699 699",
        ),
        (
            "let s = new Set(a); let n = 0; let last; s.forEach(key => { n++; last = key; if (key < 400) { s.delete(key); s.delete(key + 2000); s.add(key + 3000); } });
             print(n, last, s.size, s.has(2100), s.has(3399));",
            "3000 3399 2600 false true",
        ),
        (
            "a.length = 1200; t = t.slice(0, 2000); let text = JSON.stringify([a, {t, n: [[], {}], 'é\"': 1.5}]); let all = JSON.parse(text);
             print(text.length, all[0].length, all[0][1199], all[1].t === t, all[1]['é\"'], JSON.stringify(all) === text);",
            "6924 1200 1199 true 1.5 true",
        ),
        (
            "let e = 'é😀' + t + '\\ud800'; let bytes = new TextEncoder().encode(e); let back = new TextDecoder().decode(bytes);
             print(bytes.length, bytes[8197], back.length, back.slice(0, 4) === 'é😀a', back.charCodeAt(8195), back.indexOf('b'));",
            "8201 98 8196 true 65533 4",
        ),
        (
            "let f = new Float32Array(a); let b = new Uint8Array(a); b.set(b.subarray(1000), 1); b.set(f.subarray(0, 300), 5);
             print(f[2999], f.length, b[1], b[2], b[5], b[304], b[305], b[2999]);",
            "2999 3000 232 233 0 43 24 183",
        ),
    ] {
        let source = format!("{before} {source}");
        let whole = run(&source, 96 * 1024);
        assert_eq!(whole.printed.trim_end(), printed, "{source}: {}", whole.end);
        assert_eq!(shell::run_moved(cases::FILE, source.as_bytes(), 96 * 1024, &cases::file), whole, "{source}");
    }
}

/// Whatever a script is in the middle of, it is its block, so the block can go anywhere.
#[test]
fn a_script_goes_on_at_another_address() {
    for topic in cases::TOPICS {
        for case in cases::read(topic) {
            for size in [1500, 2600, 7000] {
                let whole = run(&case.source, size);
                let moved = shell::run_moved(cases::FILE, case.source.as_bytes(), size, &cases::file);
                assert_eq!(moved, whole, "{topic} {} in {size} bytes:\n{}", case.name, case.source);
            }
        }
    }
}

/// The host takes memory away in the middle of a call, or takes it and gives it back. The script ends as it would have, or
/// without memory.
#[test]
fn a_script_goes_on_in_less_memory() {
    const SIZE: usize = 4096;
    let text = "let kept = [1.5, {name: 'x'}]; let sum = function(n) { if (n) return n + sum(n - 1); print(); return 0; };
        let first = sum(9); let more = []; for (let i = 0; i < 40; i++) more.push({i: i}); kept[1].name + first.toString() + more.length.toString()";
    let classes = Classes::new(&[shell::CLASSES]);
    let mut ends = [0; 3];
    for size in (0..SIZE).step_by(8) {
        let mut memory = vec![0; SIZE];
        let (mut script, _) = started(&mut memory, &classes, text);
        let call = loop {
            match script.run(97) {
                Event::Paused { .. } => {}
                Event::Call(call, ..) => break call,
                event => panic!("{event:?}"),
            }
        };
        let block = script.pause();
        let is_smaller = resize(block, SIZE, size);
        block[if is_smaller { size } else { SIZE }..].fill(0xff);
        // Every other one gets all of it again.
        let is_smaller = is_smaller && (size % 16 == 0 || !resize(block, size, SIZE));
        let mut end = usize::from(is_smaller);
        let has = if is_smaller { size } else { SIZE };
        block[has..].fill(0xff);
        let mut script = Script::resume(&mut block[..has], &classes).expect("the script was put down");
        script.answer(call, Value::UNDEFINED);
        loop {
            match script.run(97) {
                Event::Paused { .. } => {}
                Event::Returned(_, value) => {
                    let values = script.values().expect("it is at rest");
                    let text: Text = values.read_as(value).expect("it is a text");
                    assert_eq!(values.text(text), b"x4540", "{size}");
                    break;
                }
                // It goes on where it was when it has more again.
                Event::NeedsRoom if end == 1 => {
                    script.pause();
                    assert!(resize(block, size, SIZE), "{size}");
                    script = Script::resume(block, &classes).expect("the script was put down");
                    end = 2;
                }
                event => panic!("{event:?} in {size}"),
            }
        }
        ends[end] += 1;
    }
    assert!(ends.iter().all(|count| *count > 10), "{ends:?}");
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
        "try {",
        "} catch (a) {",
        "} catch {",
        "} finally {",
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
        "prototype",
        "stack",
        "Error",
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
