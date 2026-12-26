// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::{self, Display, Write};

use crate::buffer::Buffer;
use crate::{Json, Network, Reader};

/// How long a command can be, with the end of its line. The library that Momentum's apps use stops at 512, and the board
/// reads until the line ends, so more than that is Assumed. It is here because the end of a game in FlipWorld needs it
/// when a name is long.
pub(crate) const COMMAND: usize = 1024;
/// The board has room for this many, does not count them, and writes over something else with one more.
const HEADERS: usize = 10;

/// What a board can be asked for. How each one ends is a [`News::End`](crate::News::End), and what comes before it is
/// said here.
#[derive(Clone, Copy)]
pub enum Ask<'a> {
    /// Is it there? The board is asked that before everything else too.
    Presence,
    /// The board starts over, and looks for its networks again.
    Restart,
    /// [`News::Text`](crate::News::Text), such as `2.2.0`.
    Version,
    /// [`News::Text`](crate::News::Text) with the kind of board, such as `ESP32-S3`.
    Kind,
    /// [`News::Body`](crate::News::Body) with the names of all commands and `, ` between them.
    Commands,
    /// [`News::IsJoined`](crate::News::IsJoined).
    IsJoined,
    /// [`News::Text`](crate::News::Text) with the name of the network, or [`Fault::NoNetwork`](crate::Fault::NoNetwork).
    NetworkName,
    /// [`News::Text`](crate::News::Text) with the address in the network.
    Address,
    /// [`News::Text`](crate::News::Text) with the address that the internet sees. The board asks httpbin.org for it.
    PublicAddress,
    /// A [`News::Network`](crate::News::Network) for each network nearby. There is only its name.
    Scan,
    /// Joins the last network, or another one that the board knows.
    Join,
    Leave,
    /// Joins this network, which takes up to ten seconds, and keeps it if that worked. One without a password cannot be
    /// joined.
    Save(&'a Network),
    Light(bool),
    Request(&'a Request<'a>),
    /// Sends a file. The board knows this since version 2.1.6, and the one that Momentum ships is 2.1.4, which says nothing
    /// to it. Then what comes is what a request brings.
    Upload(&'a Upload<'a>),
    /// Opens a socket. After [`News::Opened`](crate::News::Opened) the board only carries messages, until
    /// [`Board::stop`](crate::Board::stop).
    Socket(&'a Socket<'a>),
    /// A line that a person wrote. All that the board says to it is [`News::Body`](crate::News::Body), and it is over when
    /// the board says nothing more for a while. Two things that the board knows are only here, because no app needs them:
    /// `[PARSE]`, which [`Reader`] does, and `[WIFI/LIST]`, which gives every password that the board has.
    Own(&'a str),
}

/// Something to ask of a server. What comes is a [`News::Answer`](crate::News::Answer), and then the
/// [`News::Body`](crate::News::Body) in as many pieces as it takes.
#[derive(Clone, Copy)]
pub struct Request<'a> {
    pub method: Method<'a>,
    /// With `https://` or `http://`. A word of a person in it is [`Encoded`](crate::Encoded).
    pub url: &'a dyn Display,
    /// An object with up to ten texts.
    pub headers: Json<'a>,
}

/// What to do, with what is sent for it.
#[derive(Clone, Copy)]
pub enum Method<'a> {
    Get,
    Post(Json<'a>),
    Put(Json<'a>),
    Delete(Json<'a>),
    /// Boards know it since version 2.1.8.
    Patch(Json<'a>),
}

/// A file to send with POST. [`Order::Upload`](crate::Order::Upload) asks for its bytes.
#[derive(Clone, Copy)]
pub struct Upload<'a> {
    pub url: &'a dyn Display,
    pub headers: Json<'a>,
    /// Such as `text/plain`.
    pub kind: &'a str,
    pub size: u32,
}

#[derive(Clone, Copy)]
pub struct Socket<'a> {
    /// With `ws://` or `wss://`. The board encrypts neither.
    pub url: &'a dyn Display,
    pub port: u16,
    pub headers: Json<'a>,
}

/// Why something is not even sent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refused {
    /// Something else is going on. [`Board::stop`](crate::Board::stop) ends it.
    Busy,
    /// There is no socket to say it to.
    NotOpen,
    TooLong,
    /// What a person wrote is no JSON, or the headers are no object.
    NotJson,
    /// More than ten.
    TooManyHeaders,
}

/// The word of a request that comes back in the tags of its answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Verb {
    Get,
    Post,
    Put,
    Delete,
    Patch,
}

impl Verb {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Delete => "DELETE",
            Self::Patch => "PATCH",
        }
    }

    /// What follows a body.
    pub(crate) const fn mark(self) -> &'static [u8] {
        match self {
            Self::Get => b"\r\n\r\n[GET/END]\r\n",
            Self::Post => b"\r\n\r\n[POST/END]\r\n",
            Self::Put => b"\r\n\r\n[PUT/END]\r\n",
            Self::Delete => b"\r\n\r\n[DELETE/END]\r\n",
            Self::Patch => b"\r\n\r\n[PATCH/END]\r\n",
        }
    }
}

/// What the answer to a command looks like.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Presence,
    Restart,
    Text,
    Commands,
    IsJoined,
    PublicAddress,
    Scan,
    Join,
    Leave,
    Save,
    Light,
    Request(Verb),
    Upload(u32),
    Socket,
    Own,
}

