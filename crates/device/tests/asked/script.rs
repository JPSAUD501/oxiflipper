// SPDX-License-Identifier: GPL-3.0-only

//! What `scripts/flipper/storage.py` of Momentum does, with the same words and the same ends of what it reads. Its
//! programs send updates and apps with it, and ufbt has a copy.

use std::iter;

use crate::{
    cards,
    commands::Terminal,
    fake::{Fake, Files},
};

struct Script {
    terminal: Terminal,
    came: Vec<u8>,
}

impl Script {
    fn start(files: Files) -> Self {
        let mut script = Self { terminal: Terminal::new(files, Fake::default()), came: Vec::new() };
        script.came = script.terminal.see();
        script.until(">: ");
        script.came.clear();
        script.send("device_info\r");
        script.until("hardware_model");
        script.until(">: ");
        script
    }

    fn send(&mut self, line: &str) {
        self.came.extend(self.terminal.send(line.as_bytes()));
    }

    /// All before the first of these. The script waits for it for ever, so it has to be there.
    fn until(&mut self, end: &str) -> Vec<u8> {
        let at = self.came.windows(end.len()).position(|window| window == end.as_bytes());
        let at = at.unwrap_or_else(|| panic!("no {end:?} in {:?}", String::from_utf8_lossy(&self.came)));
        let before = self.came.drain(..at).collect();
        self.came.drain(..end.len());
        before
    }

    fn line(&mut self) -> String {
        String::from_utf8(self.until("\r\n")).expect("text")
    }

    fn ask(&mut self, line: &str) -> String {
        self.send(line);
        self.line();
        let answer = self.line();
        self.until(">: ");
        assert_eq!(self.came, b"");
        answer
    }

    fn send_file(&mut self, path: &str, content: &[u8], chunk: usize) {
        for part in content.chunks(chunk) {
            self.send(&format!("storage write_chunk \"{path}\" {}\r", part.len()));
            self.line();
            assert_eq!(self.line(), "Ready");
            self.came.extend(self.terminal.send(part));
            self.until(">: ");
        }
    }

    fn read_file(&mut self, path: &str, chunk: usize) -> Vec<u8> {
        self.send(&format!("storage read_chunks \"{path}\" {chunk}\r"));
        self.line();
        let size: usize = self.line().split(": ").nth(1).and_then(|size| size.parse().ok()).expect("a size");
        let mut content = Vec::new();
        while content.len() < size {
            self.until("Ready?\r\n");
            self.send("y");
            content.extend(self.came.drain(..chunk.min(size - content.len())));
        }
        self.until(">: ");
        content
    }

    /// Every folder and file under a path, as it walks them.
    fn walk(&mut self, path: &str) -> Vec<String> {
        self.send(&format!("storage list \"{path}\"\r"));
        self.line();
        let answer = String::from_utf8(self.until(">: ")).expect("text");
        let mut found = Vec::new();
        for line in answer.split("\r\n").map(str::trim).filter(|line| !line.is_empty() && *line != "Empty") {
            match line.split_once(' ').expect("a kind and a name") {
                ("[D]", name) => {
                    let inner = format!("{path}/{name}");
                    found.push(inner.clone());
                    found.extend(self.walk(&inner));
                }
                ("[F]", rest) => found.push(format!("{path}/{}", rest.rsplit_once(' ').expect("a size").0)),
                other => panic!("{other:?}"),
            }
        }
        found
    }
}

#[test]
fn momentums_script_sends_reads_and_checks_files() {
    let content: Vec<u8> = iter::successors(Some(1u64), |last| Some(last * 48_271 % 0x7fff_ffff))
        .map(|number| (number >> 8) as u8)
        .take(20_000)
        .collect();
    for image in cards() {
        let mut script = Script::start(Files::new(image));
        assert_eq!(script.ask("storage stat \"/ext/new\"\r"), "Storage error: file/dir not exist");
        assert_eq!(script.ask("storage mkdir \"/ext/new\"\r"), "");
        assert_eq!(script.ask("storage mkdir \"/ext/new\"\r"), "Storage error: file/dir already exist");
        assert_eq!(script.ask("storage stat \"/ext/new\"\r"), "Directory");
        for chunk in [8_192, 1_000] {
            script.send_file("/ext/new/all bytes.bin", &content, chunk);
            assert_eq!(script.ask("storage stat \"/ext/new/all bytes.bin\"\r"), "File, size: 20000b");
            // What `md5sum` says about the same bytes.
            assert_eq!(script.ask("storage md5 \"/ext/new/all bytes.bin\"\r"), SUM);
            assert_eq!(script.read_file("/ext/new/all bytes.bin", chunk), content);
            assert_eq!(script.ask("storage remove \"/ext/new/all bytes.bin\"\r"), "");
        }
        script.send_file("/ext/new/file", b"1", 10);
        assert_eq!(script.walk("/ext/new"), ["/ext/new/file"]);
        assert_eq!(script.ask("storage remove \"/ext/new\"\r"), "Storage error: access denied");
        assert_eq!(script.ask("storage md5 \"/ext/none\"\r"), "Storage error: file/dir not exist");

        script.send("storage format /ext\r");
        script.line();
        script.send("y\r");
        script.line();
        let answer = script.line();
        script.until(">: ");
        // The end of its line is one more, and it leaves here.
        script.came.clear();
        assert!(!answer.contains("Storage error:"), "{answer:?}");
        assert_eq!(script.ask("storage stat \"/ext/new\"\r"), "Storage error: file/dir not exist");
    }
}

const SUM: &str = "e5eb6bf5250f9144d5bcfc0abdb6a9ce";
