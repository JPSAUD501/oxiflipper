// SPDX-License-Identifier: GPL-3.0-only

//! A key on a pair of pipes, for programs that want to talk with one. `tools/u2f-clients` has the programs.
//!
//! ```sh
//! cargo run --package oxiflipper-u2f --example key -- FOLDER [MILLISECONDS [RECORD]]
//! ```
//!
//! The folder stands for the SD card. With a number, the person agrees that long after each question. With one more word,
//! all that was said is written to a file of that name, for `tests/clients.rs`. What goes over the pipes is what Google's
//! tests speak to an emulator (`u2f-tests/HID/dev.cc`): a command and a length in four bytes each, smallest first, and the
//! data.

#[path = "../tests/support/mod.rs"]
mod support;

use std::collections::VecDeque;
use std::error::Error;
use std::fs::File as Pipe;
use std::io::{ErrorKind, Read, Write, stdin, stdout};
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use oxiflipper_golden::{Case, Golden};
use oxiflipper_pretend::KeyChip;
use oxiflipper_u2f::{Card, File, Hid, LONGEST, Packet, Received, Reply, Start, Token};
use support::{run, short};

const PACKET: u32 = 4;
const ASK_FOR_PACKET: u32 = 5;
const TOUCH: u32 = 6;
/// Google's tests have no way to say no.
const REFUSE: u32 = 7;

const COMMENT: &str = "What a program said to our key, and what the key answered. The program was content with it.
Made by tools/u2f-clients. Do not edit.";

struct Folder(PathBuf);

impl Folder {
    fn path(&self, file: File) -> PathBuf {
        self.0.join(file.path().trim_start_matches("/ext/"))
    }
}

impl Card for Folder {
    type Fault = std::io::Error;

    async fn read(&mut self, file: File, into: &mut [u8]) -> Result<Option<usize>, Self::Fault> {
        match std::fs::read(self.path(file)) {
            Ok(bytes) => {
                let fits = bytes.len().min(into.len());
                into[..fits].copy_from_slice(&bytes[..fits]);
                Ok(Some(bytes.len()))
            }
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    async fn save(&mut self, file: File, text: &[u8]) -> Result<(), Self::Fault> {
        let path = self.path(file);
        std::fs::create_dir_all(path.parent().unwrap_or(&self.0))?;
        std::fs::write(path.with_extension("new"), text)?;
        std::fs::rename(path.with_extension("new"), path)
    }

    async fn set_aside(&mut self, file: File) -> Result<(), Self::Fault> {
        std::fs::rename(self.path(file), self.path(file).with_extension("old"))
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = std::env::args().skip(1);
    let mut card = Folder(arguments.next().ok_or("which folder is the card?")?.into());
    let agrees_after: Option<u64> = arguments.next().map(|number| number.parse()).transpose()?;

    let record: Option<PathBuf> = arguments.next().map(Into::into);
    let mut said = Case::new(record.as_ref().and_then(|path| path.file_stem()).unwrap_or_default().to_string_lossy());

    let mut chip = KeyChip::default();
    let date = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as u32;
    let opened = run(Token::open(&mut card, &mut chip, Start::AsItIs, date, &mut [0; LONGEST]));
    let opened = opened.map_err(|trouble| format!("{trouble:?}"))?;
    eprintln!("new: {}, certificate: {:?}", opened.is_new, opened.certificate);
    let (mut token, mut hid) = (opened.token, Hid::new(1));

    let start = Instant::now();
    let mut answers: VecDeque<Packet> = VecDeque::new();
    let mut asked_at = None;
    // The standard output of Rust sends a line at a time, and would cut a packet in two after a byte 0x0A.
    let (mut from, mut to) = (stdin().lock(), Pipe::from(stdout().as_fd().try_clone_to_owned()?));
    let mut head = [0; 8];
    while from.read_exact(&mut head).is_ok() {
        let [command, length] =
            [0, 4].map(|at| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]));
        let mut data = vec![0; length as usize];
        from.read_exact(&mut data)?;

        let now = start.elapsed().as_millis() as u64;
        let before = answers.len();
        answers.extend(hid.tick(now));
        if command == PACKET {
            said.add("in", format!("{now} {}", short(&data)));
        }
        match command {
            PACKET => match hid.receive(data.as_slice().try_into()?, now) {
                Received::Nothing => {}
                Received::Answer(packets) => answers.extend(packets),
                Received::Wink(packets) => {
                    eprintln!("wink");
                    answers.extend(packets);
                }
                Received::Message(message) => {
                    let answer = run(token.answer(&mut card, &mut chip, message.room, message.length, now));
                    if let Some(news) = answer.news {
                        eprintln!("{news:?}");
                    }
                    answers.extend(message.answer(answer.length));
                }
            },
            ASK_FOR_PACKET => {
                let answer = answers.pop_front();
                let packet = answer.as_ref().map_or(&[][..], |packet| packet);
                let head = [ASK_FOR_PACKET, packet.len() as u32].map(u32::to_le_bytes);
                to.write_all(&[head.as_flattened(), packet].concat())?;
            }
            TOUCH | REFUSE => {
                if let Some(question) = token.question(now) {
                    token.reply(question, if command == TOUCH { Reply::Agree } else { Reply::Refuse }, now);
                }
            }
            _ => return Err(format!("there is no command {command}").into()),
        }

        // The queue only gets shorter by the one that was just taken.
        for answer in answers.iter().skip(before) {
            said.add("out", short(answer));
        }

        match (token.question(now), asked_at) {
            (Some(question), None) => {
                eprintln!("{question:?}");
                asked_at = Some(now);
            }
            (Some(question), Some(at)) if agrees_after.is_some_and(|after| now >= at + after) => {
                token.reply(question, Reply::Agree, now);
                said.add("agrees", now);
                asked_at = None;
            }
            (None, _) => asked_at = None,
            _ => {}
        }
    }
    if let Some(path) = record {
        let mut golden = Golden::new(COMMENT);
        golden.add(said);
        std::fs::write(path.with_extension("golden"), golden.to_string())?;
    }
    Ok(())
}
