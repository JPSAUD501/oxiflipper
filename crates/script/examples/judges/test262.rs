// SPDX-License-Identifier: GPL-3.0-only

//! Runs test262, the tests of the standard, with a list of the files that fail. The list may only get shorter. The files
//! that make no sense have one of their own: an engine that knows less refuses more of them, so that list grows first.

use std::collections::{BTreeMap, BTreeSet};
use std::panic;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use oxiflipper_script::Fault;

use crate::shell::judged::{self, Run};

const MEMORY: usize = 512 * 1024;
/// Other agents and people use the machine too.
const THREADS: usize = 2;
const PARTS: [&str; 2] = ["language", "built-ins"];
/// The list of the wrong files that are taken.
const TAKEN: &str = "taken";
const DONE: &str = "Test262:AsyncTestComplete";

/// What the engine leaves out on purpose, by the names that test262 has for it.
const FEATURES_OUT: &[&str] = &[
    "Array.fromAsync",
    "Atomics",
    "Atomics.pause",
    "Atomics.waitAsync",
    "BigInt",
    "Error.isError",
    "FinalizationRegistry",
    "Intl.DurationFormat",
    "Intl.Era-monthcode",
    "IsHTMLDDA",
    "Iterator.concat",
    "Iterator.zip",
    "Math.sumPrecise",
    "Promise.try",
    "Proxy",
    "Reflect",
    "Reflect.construct",
    "Reflect.set",
    "Reflect.setPrototypeOf",
    "RegExp.escape",
    "ShadowRealm",
    "SharedArrayBuffer",
    "Symbol.isConcatSpreadable",
    "Symbol.match",
    "Symbol.matchAll",
    "Symbol.replace",
    "Symbol.search",
    "Symbol.species",
    "Symbol.split",
    "Symbol.unscopables",
    "Temporal",
    "WeakRef",
    "arraybuffer-transfer",
    "caller",
    "cross-realm",
    "decorators",
    "explicit-resource-management",
    "hashbang",
    "host-gc-required",
    "immutable-arraybuffer",
    "import-attributes",
    "import-bytes",
    "import-defer",
    "import-text",
    "iterator-sequencing",
    "joint-iteration",
    "json-modules",
    "json-parse-with-source",
    "legacy-regexp",
    "promise-try",
    "regexp-modifiers",
    "regexp-unicode-property-escapes",
    "regexp-v-flag",
    "resizable-arraybuffer",
    "source-phase-imports",
    "source-phase-imports-module-source",
    "symbols-as-weakmap-keys",
    "tail-call-optimization",
    "uint8array-base64",
    "upsert",
];

/// Folders about what is left out, where the tests do not say so themselves.
const FOLDERS_OUT: &[&str] = &[
    "built-ins/AsyncDisposableStack",
    "built-ins/Atomics",
    "built-ins/BigInt",
    "built-ins/DisposableStack",
    "built-ins/Function/prototype/caller",
    "built-ins/Proxy",
    "built-ins/Reflect",
    "built-ins/SharedArrayBuffer",
    "built-ins/String/prototype/normalize",
    "built-ins/Temporal",
    "built-ins/eval",
    "language/directive-prologue",
    "language/eval-code",
    "language/statements/with",
];

/// Names that a script cannot use here: the code in a text, and what test262 wants from a browser.
const NAMES_OUT: [&str; 7] = ["eval(", "Function(", "Reflect.", "Proxy(", "BigInt(", "$262", "Symbol.species"];

struct Test {
    /// From `test` on, without `.js`.
    name: String,
    source: String,
    flags: Vec<String>,
    includes: Vec<String>,
    negative: Option<Negative>,
}

struct Negative {
    is_early: bool,
    kind: String,
}

