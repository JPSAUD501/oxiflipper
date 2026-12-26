// SPDX-License-Identifier: GPL-3.0-only

//! The scripts in `tests/scripts`, and what mJS did with them.

use std::path::{Path, PathBuf};

use super::turns::Steps;
use super::world::{self, Session};
use super::{Outcome, run};

pub const TOPICS: &[&str] = &[
    "basics",
    "builtins",
    "differences",
    "functions",
    "kinds",
    "lines",
    "momentum",
    "names",
    "numbers",
    "syntax",
    "values",
];

/// The name that every case has as a file.
pub const FILE: &str = "s.js";

const MEMORY: usize = 128 * 1024;

pub struct Case {
    /// A number, or for a difference what it is.
    pub name: String,
    pub source: String,
    /// What we do on purpose where mJS does something else.
    #[allow(dead_code, reason = "who asks mJS does not need it")]
    pub ours: Option<String>,
}

pub fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/scripts")
}

/// The scripts of a topic: a folder with one in each file, or a file with all of them.
pub fn read(topic: &str) -> Vec<Case> {
    let path = folder().join(topic);
    if path.is_dir() {
        let entries = std::fs::read_dir(path).expect("the folder is there").flatten();
        let mut names: Vec<String> = entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        let read = |name: String| Case { source: text(&folder().join(topic).join(&name)), name, ours: None };
        return names.into_iter().map(read).collect();
    }
    split(&text(&path.with_extension("js")))
}

/// The scripts of one file, where a line with `//--` starts the next one. What we do is in the lines after it that start
/// with `//>`.
pub fn split(all: &str) -> Vec<Case> {
    let all = format!("\n{all}");
    let cases = all.split("\n//--").skip(1).enumerate();
    cases
        .map(|(index, case)| {
            let (name, source) = case.split_once('\n').unwrap_or((case, ""));
            let (source, ours) =
                source.split_once("\n//>").map_or((source, None), |(source, ours)| (source, Some(ours)));
            Case {
                name: if name.is_empty() { (index + 1).to_string() } else { name.trim().to_owned() },
                source: format!("{}\n", source.trim_matches('\n')),
                ours: ours.map(|ours| trimmed(&ours.replace("//>", ""))),
            }
        })
        .collect()
}

/// Without the spaces around each line, which `print` leaves there.
pub fn trimmed(text: &str) -> String {
    text.trim().lines().map(|line| line.trim().to_owned() + "\n").collect()
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// A file that a script loads.
pub fn file(name: &str) -> Option<Vec<u8>> {
    let name = name.trim_start_matches("./");
    ["files", "momentum"].iter().find_map(|place| std::fs::read(folder().join(place).join(name)).ok())
}

pub fn run_ours(source: &str) -> Outcome {
    run(FILE, source.as_bytes(), &mut vec![0; MEMORY], &file)
}

/// Where the sessions are. `tools/mjs/README.md` says what is in one.
pub fn sessions() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sessions")
}

#[allow(dead_code, reason = "only the sessions need it")]
pub fn session_names() -> Vec<String> {
    let entries = std::fs::read_dir(sessions()).expect("the folder is there").flatten();
    let stem = |path: PathBuf| path.file_stem().map(|name| name.to_string_lossy().into_owned());
    let mut names: Vec<String> = entries.filter_map(|entry| stem(entry.path())).collect();
    names.sort();
    names
}

/// The lines of a session that are others on purpose than the ones that mJS has there, in their order.
#[allow(dead_code, reason = "only the sessions need it")]
pub fn meant_in(name: &str) -> Vec<String> {
    let session = text(&sessions().join(name).with_extension("session"));
    session.lines().filter_map(|line| line.strip_prefix("#> ")).map(str::to_owned).collect()
}

/// Runs a session on our engine with so much memory, for so many steps at a time.
#[allow(dead_code, reason = "who asks mJS does not need it")]
pub fn run_session(name: &str, memory: usize, steps: u32) -> String {
    let session = Session::parse(&text(&sessions().join(name).with_extension("session")));
    let open = |path: &str| std::fs::read(folder().join(path)).unwrap_or_else(|error| panic!("{path}: {error}"));
    world::run(session, &open, &mut vec![0; memory], &mut Steps(steps)).to_string()
}
