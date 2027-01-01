// SPDX-License-Identifier: GPL-3.0-only

use core::task::{Context, Poll};

use oxiflipper_ccid::Command;
use oxiflipper_kit::{Button, Leaves, Led, News, Part, Request};

use crate::NEWS;

/// One of the things that an app has with a computer.
pub trait Use {
    /// [`Hardware::stop`](oxiflipper_kit::Hardware::stop) for this part. No news comes of it.
    fn stop(&mut self);

    /// The person does something that ends what they have to watch. The news say that it ended.
    fn leave(&mut self, _how: Leaves) {}

    /// What the app hears next. Its bytes or its text are in `into`.
    fn poll_told(&mut self, cx: &mut Context<'_>, into: &mut [u8; NEWS]) -> Poll<Told>;

    fn poll_news<'b>(&mut self, cx: &mut Context<'_>, into: &'b mut [u8; NEWS]) -> Poll<News<'b>> {
        self.poll_told(cx, into).map(|told| told.news(into))
    }
}

/// Something that the app hears. Those with a length have so much at the start of the room.
pub enum Told {
    News(News<'static>),
    Bytes(u8, usize),
    Request(Request, usize),
    Card(Command<'static>, usize),
    Command(usize),
    Led(Wants, usize),
}

/// A [`Led`], without its text.
#[derive(Clone, Copy)]
pub enum Wants {
    Open,
    PressNamed,
    PressAt(u32),
    Release,
    TapNamed,
    TapAt(u32),
    Bytes,
}

impl Told {
    pub(crate) fn news(self, room: &[u8; NEWS]) -> News<'_> {
        let bytes = |length: usize| room.get(..length).unwrap_or_default();
        let text = |length: usize| str::from_utf8(bytes(length)).unwrap_or_default();
        match self {
            Self::News(news) => news,
            Self::Bytes(channel, length) => News::Bytes(Part::Usb, channel, bytes(length)),
            Self::Request(request, length) => News::Request(request, bytes(length)),
            Self::Card(command, length) => News::CardAsked(Command { data: bytes(length), ..command }),
            Self::Command(length) => News::Command(text(length)),
            Self::Led(wants, length) => News::Led(match wants {
                Wants::Open => Led::Open(text(length)),
                Wants::PressNamed => Led::Press(Button::Named(text(length))),
                Wants::PressAt(at) => Led::Press(Button::At(at)),
                Wants::Release => Led::Release,
                Wants::TapNamed => Led::Tap(Button::Named(text(length))),
                Wants::TapAt(at) => Led::Tap(Button::At(at)),
                Wants::Bytes => Led::Bytes(bytes(length)),
            }),
        }
    }
}
