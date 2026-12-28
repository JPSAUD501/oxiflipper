// SPDX-License-Identifier: GPL-3.0-only

//! What a computer finds on the cable. What is changed here holds only while the screen is open, and goes back at the
//! first Back.

use oxiflipper_design::{
    Action, Content, Detail, Details, Fact, Icon, Key, List, Name, Question, Row, Scroll, Signal, Text, Touch, View,
    step,
};
use oxiflipper_ports::bench::{Holder, Look, Plug, Role};
use oxiflipper_protocol::oxi::{CardFollowResult, JobFound, ProblemCode, UsbLookResult, UsbRole, UsbSet, UsbSetResult};
use oxiflipper_ui::{Around, Both, Change, Nature, Route, Shown, Sight, Stays, words::common};

use crate::{
    Give, Options, Place, Screen, What,
    lines::Lines,
    page::{MOVED, Page, STAY, Then, at_work, icon},
    radios::{IN_USE, taken_answers},
    work::{Bytes, Exchange, Found},
};

pub(crate) const USB: Both = Both("USB", "USB");
pub(crate) const CARD: Both = Both("Smart card", "Smart card");
const LOOKING: Both = Both("Looking at the cable", "Vendo o cabo");

const ROLES: [(Both, Role); 5] = [
    (Both("1 serial", "1 serial"), Role::OnePort),
    (Both("2 serials", "2 seriais"), Role::TwoPorts),
    (Both("Keyboard", "Teclado"), Role::Keyboard),
    (Both("Another ID", "Outro ID"), Role::OtherId),
    (Both("Login key", "Login"), Role::LoginKey),
];

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum UsbRow {
    Now,
    Connected,
    StartAgain,
    Role(usize),
    Mouse,
    Card,
}

#[derive(Stays)]
pub(crate) struct Usb {
    selected: usize,
    look: Option<Look>,
    /// What the person wants there. Until they want something, nothing is touched.
    plug: Option<Plug>,
    /// It changed something, also when that is over.
    has_set: bool,
    /// A program is on the cable, and this is what the person wants there instead. Which answer is chosen comes with it.
    taken: Option<(Holder, UsbRow, usize)>,
}

impl Usb {
    const ROWS: usize = ROLES.len() + 5;

    pub fn new(row: usize) -> Self {
        Self { selected: row.min(Self::ROWS - 1), look: None, plug: None, has_set: false, taken: None }
    }

    pub fn asked(asked: &UsbSet) -> Result<Self, ProblemCode> {
        let role = match asked.role {
            UsbRole::Other => return Err(ProblemCode::Invalid),
            UsbRole::OnePort => Role::OnePort,
            UsbRole::TwoPorts => Role::TwoPorts,
            UsbRole::Keyboard => Role::Keyboard,
            UsbRole::OtherId => Role::OtherId,
            UsbRole::LoginKey => Role::LoginKey,
        };
        let plug = Some(Plug { role, is_connected: !asked.is_disconnected, starts: 0, takes_over: false });
        Ok(Self { plug, has_set: true, ..Self::new(0) })
    }

    fn row_at(at: usize) -> UsbRow {
        match at {
            0 => UsbRow::Now,
            1 => UsbRow::Connected,
            2 => UsbRow::StartAgain,
            at @ 3..=5 => UsbRow::Role(at - 3),
            // Beside the keyboard, as on a desk.
            6 => UsbRow::Mouse,
            at @ 7..=8 => UsbRow::Role(at - 4),
            _ => UsbRow::Card,
        }
    }

    /// What is there now, or is about to be.
    fn now(&self) -> Plug {
        self.plug.unwrap_or_else(|| {
            let look = self.look.as_ref();
            let role = look.and_then(|look| look.role).unwrap_or(Role::OnePort);
            Plug { role, is_connected: look.is_none_or(|look| look.is_connected), starts: 0, takes_over: false }
        })
    }

