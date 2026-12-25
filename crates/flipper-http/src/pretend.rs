// SPDX-License-Identifier: GPL-3.0-only

//! A board that is not there, for the tests and the scenes of an app. It speaks as version 2.2.0 does, and takes no time.
//!
//! It is made from the same facts as [`Board`](crate::Board), so that the two agree proves nothing about a real one.

use core::fmt::Write;

use crate::ask::{COMMAND, Verb};
use crate::buffer::Buffer;
use crate::{Reader, Value, Word};

/// The world around the board.
#[derive(Clone, Copy)]
pub struct World<'a> {
    /// The networks nearby, with their passwords.
    pub networks: &'a [(&'a str, &'a str)],
    /// The one that it is in as it starts.
    pub joined: Option<Word>,
    pub pages: &'a [Page<'a>],
    /// What the server says through a socket: one for each message that it gets, and the first one at once.
    pub messages: &'a [&'a str],
}

/// What a server has at an address, whatever the method. A socket has an address too.
#[derive(Clone, Copy)]
pub struct Page<'a> {
    pub url: &'a str,
    pub status: u16,
    /// What the server says of its length. More than there is makes an answer that is cut.
    pub length: Option<u32>,
    pub body: &'a [u8],
}

pub struct Pretend<'a> {
    world: World<'a>,
    command: Buffer<COMMAND>,
    /// The first line of what it says, and what comes after it.
    line: Buffer<128>,
    rest: Rest<'a>,
    /// The next piece to say, and how much of it was said.
    piece: usize,
    skip: usize,
    state: State<'a>,
    messages: usize,
}

#[derive(Clone, Copy)]
enum Rest<'a> {
    Nothing,
    Networks,
    Body(Verb, &'a [u8]),
}

#[derive(Clone, Copy)]
enum State<'a> {
    Commands,
    /// So many bytes of a file are still to come.
    File(u32, Option<&'a Page<'a>>),
    Socket,
}

const ADDRESS: &str = "192.168.0.7";
const COMMANDS: &str =
    "[LIST], [PING], [REBOOT], [WIFI/IP], [WIFI/SCAN], [WIFI/SAVE], [WIFI/CONNECT], [WIFI/DISCONNECT]";

impl<'a> Pretend<'a> {
    pub const fn new(world: World<'a>) -> Self {
        Self {
            world,
            command: Buffer::new(),
            line: Buffer::new(),
            rest: Rest::Nothing,
            piece: 0,
            skip: 0,
            state: State::Commands,
            messages: 0,
        }
    }

    /// Hears what the Flipper sent, up to the end of a command, and takes that off `bytes`. It hears nothing more until all
    /// that it [says](Self::say) to it is out.
    pub fn hear(&mut self, bytes: &mut &[u8]) {
        while self.current().is_none()
            && let Some((&byte, rest)) = bytes.split_first()
        {
            *bytes = rest;
            if let State::File(left, page) = &mut self.state {
                *left -= 1;
                if *left == 0 {
                    let page = *page;
                    self.state = State::Commands;
                    self.answer(Verb::Post, page);
                }
            } else if byte == b'\n' {
                self.obey();
                self.command.close();
            } else {
                self.command.push(&[byte]);
            }
        }
    }

    /// Puts what it says next at the start of `out`, and says how much.
    pub fn say(&mut self, out: &mut [u8]) -> usize {
        let mut written = 0;
        while written < out.len()
            && let Some(piece) = self.current()
        {
            let bytes = &piece[self.skip..];
            let fits = bytes.len().min(out.len() - written);
            out[written..written + fits].copy_from_slice(&bytes[..fits]);
            written += fits;
            if fits < bytes.len() {
                self.skip += fits;
            } else {
                self.skip = 0;
                self.piece += 1;
            }
        }
        written
    }

    fn current(&self) -> Option<&[u8]> {
        if self.piece == 0 {
            return self.line.is_open().then(|| self.line.bytes());
        }
        match (self.rest, self.piece - 1) {
            (Rest::Nothing, _) => None,
            (Rest::Body(_, body), 0) => Some(body),
            (Rest::Body(verb, _), 1) => Some(verb.mark()),
            (Rest::Body(..), _) => None,
            (Rest::Networks, 0) => Some(b"{\"networks\":["),
            (Rest::Networks, at) => {
                let (at, part) = ((at - 1) / 4, (at - 1) % 4);
                match (self.world.networks.get(at), part) {
                    (Some(_), 0) => Some(if at == 0 { b"" } else { b"," }),
                    (Some((name, _)), 2) => Some(name.as_bytes()),
                    (Some(_), _) => Some(b"\""),
                    (None, 0) if at == self.world.networks.len() => Some(b"]}"),
                    (None, 1) if at == self.world.networks.len() => Some(Verb::Get.mark()),
                    (None, _) => None,
                }
            }
        }
    }

    /// Says one line, or two of them with the end of a line in between.
    fn tell(&mut self, line: impl core::fmt::Display) {
        self.line.wipe();
        // What does not fit is not said: it is only a pretend board.
        let _ = write!(self.line, "{line}\r\n");
        (self.rest, self.piece, self.skip) = (Rest::Nothing, 0, 0);
    }

