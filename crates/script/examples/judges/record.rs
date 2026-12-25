// SPDX-License-Identifier: GPL-3.0-only

//! Runs our scripts on the judges, and writes down what they do.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Output};

use oxiflipper_golden::{Golden, quote};

use crate::shell::cases::{self, Case};
use crate::shell::judged::{self, AS_NODE, FIXTURES, PROGRAMS, TOPICS, TYPES};

const NODE: &str = "What Node 24.24.0 does";
const TYPESCRIPT: &str = "What TypeScript 5.8.3 makes of";
const MADE_BY: &str = "Made by tools/script-judges. Do not edit: its README says how to record it again.";

struct Judges {
    tools: PathBuf,
    judges: PathBuf,
    /// Where a case is a file of its own.
    folder: PathBuf,
}

impl Judges {
    fn new() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("the crate has a folder");
        let judges = root.join("target/judges");
        assert!(judges.join("test262").is_dir(), "tools/script-judges/fetch.sh fetches the judges");
        let folder = judges.join("cases");
        std::fs::create_dir_all(&folder).expect("a folder can be made");
        Self { tools: root.join("tools/script-judges"), judges, folder }
    }

    /// Writes a script to a file, and gives the path.
    fn file(&self, name: &str, source: &str) -> PathBuf {
        let path = self.folder.join(name);
        std::fs::write(&path, source).expect("a file can be written");
        path
    }

    fn node(&self, script: &Path, modules: &Path) -> String {
        let mut command = Command::new("timeout");
        command.arg("20").arg(self.judges.join("node/bin/node")).arg("--import").arg(self.tools.join("node.mjs"));
        let output = command.arg(script).env("MODULES", modules).env("TZ", "UTC").output().expect("timeout is there");
        assert!(output.status.success(), "{}: {output:?}", script.display());
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn quickjs(&self, script: &Path) -> String {
        let mut command = Command::new("timeout");
        command.arg("20").arg(self.judges.join("quickjs/qjs")).args(["--std", "-m", "-I"]);
        let Output { stdout, stderr, .. } =
            command.arg(self.tools.join("prelude.js")).arg(script).env("TZ", "UTC").output().expect("timeout is there");
        let mut text = String::from_utf8_lossy(&stdout).into_owned();
        let error = String::from_utf8_lossy(&stderr).into_owned();
        if let Some(error) = error.lines().next() {
            let error = error.trim_start_matches("Possibly unhandled promise rejection: ");
            text += &format!("= {}\n", error.split(':').next().unwrap_or(error));
        }
        text
    }

    /// What TypeScript makes of a file, or what is wrong with it.
    fn typescript(&self, script: &Path) -> Result<String, String> {
        let there = |ending: &str| PathBuf::from(format!("{}.{ending}", script.display()));
        for ending in ["js", "error"] {
            let _ = std::fs::remove_file(there(ending));
        }
        let mut command = Command::new(self.judges.join("node/bin/node"));
        let status = command.arg(self.tools.join("transpile.cjs")).arg(script).status().expect("node runs");
        assert!(status.success(), "{}: {status}", script.display());
        let text = |ending: &str| std::fs::read_to_string(there(ending));
        text("js").map_err(|_| text("error").expect("transpile.cjs writes one of the two"))
    }
}

