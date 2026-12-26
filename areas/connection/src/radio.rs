// SPDX-License-Identifier: GPL-3.0-only

//! Bluetooth does not do what the person wants, and what to do about it.

use oxiflipper_design::{Action, Content, Icon, Key, Message, Page, Picture, Scroll, Signal, Text, Touch, View};
use oxiflipper_ports::{Stack, StackVersion};
use oxiflipper_ui::{Both, Change, Language, Nature, Says, Shown};

use crate::{
    Next, Work,
    links::{Links, Origin},
    program::version,
    words::{BLUETOOTH, CLOSE, OPENING},
};

const BROKEN: Both = Both("It does not work", "Não funciona");
const MISSING: Both = Both("The right Bluetooth firmware is missing", "Falta o firmware certo do Bluetooth");
const UNSUPPORTED: Both = Both("Not supported", "Sem suporte");
const CANNOT: Both = Both("This Bluetooth firmware cannot do it", "O firmware do Bluetooth não faz isso");
const HELP: Both = Both("Help", "Ajuda");
const WHAT_TO_DO: Both = Both(
    "Bluetooth has a firmware of its own, from the maker of the chip. Install the official firmware with qFlipper, and \
     then Oxiflipper again. Your files stay.",
    "O Bluetooth tem um firmware próprio, do fabricante do chip. Instale o firmware oficial com o qFlipper e depois o \
     Oxiflipper de novo. Seus arquivos ficam.",
);
const NONE: Both = Both("none", "nenhum");

pub(crate) struct Radio {
    /// What is on the second core. Nobody knows while there is none.
    stack: Option<Stack>,
    help: Option<Scroll>,
    /// Where the person came from. There is none when the area opened here.
    from: Option<Origin>,
}

/// One that this device cannot use, for the pictures.
pub(crate) const OTHER: Stack = Stack {
    found: Some(StackVersion { major: 1, minor: 13, patch: 0, kind: "full" }),
    needed: StackVersion { major: 1, minor: 20, patch: 0, kind: "light" },
    is_fit: false,
};

impl Radio {
    /// Another area sent the person here, because something that they wanted does not work.
    pub const fn new() -> Self {
        Self { stack: None, help: None, from: None }
    }

    pub const fn of(stack: Option<Stack>, from: Origin) -> Self {
        Self { stack, help: None, from: Some(from) }
    }

    pub fn nature(&self) -> Nature {
        let is_message = self.stack.is_some() && self.help.is_none();
        Nature { says: if is_message { Says::Signal(Signal::Failed) } else { Says::Nothing }, ..Nature::STILL }
    }

    pub fn work(&self) -> Option<Work> {
        self.stack.is_none().then_some(Work::Stack)
    }

    pub const fn heard(&mut self, stack: Stack) -> Change {
        self.stack = Some(stack);
        Change::Opened
    }

    pub fn touch(&mut self, touch: Touch, is_back: bool) -> Next {
        match &self.help {
            Some(_) if is_back => {
                self.help = None;
                Next::Here(Change::Returned)
            }
            Some(scroll) => {
                scroll.touch(touch);
                Next::Here(Change::Stay)
            }
            None if is_back || (touch == Touch::Press(Key::Ok) && self.stack.is_some()) => match self.from.take() {
                Some(origin) => Next::Returns(Links::at(origin).into()),
                None => Next::Leaves,
            },
            None if touch == Touch::Press(Key::Down) && self.stack.is_some() => {
                self.help = Some(Scroll::down(0));
                Next::Here(Change::Opened)
            }
            None => Next::Here(Change::Stay),
        }
    }

    pub fn show(&self, to: &mut Shown<'_>, language: Language) {
        let say = |words: Both| words.of(language);
        let Some(stack) = self.stack else {
            return to.view("radio", &View::new(say(BLUETOOTH), Content::Loading(say(OPENING))));
        };
        if let Some(scroll) = &self.help {
            let found = stack.found.map_or_else(|| Text::of(say(NONE)), version);
            let (what, found, needed) = (say(WHAT_TO_DO), found.as_str(), version(stack.needed));
            let needed = needed.as_str();
            let text: Text<384> = match language {
                Language::English => Text::from_format(format_args!("{what}\n\nFound: {found}. Needed: {needed}.")),
                Language::Portuguese => {
                    Text::from_format(format_args!("{what}\n\nEncontrado: {found}. Precisa: {needed}."))
                }
            };
            return to.view("radio.help", &View::new(say(HELP), Content::Page(Page::new(text.as_str(), scroll))));
        }
        // One that does what the device needs, and not what the person wanted.
        let (heading, body) = if stack.is_fit { (UNSUPPORTED, CANNOT) } else { (BROKEN, MISSING) };
        let (heading, body) = (say(heading), say(body));
        let message = Message { picture: Picture::Icon(Icon::Warning), heading, body, progress: None };
        let view = View::new(say(BLUETOOTH), Content::Message(message));
        to.view("radio", &View { action: Some(Action::press(say(CLOSE))), more: Some(say(HELP)), ..view });
    }

    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        let with = |stack, help| Self { stack: Some(stack), help, from: None };
        let none = Stack { found: None, ..OTHER };
        give("", with(OTHER, None));
        give("app", with(Stack { is_fit: true, ..OTHER }, None));
        give("", with(OTHER, Some(Scroll::down(0))));
        give("end", with(OTHER, Some(Scroll::down(100))));
        give("none", with(none, Some(Scroll::down(100))));
    }
}