    fn does(&mut self, row: UsbRow) -> Then {
        let now = self.now();
        let plug = match row {
            UsbRow::Now => return STAY,
            UsbRow::Connected => Plug { is_connected: !now.is_connected, ..now },
            UsbRow::StartAgain => Plug { is_connected: true, starts: now.starts.wrapping_add(1), ..now },
            UsbRow::Role(at) => Plug { role: ROLES[at].1, is_connected: true, ..now },
            UsbRow::Card => return Then::Use(Place::Card),
            UsbRow::Mouse => {
                // It takes the cable itself.
                self.plug = None;
                return Then::Go(Route::to("computer.mouse"));
            }
        };
        (self.plug, self.has_set) = (Some(plug), true);
        Then::Here(Change::Keys)
    }

    fn role(&self) -> UsbRole {
        match self.look.as_ref().and_then(|look| look.role) {
            None => UsbRole::Other,
            Some(Role::OnePort) => UsbRole::OnePort,
            Some(Role::TwoPorts) => UsbRole::TwoPorts,
            Some(Role::Keyboard) => UsbRole::Keyboard,
            Some(Role::OtherId) => UsbRole::OtherId,
            Some(Role::LoginKey) => UsbRole::LoginKey,
        }
    }
}

impl Page for Usb {
    fn nature(&self) -> Nature {
        if self.plug.is_some() { at_work(Signal::Working) } else { Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        if let Some((user, _, selected)) = &self.taken {
            let answers = taken_answers(sight);
            let (icon, thing, selected) = (Icon::Usb, Name(user.as_str()), *selected);
            let question = Question { icon, thing, words: "", by: "", answers: &answers, selected };
            return to.view("usb.taken", &View::new(sight.say(IN_USE), Content::Question(question)));
        }
        let Some(look) = &self.look else {
            return to.view("usb", &View::new(sight.say(USB), Content::Loading(sight.say(LOOKING))));
        };
        let state = match look {
            Look { has_cable: false, .. } => Both("No cable", "Sem cabo"),
            Look { is_seen: true, .. } => Both("Sees it", "Está vendo"),
            _ => Both("Does not see it", "Não vê"),
        };
        let now = self.now();
        let has_role = self.plug.is_some() || look.role.is_some();
        let using = Action::press(sight.say(common::USE)).commits();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(match Self::row_at(at) {
                UsbRow::Now => Row::fact(sight.say(Both("Computer", "Computador")), "")
                    .detail(Detail::News(sight.say(state).into())),
                UsbRow::Connected => {
                    let change = Action::press(sight.say(common::CHANGE)).commits();
                    Row::new(sight.say(Both("Connected", "Conectado")), change).detail(Detail::Switch(now.is_connected))
                }
                UsbRow::StartAgain => Row::of(Action::press(sight.say(Both("Reconnect", "Reconectar"))).commits()),
                UsbRow::Role(at) => {
                    let is_it = has_role && ROLES[at].1 == now.role;
                    Row::new(sight.say(ROLES[at].0), using).detail(Detail::Chosen(is_it))
                }
                UsbRow::Card => Row::new(Name(sight.say(CARD)), Action::press(sight.say(common::USE)).sends()),
                UsbRow::Mouse => {
                    let open = Action::press(sight.say(common::OPEN));
                    Row::new(sight.say(Both("Mouse", "Mouse")), open).detail(Detail::More)
                }
            });
        };
        let back = self.plug.map(|_| sight.say(common::STOP));
        let list = List { count: Self::ROWS, selected: self.selected, row: &row, empty: None };
        to.view("usb", &View { back, ..View::new(sight.say(USB), Content::List(list)) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, Options>) -> Then {
        if let Some((_, row, selected)) = &mut self.taken {
            let row = *row;
            if is_ok && *selected == 1 {
                self.taken = None;
                let then = self.does(row);
                if let Some(plug) = &mut self.plug {
                    plug.takes_over = true;
                }
                return then;
            }
            if is_ok || touch == Touch::Press(Key::Back) {
                self.taken = None;
                return Then::Here(Change::Returned);
            }
            *selected = step(*selected, 2, touch);
            return MOVED;
        }
        if self.look.is_none() {
            return STAY;
        }
        if !is_ok {
            self.selected = step(self.selected, Self::ROWS, touch);
            return MOVED;
        }
        let row = Self::row_at(self.selected);
        let user = self.look.as_ref().and_then(|look| look.user.clone()).filter(|_| self.plug.is_none());
        match user {
            // What is opened from here asks that itself.
            Some(user) if !matches!(row, UsbRow::Now | UsbRow::Card | UsbRow::Mouse) => {
                self.taken = Some((user, row, 0));
                Then::Here(Change::Opened)
            }
            _ => self.does(row),
        }
    }

    fn takes_back(&self) -> bool {
        self.taken.is_some()
    }

    fn stop(&mut self) -> Change {
        self.plug = None;
        Change::Keys
    }

    fn what(&self) -> Option<What> {
        Some(self.plug.map_or(What::Cable, What::Usb))
    }

    fn found(&mut self, found: Found, _: &mut Around<'_, '_, Options>) -> Change {
        let Found::Cable(look) = found else { return Change::Stay };
        let is_first = self.look.replace(look).is_none();
        if is_first { Change::Keys } else { Change::Stay }
    }

    fn told(&self) -> JobFound<'_> {
        let look = self.look.as_ref();
        let (has_cable, is_connected, is_seen) =
            look.map_or((false, false, false), |look| (look.has_cable, look.is_connected, look.is_seen));
        let role = self.role();
        if self.has_set {
            return JobFound::UsbSet(UsbSetResult { role, has_cable, is_connected, is_seen });
        }
        let user = look.and_then(|look| look.user.as_ref()).map_or("", Holder::as_str);
        JobFound::UsbLook(UsbLookResult { role, has_cable, is_connected, is_seen, user })
    }

    fn row(&self) -> Option<usize> {
        Some(self.selected)
    }
}

/// A card in its reader, and what the computer asked of it.
#[derive(Stays)]
pub(crate) struct SmartCard {
    slot: Slot,
    has_cable: bool,
    /// One line each: the command, a space, and the answer, all in hexadecimal.
    lines: Lines<2048>,
    /// How many of them there are, and how many there ever were.
    rows: usize,
    count: u32,
    selected: usize,
    open: Option<Scroll>,
}

/// What is in the reader.
#[derive(Clone, PartialEq, Eq, Stays)]
pub(crate) enum Slot {
    Empty,
    Card {
        takes_over: bool,
    },
    /// This program is on the cable, and the person says what they want. Which answer is chosen comes with it.
    Taken(Holder, usize),
}

impl SmartCard {
    pub fn new(slot: Slot) -> Self {
        let lines = Lines::default();
        Self { slot, has_cable: true, lines, rows: 0, count: 0, selected: 0, open: None }
    }