impl Ask<'_> {
    pub(crate) const fn kind(&self) -> Kind {
        match self {
            Self::Presence => Kind::Presence,
            Self::Restart => Kind::Restart,
            Self::Version | Self::Kind | Self::NetworkName | Self::Address => Kind::Text,
            Self::Commands => Kind::Commands,
            Self::IsJoined => Kind::IsJoined,
            Self::PublicAddress => Kind::PublicAddress,
            Self::Scan => Kind::Scan,
            Self::Join => Kind::Join,
            Self::Leave => Kind::Leave,
            Self::Save(_) => Kind::Save,
            Self::Light(_) => Kind::Light,
            Self::Request(request) => Kind::Request(request.method.verb()),
            Self::Upload(upload) => Kind::Upload(upload.size),
            Self::Socket(_) => Kind::Socket,
            Self::Own(_) => Kind::Own,
        }
    }

    /// Puts the line that says it into `command`.
    pub(crate) fn write(&self, is_whole: bool, command: &mut Buffer<COMMAND>) -> Result<(), Refused> {
        command.wipe();
        self.text(is_whole, command).map_err(|_| Refused::TooLong)?;
        if let Self::Request(Request { headers, .. })
        | Self::Upload(Upload { headers, .. })
        | Self::Socket(Socket { headers, .. }) = self
        {
            if !headers.is_object() {
                return Err(Refused::NotJson);
            }
            check(command.bytes())?;
        }
        command.write_str("\n").map_err(|_| Refused::TooLong)
    }

    fn text(&self, is_whole: bool, out: &mut Buffer<COMMAND>) -> fmt::Result {
        match self {
            Self::Presence => out.write_str("[PING]"),
            Self::Restart => out.write_str("[REBOOT]"),
            Self::Version => out.write_str("[VERSION]"),
            Self::Kind => out.write_str("[BOARD/NAME]"),
            Self::Commands => out.write_str("[LIST]"),
            Self::IsJoined => out.write_str("[WIFI/STATUS]"),
            Self::NetworkName => out.write_str("[WIFI/SSID]"),
            Self::Address => out.write_str("[IP/ADDRESS]"),
            Self::PublicAddress => out.write_str("[WIFI/IP]"),
            Self::Scan => out.write_str("[WIFI/SCAN]"),
            Self::Join => out.write_str("[WIFI/CONNECT]"),
            Self::Leave => out.write_str("[WIFI/DISCONNECT]"),
            Self::Light(true) => out.write_str("[LED/ON]"),
            Self::Light(false) => out.write_str("[LED/OFF]"),
            Self::Save(Network { name, password }) => {
                let fields = [("ssid", Json::Text(name)), ("password", Json::Text(&password.expose()))];
                write!(out, "[WIFI/SAVE]{}", Json::Object(&fields))
            }
            Self::Request(Request { method, url, headers }) => {
                let fields = [("url", Json::Text(url)), ("headers", *headers), ("payload", method.sends())];
                // In parts the board needs no memory for the answer, and it can only do that for two of them.
                let way = match method.verb() {
                    Verb::Get | Verb::Post if !is_whole => "BYTES",
                    _ => "HTTP",
                };
                let count = if matches!(method, Method::Get) { 2 } else { 3 };
                write!(out, "[{}/{way}]{}", method.verb().name(), Json::Object(&fields[..count]))
            }
            Self::Upload(Upload { url, headers, kind, size }) => {
                let fields = [
                    ("url", Json::Text(url)),
                    ("size", Json::Number(i64::from(*size))),
                    ("content_type", Json::Text(kind)),
                    ("headers", *headers),
                ];
                write!(out, "[POST/FILE]{}", Json::Object(&fields))
            }
            Self::Socket(Socket { url, port, headers }) => {
                let fields =
                    [("url", Json::Text(url)), ("port", Json::Number(i64::from(*port))), ("headers", *headers)];
                write!(out, "[SOCKET/START]{}", Json::Object(&fields))
            }
            Self::Own(line) => one_line(line, out),
        }
    }
}

impl<'a> Method<'a> {
    const fn verb(&self) -> Verb {
        match self {
            Self::Get => Verb::Get,
            Self::Post(_) => Verb::Post,
            Self::Put(_) => Verb::Put,
            Self::Delete(_) => Verb::Delete,
            Self::Patch(_) => Verb::Patch,
        }
    }

    const fn sends(&self) -> Json<'a> {
        match self {
            Self::Get => Json::NOTHING,
            Self::Post(body) | Self::Put(body) | Self::Delete(body) | Self::Patch(body) => *body,
        }
    }
}

/// The end of a line inside a text would begin another command.
pub(crate) fn one_line(text: impl Display, out: &mut impl Write) -> fmt::Result {
    write!(OneLine(out), "{text}")
}

struct OneLine<'a, W>(&'a mut W);

impl<W: Write> Write for OneLine<'_, W> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        text.split_inclusive(['\r', '\n']).try_for_each(|piece| {
            let line = piece.trim_end_matches(['\r', '\n']);
            self.0.write_str(line)?;
            if line.len() == piece.len() { Ok(()) } else { self.0.write_str(" ") }
        })
    }
}

/// The board has to read the fields as they were meant, whatever a person wrote into them.
fn check(command: &[u8]) -> Result<(), Refused> {
    let end_of_tag = command.iter().position(|byte| *byte == b']').map_or(0, |at| at + 1);
    let mut fields = &command[end_of_tag..];
    let mut reader = Reader::<1, 1>::new(["headers/*"]);
    let mut headers = 0;
    while reader.next(&mut fields).is_some() {
        headers += 1;
    }
    if !reader.is_whole() {
        return Err(Refused::NotJson);
    }
    if headers > HEADERS { Err(Refused::TooManyHeaders) } else { Ok(()) }
}