    fn obey(&mut self) {
        // It is gone after this, and every answer is made from the world.
        let command = core::mem::replace(&mut self.command, Buffer::new());
        let Ok(command) = core::str::from_utf8(command.bytes()) else { return };
        if matches!(self.state, State::Socket) {
            if command.starts_with("[SOCKET/STOP]") {
                self.state = State::Commands;
                self.tell("[SOCKET/STOPPED]");
            } else {
                self.next_message();
            }
            return;
        }
        let (tag, fields) = command.split_at(command.find(']').map_or(0, |at| at + 1));
        match tag {
            "[PING]" => self.tell("[PONG]"),
            "[LIST]" => self.tell(COMMANDS),
            "[REBOOT]" => self.tell("Rebooting..."),
            "[VERSION]" => self.tell("2.2.0"),
            "[BOARD/NAME]" => self.tell("WiFi Developer Board"),
            "[WIFI/STATUS]" => self.tell(self.world.joined.is_some()),
            "[WIFI/SSID]" => match self.world.joined {
                Some(name) => self.tell(name),
                None => self.tell("[ERROR] Not connected to WiFi."),
            },
            "[IP/ADDRESS]" => self.tell(ADDRESS),
            "[WIFI/IP]" => {
                self.tell("[GET/SUCCESS]{\"Status-Code\":200,\"Content-Length\":300}");
                self.rest = Rest::Body(Verb::Get, b"203.0.113.7");
            }
            "[WIFI/SCAN]" => {
                self.tell("[GET/SUCCESS]");
                self.rest = Rest::Networks;
            }
            "[WIFI/CONNECT]" => {
                if self.world.joined.is_some() {
                    return self.tell("[INFO] Already connected to WiFi.");
                }
                self.world.joined = self.world.networks.first().and_then(|(name, _)| Word::new(name));
                let is_joined = self.world.joined.is_some();
                self.tell(if is_joined {
                    "[SUCCESS] Connected to Wifi."
                } else {
                    "[ERROR] Failed to connect to Wifi."
                });
            }
            "[WIFI/DISCONNECT]" => {
                self.world.joined = None;
                self.tell("[DISCONNECTED] WiFi has been disconnected.");
            }
            "[WIFI/SAVE]" => self.save(fields.as_bytes()),
            "[LED/ON]" => self.tell("[SUCCESS] LED enabled and state saved."),
            "[LED/OFF]" => self.tell("[SUCCESS] LED disabled and state saved."),
            "[GET/HTTP]" | "[GET/BYTES]" => self.request(Verb::Get, fields),
            "[POST/HTTP]" | "[POST/BYTES]" => self.request(Verb::Post, fields),
            "[PUT/HTTP]" => self.request(Verb::Put, fields),
            "[DELETE/HTTP]" => self.request(Verb::Delete, fields),
            "[PATCH/HTTP]" => self.request(Verb::Patch, fields),
            "[POST/FILE]" => {
                let (page, size) = self.page(fields);
                self.tell("[FILE/READY]");
                self.state = State::File(size, page);
            }
            "[SOCKET/START]" => {
                if self.page(fields).0.is_none() {
                    return self.tell("[ERROR] Failed to connect WebSocket to the server");
                }
                self.state = State::Socket;
                self.next_message();
                let first = core::mem::replace(&mut self.line, Buffer::new());
                let first = core::str::from_utf8(first.bytes()).unwrap_or_default();
                self.tell(format_args!("[SOCKET/CONNECTED]\r\n{}", first.trim_end()));
            }
            // It says nothing to what it does not know.
            _ => {}
        }
    }

    fn save(&mut self, mut fields: &[u8]) {
        let mut reader = Reader::<2, { Word::MOST }>::new(["ssid", "password"]);
        let mut is_right = [false; 2];
        let mut at = None;
        while let Some(found) = reader.next(&mut fields) {
            let Value::Text(text) = found.value else { continue };
            if found.path == 0 {
                at = self.world.networks.iter().position(|(name, _)| name.as_bytes() == text.bytes);
            }
            let network = at.and_then(|at| self.world.networks.get(at));
            is_right[found.path] =
                network.is_some_and(|network| [network.0, network.1][found.path].as_bytes() == text.bytes);
        }
        if is_right == [true; 2] {
            self.world.joined = at.and_then(|at| Word::new(self.world.networks[at].0));
            self.tell("[SUCCESS] WiFi settings saved and WiFi connected successfully.");
        } else {
            self.tell("[ERROR] Failed to connect to WiFi.");
        }
    }

    fn next_message(&mut self) {
        if let Some(message) = self.world.messages.get(self.messages) {
            self.messages += 1;
            self.tell(message);
        }
    }

    fn request(&mut self, verb: Verb, fields: &str) {
        let (page, _) = self.page(fields);
        self.answer(verb, page);
    }

    fn answer(&mut self, verb: Verb, page: Option<&'a Page<'a>>) {
        let name = verb.name();
        if self.world.joined.is_none() {
            return self.tell("[ERROR] Not connected to Wifi. Failed to reconnect.");
        }
        let Some(page) = page else {
            return self.tell(format_args!(
                "[ERROR] {name} Request Failed, error: connection refused\r\n\
                 [ERROR] {name} request failed or returned empty data."
            ));
        };
        let length = page.length.map_or(-1, i64::from);
        let head = format_args!("[{name}/SUCCESS]{{\"Status-Code\":{},\"Content-Length\":{length}}}", page.status);
        if page.body.is_empty() {
            self.tell(format_args!("{head}\r\n[ERROR] {name} request failed or returned empty data."));
        } else {
            self.tell(head);
            self.rest = Rest::Body(verb, page.body);
        }
    }

    /// The page that the fields ask for, and the size of the file that they announce.
    fn page(&self, fields: &str) -> (Option<&'a Page<'a>>, u32) {
        let mut fields = fields.as_bytes();
        let mut reader = Reader::<2, 512>::new(["url", "size"]);
        let (mut page, mut size) = (None, 0);
        while let Some(found) = reader.next(&mut fields) {
            match found.value {
                Value::Text(url) => page = self.world.pages.iter().find(|page| page.url.as_bytes() == url.bytes),
                Value::Number(digits) => size = digits.text().and_then(|text| text.parse().ok()).unwrap_or(0),
                _ => {}
            }
        }
        (page, size)
    }
}