    const fn is_in(&self) -> bool {
        matches!(self.slot, Slot::Card { .. })
    }

    fn line(&self, at: usize) -> Option<(&str, &str)> {
        self.lines.as_str().lines().nth(at)?.split_once(' ')
    }

    /// The last one is to use it again, once it is out.
    fn row_count(&self) -> usize {
        self.rows + usize::from(!self.is_in() && self.rows > 0)
    }

    fn hear(&mut self, exchange: &Exchange) {
        use core::fmt::Write as _;
        let mut line = Text::<128>::default();
        // It has room for the most that is kept of both.
        let mut write = |bytes: &[u8]| bytes.iter().for_each(|byte| _ = write!(line, "{byte:02X}"));
        let more = |bytes: &Bytes| if bytes.is_whole() { "" } else { ".." };
        write(exchange.command.kept());
        let _ = write!(line, "{} ", more(&exchange.command));
        let mut write = |bytes: &[u8]| bytes.iter().for_each(|byte| _ = write!(line, "{byte:02X}"));
        write(exchange.data.kept());
        let _ = write!(line, "{}", more(&exchange.data));
        let mut write = |bytes: &[u8]| bytes.iter().for_each(|byte| _ = write!(line, "{byte:02X}"));
        write(&exchange.status);

        let (is_at_end, before) = (self.selected + 1 >= self.rows, self.rows);
        self.lines.push(line.as_str());
        self.rows = self.lines.as_str().lines().count();
        self.count = self.count.saturating_add(1);
        self.selected = if is_at_end {
            self.rows.saturating_sub(1)
        } else {
            (self.selected + self.rows).saturating_sub(before + 1)
        };
    }

