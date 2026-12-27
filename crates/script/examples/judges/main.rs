// SPDX-License-Identifier: GPL-3.0-only

//! Asks Node, QuickJS and TypeScript, as `tools/script-judges` fetches them, and compares our engine with them and with
//! test262. The README there says how to use it.

extern crate alloc;

#[path = "../../tests/shell/mod.rs"]
#[allow(dead_code, reason = "the tests need the rest")]
mod shell;

mod record;
mod test262;

use std::process::ExitCode;

use shell::judged;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match words[..] {
        ["record", ref only @ ..] => record::all(only),
        ["failing"] => {
            std::fs::write(judged::folder("failing.txt"), judged::failing()).expect("a file can be written");
            ExitCode::SUCCESS
        }
        ["ask", path] => record::ask(path),
        ["test262", ref rest @ ..] => test262::main(rest),
        _ => {
            eprintln!("record [PART] | failing | ask FILE | test262 [record | why] [FOLDER]");
            ExitCode::FAILURE
        }
    }
}