pub fn main(words: &[&str]) -> ExitCode {
    let (mode, words) = match words {
        [mode @ ("record" | "why"), words @ ..] => (*mode, words),
        _ => ("check", words),
    };
    let (is_theirs, words) = match words {
        ["theirs", words @ ..] => (true, words),
        _ => (false, words),
    };
    let only = words.first().copied().unwrap_or("");
    assert!(mode != "record" || (only.is_empty() && !is_theirs), "the list is about everything, with our harness");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/judges/test262");
    assert!(root.is_dir(), "tools/script-judges/fetch.sh fetches test262");
    let harness = Harness { ours: judged::folder("test262/harness"), theirs: root.join("harness"), is_theirs };
    // A panic is a failure like any other, and the list says that there is one.
    panic::set_hook(Box::new(|_| {}));
    let mut lists: BTreeMap<&str, Vec<Test>> = BTreeMap::new();
    for part in PARTS {
        let mut tests = Vec::new();
        let left_out = collect(&root.join("test"), &root.join("test").join(part), &mut tests);
        println!("{part}: {} tests stay, and {left_out} are left out", tests.len());
        for test in tests.into_iter().filter(|test| test.name.starts_with(only)) {
            lists.entry(if test.is_wrong() { TAKEN } else { part }).or_default().push(test);
        }
    }
    let mut is_same = true;
    for (list, mut tests) in lists {
        tests.sort_by(|a, b| a.name.cmp(&b.name));
        let failing = run_all(&tests, &harness);
        println!("{list}: {} of {} pass", tests.len() - failing.len(), tests.len());
        if mode == "why" {
            failing.iter().for_each(|(name, why)| println!("{name}: {why}"));
        } else {
            is_same &= compare(list, &tests, &failing, mode == "record");
        }
    }
    if is_same { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// Shows what is not as the list says, and writes the list again if it should.
fn compare(list: &str, tests: &[Test], failing: &BTreeMap<&str, String>, is_recorded: bool) -> bool {
    let path = judged::folder("test262").join(list).with_extension("txt");
    let before = std::fs::read_to_string(&path).unwrap_or_default();
    let names = tests.iter().map(|test| test.name.as_str());
    let known: BTreeSet<&str> = names.filter(|name| before.lines().any(|line| covers(line, name))).collect();
    let mut is_same = true;
    for (name, why) in failing.iter().filter(|(name, _)| !known.contains(**name)) {
        is_same = false;
        println!("fails now: {name}: {why}");
    }
    for name in known.iter().filter(|name| !failing.contains_key(**name)) {
        is_same = false;
        println!("passes now: {name}");
    }
    if is_recorded {
        let head = format!("# {} of {} pass.\n", tests.len() - failing.len(), tests.len());
        std::fs::write(path, head + &compressed(tests, failing)).expect("a file can be written");
    }
    is_same || is_recorded
}

/// Reads the tests of a folder that stay, and counts the others.
fn collect(root: &Path, folder: &Path, tests: &mut Vec<Test>) -> usize {
    let mut left_out = 0;
    for entry in std::fs::read_dir(folder).expect("the folder is there").flatten() {
        let path = entry.path();
        if path.is_dir() {
            left_out += collect(root, &path, tests);
            continue;
        }
        let name = path.strip_prefix(root).expect("it is inside").with_extension("").to_string_lossy().into_owned();
        if path.extension().is_none_or(|extension| extension != "js") || name.contains("_FIXTURE") {
            continue;
        }
        match Test::parse(name, String::from_utf8_lossy(&std::fs::read(&path).expect("a file")).into_owned()) {
            Some(test) => tests.push(test),
            None => left_out += 1,
        }
    }
    left_out
}

impl Test {
    /// Gives nothing for a test of something that is left out.
    fn parse(name: String, source: String) -> Option<Self> {
        let (_, rest) = source.split_once("/*---").unwrap_or_default();
        let (head, code) = rest.split_once("---*/").unwrap_or(("", &source));
        let (flags, includes) = (list(head, "flags"), list(head, "includes"));
        let is_out = flags.iter().any(|flag| flag == "noStrict" || flag == "raw" || flag == "CanBlockIsFalse")
            || list(head, "features").iter().any(|feature| FEATURES_OUT.contains(&feature.as_str()))
            || FOLDERS_OUT.iter().any(|folder| name.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/')))
            || NAMES_OUT.iter().any(|word| uses(code, word))
            || includes.iter().any(|file| file == "detachArrayBuffer.js" || file == "nativeFunctionMatcher.js");
        if is_out {
            return None;
        }
        let negative = head.split_once("negative:").map(|(_, rest)| Negative {
            is_early: word(rest, "phase:").is_some_and(|phase| phase == "parse"),
            kind: word(rest, "type:").unwrap_or_default(),
        });
        Some(Self { name, source, flags, includes, negative })
    }

    fn is_wrong(&self) -> bool {
        self.negative.as_ref().is_some_and(|negative| negative.is_early)
    }

    /// Why it fails, if it does.
    fn fault(&self, harness: &Harness) -> Option<String> {
        let source = if self.is_wrong() { self.source.clone() } else { harness.before(self) };
        let run = panic::catch_unwind(|| Run::new("test.js", source.as_bytes(), MEMORY));
        let Ok(run) = run else { return Some("the engine panics".to_owned()) };
        if self.is_wrong() {
            let is_refused = matches!(run.failure, Some(Fault::Syntax | Fault::Twice | Fault::Unsupported(_)));
            return (!is_refused).then(|| "it is taken".to_owned());
        }
        let text = run.to_string();
        let end = text.lines().last().and_then(|line| line.strip_prefix("= "));
        if let Some(negative) = &self.negative {
            return (end != Some(negative.kind.as_str())).then(|| format!("{} is missing", negative.kind));
        }
        // The standard leaves a promise that failed for nobody to the host, and test262 counts on it that this is no end.
        let end = end.filter(|_| !run.has_returned || run.is_too_long);
        let failed = text.lines().find(|line| line.starts_with("FAIL"));
        let is_waiting = self.flags.iter().any(|flag| flag == "async") && !run.printed.contains(DONE);
        failed.or(end).or(is_waiting.then_some("it did not end")).map(str::to_owned)
    }
}

/// The word after a key.
fn word(head: &str, key: &str) -> Option<String> {
    Some(head.split_once(key)?.1.split_whitespace().next()?.to_owned())
}

/// A list in the notes of a test: `flags: [async, module]`, or one in each line after a dash.
fn list(head: &str, key: &str) -> Vec<String> {
    let start = format!("\n{key}:");
    let Some((_, rest)) = head.split_once(&start) else { return Vec::new() };
    let rest = rest.trim_start_matches(' ');
    let clean = |word: &str| word.trim().to_owned();
    match rest.strip_prefix('[').and_then(|rest| rest.split_once(']')) {
        Some((inside, _)) => inside.split(',').map(clean).filter(|word| !word.is_empty()).collect(),
        None => rest.lines().skip(1).map_while(|line| line.trim_start().strip_prefix("- ").map(clean)).collect(),
    }
}

/// Says if a piece of code uses a name, and not one that only ends with it.
fn uses(code: &str, name: &str) -> bool {
    code.match_indices(name).any(|(at, _)| {
        !code[..at]
            .ends_with(|before: char| before.is_alphanumeric() || before == '_' || before == '.' || before == '$')
    })
}

struct Harness {
    ours: PathBuf,
    theirs: PathBuf,
    is_theirs: bool,
}

impl Harness {
    /// The code of a test, after what it needs. The harness of test262 wants functions with fields, `try`, `new` and more
    /// before the first test runs. Ours is in the language that the engine has had from the start, one file for each thing,
    /// so a test fails only for what it needs itself.
    fn before(&self, test: &Test) -> String {
        let mut all = String::new();
        let mut add = |path: PathBuf| {
            all += &std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        };
        if self.is_theirs {
            add(self.theirs.join("assert.js"));
            add(self.theirs.join("sta.js"));
            if test.flags.iter().any(|flag| flag == "async") {
                add(self.theirs.join("doneprintHandle.js"));
            }
            test.includes.iter().for_each(|file| add(self.theirs.join(file)));
            return all + &test.source;
        }
        add(self.ours.join("assert.js"));
        for file in test.includes.iter().filter(|file| *file == "propertyHelper.js") {
            add(self.ours.join(file));
        }
        let theirs: String = test
            .includes
            .iter()
            .filter(|file| !self.ours.join(file).exists())
            .map(|file| std::fs::read_to_string(self.theirs.join(file)).expect("test262 has it"))
            .collect();
        for (name, file) in [
            ("Test262Error", "error.js"),
            ("assert.throws", "throws.js"),
            ("assert.compareArray", "compareArray.js"),
            ("$DONE", "done.js"),
        ] {
            if theirs.contains(name) || test.source.contains(name) || (name == "$DONE" && theirs.contains("asyncTest"))
            {
                add(self.ours.join(file));
            }
        }
        all += &theirs;
        all += &test.source;
        ["sameValue", "notSameValue", "throws", "compareArray"]
            .iter()
            .fold(all, |all, method| all.replace(&format!("assert.{method}("), &format!("assert_{method}(")))
    }
}

fn run_all<'t>(tests: &'t [Test], harness: &Harness) -> BTreeMap<&'t str, String> {
    let next = AtomicUsize::new(0);
    let failing = Mutex::new(BTreeMap::new());
    std::thread::scope(|scope| {
        for _ in 0..THREADS {
            scope.spawn(|| {
                while let Some(test) = tests.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Some(why) = test.fault(harness) {
                        failing.lock().expect("no other thread stops").insert(test.name.as_str(), why);
                    }
                }
            });
        }
    });
    failing.into_inner().expect("no thread stops")
}

/// A line of a list is a test, or a folder where all of them fail, with a star.
fn covers(line: &str, name: &str) -> bool {
    line.strip_suffix('*').map_or(line == name, |folder| name.starts_with(folder))
}

fn compressed(tests: &[Test], failing: &BTreeMap<&str, String>) -> String {
    let mut passing_folders = BTreeSet::new();
    for test in tests.iter().filter(|test| !failing.contains_key(test.name.as_str())) {
        passing_folders.extend(test.name.match_indices('/').map(|(at, _)| &test.name[..=at]));
    }
    let mut lines: Vec<String> = Vec::new();
    for name in failing.keys() {
        let folder =
            name.match_indices('/').map(|(at, _)| &name[..=at]).find(|folder| !passing_folders.contains(folder));
        let line = folder.map_or_else(|| (*name).to_owned(), |folder| format!("{folder}*"));
        if lines.last() != Some(&line) {
            lines.push(line);
        }
    }
    lines.iter().map(|line| format!("{line}\n")).collect()
}