    /// Its class and its instruction.
    fn name(command: &str) -> Text<8> {
        let part = |range: core::ops::Range<usize>| command.get(range).unwrap_or("--");
        Text::from_format(format_args!("{} {}", part(0..2), part(2..4)))
    }
}

impl Page for SmartCard {
    fn nature(&self) -> Nature {
        if self.is_in() { at_work(Signal::Sending) } else { Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        if let Slot::Taken(user, selected) = &self.slot {
            let [keep, take] = taken_answers(sight);
            let answers = [keep, take.sends()];
            let (icon, thing, selected) = (Icon::Usb, Name(user.as_str()), *selected);
            let question = Question { icon, thing, words: "", by: "", answers: &answers, selected };
            return to.view("usb.card.taken", &View::new(sight.say(IN_USE), Content::Question(question)));
        }
        let using = Action::press(sight.say(common::USE)).sends();
        if let (Some(scroll), Some((command, answer))) = (&self.open, self.line(self.selected)) {
            let name = Self::name(command);
            let facts = [
                Fact::new(sight.say(Both("Command", "Comando")), command),
                Fact::new(sight.say(Both("Answer", "Resposta")), answer),
            ];
            let details = Content::Details(Details { facts: &facts, scroll });
            return to.view("usb.card.command", &View::new(Name(name.as_str()), details));
        }
        let name = Name(sight.say(CARD));
        if !self.is_in() && self.rows == 0 {
            let heading = sight.say(Both("Press OK", "Aperte OK"));
            let body =
                sight.say(Both("The Flipper becomes a card and its reader", "O Flipper vira um cartão com leitor"));
            let content = Content::Invite(icon(Icon::Card, heading, body));
            return to.view("usb.card", &View { action: Some(using), ..View::new(name, content) });
        }
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some((command, answer)) = self.line(at) else { return show(Row::new(name, using)) };
            let status = answer.get(answer.len().saturating_sub(4)..).unwrap_or_default();
            let details = Action::press(sight.say(common::DETAILS));
            show(Row::new(Name(Self::name(command).as_str()), details).detail(Detail::News(status.into())));
        };
        let (heading, body) = if self.has_cable {
            (
                Both("The card is in", "O cartão está inserido"),
                Both("Send it commands from a computer", "Mande comandos pelo computador"),
            )
        } else {
            (Both("Plug in the cable", "Ligue o cabo"), Both("", ""))
        };
        let empty = Some(icon(Icon::Card, sight.say(heading), sight.say(body)));
        let list = List { count: self.row_count(), selected: self.selected, row: &row, empty };
        let back = self.is_in().then_some(sight.say(common::STOP));
        to.view("usb.card", &View { back, ..View::new(sight.say(CARD), Content::List(list)) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, Options>) -> Then {
        if let Slot::Taken(_, selected) = &mut self.slot {
            if is_ok && *selected == 1 {
                self.slot = Slot::Card { takes_over: true };
                return Then::Here(Change::Opened);
            }
            if is_ok || touch == Touch::Press(Key::Back) {
                self.slot = Slot::Empty;
                return Then::Here(Change::Returned);
            }
            *selected = step(*selected, 2, touch);
            return MOVED;
        }
        match &self.open {
            Some(_) if touch == Touch::Press(Key::Back) => {
                self.open = None;
                return Then::Here(Change::Returned);
            }
            Some(scroll) => {
                scroll.touch(touch);
                return STAY;
            }
            None => {}
        }
        if !is_ok {
            self.selected = step(self.selected, self.row_count(), touch);
            // The card stays in while the person looks at the rows.
            return if self.is_in() { STAY } else { MOVED };
        }
        if self.selected < self.rows {
            self.open = Some(Scroll::default());
            // What it sent is over once another screen is here.
            self.slot = Slot::Empty;
            return Then::Here(Change::Opened);
        }
        self.slot = Slot::Card { takes_over: false };
        self.selected = self.rows.saturating_sub(1);
        Then::Here(Change::Keys)
    }

    fn takes_back(&self) -> bool {
        self.open.is_some() || matches!(self.slot, Slot::Taken(..))
    }

    fn stop(&mut self) -> Change {
        if self.is_in() {
            self.slot = Slot::Empty;
        }
        Change::Keys
    }

    fn what(&self) -> Option<What> {
        let Slot::Card { takes_over } = self.slot else { return None };
        Some(What::Card { takes_over })
    }

    fn found(&mut self, found: Found, _: &mut Around<'_, '_, Options>) -> Change {
        match found {
            Found::Cable(look) => {
                self.has_cable = look.has_cable;
                match look.user {
                    Some(user) if self.slot == (Slot::Card { takes_over: false }) => {
                        self.slot = Slot::Taken(user, 0);
                        Change::Opened
                    }
                    _ => Change::Stay,
                }
            }
            Found::Exchange(exchange) => {
                self.hear(&exchange);
                Change::Progress
            }
            _ => Change::Stay,
        }
    }

    fn told(&self) -> JobFound<'_> {
        // The last ones that fit in one answer.
        const ANSWER: usize = 896;
        let lines = self.lines.as_str();
        let before = lines.len().saturating_sub(ANSWER);
        let start = if before == 0 { 0 } else { lines[before - 1..].find('\n').map_or(0, |end| before + end) };
        JobFound::CardFollow(CardFollowResult { count: self.count, exchanges: lines.get(start..).unwrap_or_default() })
    }
}

pub(crate) fn scenes(give: &mut Give<'_>) {
    let look =
        |has_cable, is_seen| Look { role: Some(Role::OnePort), has_cable, is_connected: true, is_seen, user: None };
    let usb = |selected, look, plug, taken| Screen::Usb(Usb { look, plug, taken, ..Usb::new(selected) });
    give("looking", Place::Usb, Screen::Usb(Usb::new(0)));
    give("", Place::Usb, usb(0, Some(look(true, true)), None, None));
    give("no-cable", Place::Usb, usb(1, Some(look(false, false)), None, None));
    let plug = Some(Plug { role: Role::Keyboard, is_connected: true, starts: 0, takes_over: false });
    give("changed", Place::Usb, usb(5, Some(Look { role: Some(Role::Keyboard), ..look(true, true) }), plug, None));
    give("smart-card", Place::Usb, usb(9, Some(look(true, true)), None, None));
    let user = Holder::of("Flipper Lab");
    let has_user = Look { user: Some(user.clone()), ..look(true, true) };
    give("", Place::Usb, usb(4, Some(has_user), None, Some((user.clone(), UsbRow::Role(1), 0))));
    give("", Place::Card, Screen::Card(SmartCard::new(Slot::Taken(user, 0))));

    let card = |is_in, commands: &[(&[u8], &[u8], [u8; 2])]| {
        let mut card = SmartCard::new(if is_in { Slot::Card { takes_over: false } } else { Slot::Empty });
        for (command, data, status) in commands {
            let (command, data) = (Bytes::of(command, command.len()), Bytes::of(data, data.len()));
            card.hear(&Exchange { command, data, status: *status });
        }
        card
    };
    let commands: [(&[u8], &[u8], _); 3] = [
        (&[1, 1, 0, 0], &[], [0x90, 0]),
        (&[1, 2, 0, 0, 2], &[0x62, 0x63], [0x90, 0]),
        (&[1, 7, 0, 0], &[], [0x6D, 0]),
    ];
    give("", Place::Card, Screen::Card(card(false, &[])));
    give("in", Place::Card, Screen::Card(card(true, &[])));
    give("without-the-cable", Place::Card, Screen::Card(SmartCard { has_cable: false, ..card(true, &[]) }));
    give("commands", Place::Card, Screen::Card(card(false, &commands)));
    let open = Some(Scroll::default());
    give("", Place::Card, Screen::Card(SmartCard { open, selected: 1, ..card(false, &commands) }));
}