/// Records every part, or the one that is named.
pub fn all(only: &[&str]) -> ExitCode {
    let judges = Judges::new();
    let is_wanted = |part: &str| only.is_empty() || only.contains(&part);
    let mut unclear = 0;
    for topic in TOPICS {
        if is_wanted(topic) {
            unclear += modern(&judges, topic);
        }
    }
    if is_wanted(TYPES) {
        types(&judges);
    }
    if is_wanted(PROGRAMS) {
        programs(&judges);
    }
    if unclear == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// Shows what every judge does with a file.
pub fn ask(path: &str) -> ExitCode {
    let judges = Judges::new();
    let source = std::fs::read_to_string(path).expect("the file can be read");
    if path.ends_with(".ts") {
        let script = judges.file("ask.ts", &source);
        println!("TypeScript:\n{}", judges.typescript(&script).unwrap_or_else(|error| error));
        println!("Node:\n{}", judges.node(&script, &judges.folder));
    } else {
        let script = judges.file("ask.mjs", &source);
        println!("Node:\n{}QuickJS:\n{}", judges.node(&script, &judges.folder), judges.quickjs(&script));
    }
    println!("ours:\n{}", judged::Run::new(path, source.as_bytes(), 128 * 1024));
    ExitCode::SUCCESS
}

/// The two do not always agree. Then the case has to say what the standard wants, or what we do on purpose.
fn modern(judges: &Judges, topic: &str) -> usize {
    let mut golden = Golden::new(&format!(
        "{NODE} with crates/script/tests/modern/{topic}.js, and what QuickJS 2026-06-04 does where it differs.\n{MADE_BY}"
    ));
    let mut unclear = 0;
    for Case { name, source, ours } in judged::cases(&format!("modern/{topic}.js")) {
        let script = judges.file("s.mjs", &source);
        let (node, mut quickjs) = (judges.node(&script, &judges.folder), judges.quickjs(&script));
        if quickjs.ends_with("= ReferenceError\n") && !node.ends_with("= ReferenceError\n") {
            // It does not have what the script is about.
            quickjs.clone_from(&node);
        }
        if cases::trimmed(&node) != cases::trimmed(&quickjs) && ours.is_none() {
            unclear += 1;
            println!("-- {topic}: {name}\n{source}Node:\n{node}QuickJS:\n{quickjs}");
        }
        if ours.is_some_and(|ours| ours == AS_NODE || ours == cases::trimmed(&node)) && node == quickjs {
            println!("-- {topic}: {name} says what everybody does");
        }
        let mut case = oxiflipper_golden::Case::new(name);
        case.add("node", quote(node.as_bytes()));
        if node != quickjs {
            case.add("quickjs", quote(quickjs.as_bytes()));
        }
        golden.add(case);
    }
    write(&golden, &format!("modern/{topic}"));
    unclear
}

fn types(judges: &Judges) {
    let mut golden = Golden::new(&format!(
        "{TYPESCRIPT} crates/script/tests/types/table.ts, and what Node 24.24.0 does with that.\n{MADE_BY}"
    ));
    for Case { name, source, .. } in judged::cases("types/table.ts") {
        let script = judges.file("s.ts", &source);
        let mut case = oxiflipper_golden::Case::new(name);
        match judges.typescript(&script) {
            Ok(js) => {
                case.add("js", quote(js.as_bytes()));
                case.add("node", quote(judges.node(&script, &judged::folder("types/modules")).as_bytes()));
            }
            Err(error) => case.add("error", quote(error.as_bytes())),
        }
        golden.add(case);
    }
    write(&golden, TYPES);
    let mut golden = Golden::new(&format!(
        "{TYPESCRIPT} crates/script/tests/types/ts-blank-space.\n{MADE_BY}\n\
         From the tests of ts-blank-space 0.9.0, Copyright 2024 Bloomberg Finance L.P., Apache-2.0."
    ));
    for Case { name, source, .. } in judged::files(FIXTURES) {
        let js = judges.typescript(&judges.file("s.ts", &source)).unwrap_or_else(|error| panic!("{name}: {error}"));
        let mut case = oxiflipper_golden::Case::new(name);
        case.add("js", quote(js.as_bytes()));
        golden.add(case);
    }
    write(&golden, FIXTURES);
}

fn programs(judges: &Judges) {
    let mut golden =
        Golden::new(&format!("{NODE} with crates/script/tests/programs, after TypeScript 5.8.3.\n{MADE_BY}"));
    for Case { name, .. } in judged::files(PROGRAMS) {
        let script = judged::folder(PROGRAMS).join(&name);
        let mut case = oxiflipper_golden::Case::new(name);
        case.add("node", quote(judges.node(&script, &judged::folder("programs/modules")).as_bytes()));
        golden.add(case);
    }
    write(&golden, PROGRAMS);
}

fn write(golden: &Golden, name: &str) {
    let path = oxiflipper_golden::folder().join("script").join(name).with_extension("golden");
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("a folder can be made");
    std::fs::write(path, golden.to_string()).expect("a file can be written");
}
