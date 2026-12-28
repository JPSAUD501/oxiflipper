// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Action, Axis, Battery, Commands, Content, Detail, Details, Dialing, Fact, Found, Graph, Hold, Icon, Journey, Line,
    List, Mark, Message, Name, Pad, Page, Picture, Progress, Question, Row, Side, Status, Tabs, Value, View,
    system::{Prompt, Who},
};
use oxiflipper_ui::{Language, Settings, Shown, words};

use crate::{
    About, Air, BUTTONS, COPIED, Edit, Flows, HEARD, Kept, Kind, Layer, MODES, MORE, NoUpdate, READING, SCRIPTS,
    Screen, Sent, TABS, Thing, can_use, lock, say,
};

const SAMPLES: [u8; 40] = [
    4, 6, 5, 9, 6, 4, 12, 8, 5, 4, 7, 60, 82, 74, 88, 70, 9, 6, 5, 8, 4, 6, 10, 5, 4, 66, 90, 84, 78, 92, 71, 8, 5, 6,
    4, 9, 7, 5, 6, 8,
];

/// None of them has a name of its own, because no program ever reads them.
trait Show {
    fn show(&self, to: &mut Shown<'_>);
}

impl Show for View<'_> {
    fn show(&self, to: &mut Shown<'_>) {
        to.view("", self);
    }
}

impl Show for Prompt<'_> {
    fn show(&self, to: &mut Shown<'_>) {
        to.prompt("", self);
    }
}

/// A script that can go on from where it is.
pub(crate) fn show_paused(language: Language, name: &str, percent: u8, show: &mut dyn FnMut(&View<'_>)) {
    let done = done(language, percent);
    let message = Message {
        picture: Picture::Icon(Icon::Keyboard),
        heading: say(language, "Paused", "Pausado"),
        body: done.as_str(),
        progress: Some(Progress::Paused(percent)),
    };
    // It loses the place, and a key that is pressed only to see the display does not.
    let action = Some(Action::press(say(language, "End", "Encerrar")).commits());
    let right = Some(go_on(language));
    show(&View { action, right, ..View::new(Name(name), Content::Message(message)) });
}

fn go_on(language: Language) -> Action<'static> {
    Action::press(say(language, "Go on", "Continuar")).sends().commits()
}

fn done(language: Language, percent: u8) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("{percent}% done")),
        Language::Portuguese => Line::from_format(format_args!("{percent}% pronto")),
    }
}

/// The made-up screens as they are at one moment.
pub(crate) struct Drawing<'a> {
    pub flows: &'a Flows,
    pub settings: &'a Settings,
}

impl Drawing<'_> {
    fn say(&self, english: &'static str, portuguese: &'static str) -> &'static str {
        say(self.settings.language, english, portuguese)
    }

    fn name(&self, about: About) -> Line {
        self.flows.name_of(about, self.settings.language)
    }

    /// From a list. What opens a gate takes a held key there, and a press goes to the screen of the gate.
    fn action_of(&self, thing: Thing) -> Action<'static> {
        match thing.kind {
            Kind::Gate => Action::hold(self.say("Send", "Enviar")).sends().harmless(),
            Kind::Card => Action::press(self.say("Use", "Usar")).sends(),
            Kind::Tv | Kind::Air => Action::press(self.say("Open", "Abrir")),
        }
    }

    fn send(&self) -> Action<'static> {
        Action::at_once(self.say("Send", "Enviar")).sends()
    }

    fn mode(&self) -> &'static str {
        let (english, portuguese) = MODES[self.flows.mode];
        self.say(english, portuguese)
    }

    fn none_yet(&self) -> Message<'static> {
        Message {
            picture: Picture::Dolphin,
            heading: self.say("None yet", "Nenhum ainda"),
            body: self.say("Read the first", "Leia o primeiro"),
            progress: None,
        }
    }

    fn draw_home(&self, to: &mut Shown<'_>, tab: usize) {
        let (selected, things) = (self.flows.selected_in(tab), self.flows.things(tab));
        let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
            if let Some(thing) = things.get(index) {
                show(Row::new(Name(self.name(About::Thing(*thing)).as_str()), self.action_of(*thing)).icon(thing.icon));
            } else if let (0, Some(kept)) =
                (tab, index.checked_sub(READING.len()).and_then(|at| self.flows.kept.get(at)))
            {
                let (words, icon) = match kept {
                    Kept::Card => (self.say("Card read", "Cartão lido"), Icon::Card),
                    Kept::Parts(_) => (self.say("Unfinished", "Incompleto"), Icon::Card),
                    Kept::Signals(_) => (self.say("Heard", "Ouvidos"), Icon::Radio),
                    Kept::Frequency => (self.say("Frequency", "Frequência"), Icon::Radio),
                };
                show(Row::new(words, Action::press(self.say("Open", "Abrir"))).icon(icon));
            } else {
                let (english, portuguese, icon) = if tab == 0 { READING[index] } else { MORE[index] };
                let name = self.say(english, portuguese);
                show(if tab == 0 {
                    Row::new(name, Action::press(self.say("Read", "Ler"))).icon(icon)
                } else {
                    let row = Row::new(name, Action::press(self.say("Open", "Abrir"))).icon(icon);
                    // The place that a script keeps is found again from here.
                    match self.flows.paused.filter(|_| index == SCRIPTS) {
                        Some(percent) => {
                            let done = Line::from_format(format_args!("{percent}%"));
                            return show(row.detail(Detail::Text(done.as_str().into())));
                        }
                        None => row.detail(Detail::More),
                    }
                });
            }
        };
        let count = self.flows.rows_in(tab);
        // Reading something does not make it a favorite, and the person chooses where to begin.
        let (empty, action) = if tab == 1 {
            let how = self.say("Mark one in its details", "Marque um nos detalhes dele");
            (Message { body: how, ..self.none_yet() }, None)
        } else {
            (self.none_yet(), Some(Action::press(self.say("Read", "Ler"))))
        };
        let is_silent = self.settings.sound == Some(false);
        let title = [
            self.say("Read", "Ler"),
            self.say("Favorites", "Favoritos"),
            self.say("Remotes", "Controles"),
            self.say("Cards", "Cartões"),
            self.say("More", "Mais"),
        ][tab];
        View {
            tabs: Some(Tabs { icons: &TABS, selected: tab }),
            status: Some(Status {
                time: "14:32",
                battery: Battery {
                    charge: Some(self.flows.battery),
                    is_charging: self.flows.is_charging,
                    ..Battery::default()
                },
                marks: if is_silent { &[Mark::Silent] } else { &[] },
                ..Status::default()
            }),
            action,
            ..View::new(title, Content::List(List { count, selected, row: &row, empty: Some(empty) }))
        }
        .show(to);
    }

    pub fn draw(&self, to: &mut Shown<'_>, screen: &Screen) {
        let icon = |icon, heading, body| Message { picture: Picture::Icon(icon), heading, body, progress: None };
        let view = |title, content| View::new(title, content);
        let named = |name, content| View::new(Name(name), content);
        let stop = Some(self.say("Stop", "Parar"));
        let keep = |label| Some(Action::press(label));
        let more = Some(self.say("Details", "Detalhes"));
        match screen {
            Screen::Home { tab } => self.draw_home(to, *tab),
            Screen::Thing(thing) => View {
                more,
                action: Some(if thing.kind == Kind::Gate { self.send() } else { self.action_of(*thing) }),
                ..named(self.name(About::Thing(*thing)).as_str(),
                    Content::Invite(icon(
                        thing.icon,
                        self.say("Press OK", "Aperte OK"),
                        if thing.kind == Kind::Card {
                            self.say("Then hold it to the reader", "E encoste no leitor")
                        } else {
                            self.say("It sends while you hold it", "Envia enquanto segura")
                        },
                    )),
                )
            }
            .show(to),
            Screen::Sending(about) => named(self.name(*about).as_str(),
                Content::Message(Message {
                    picture: Picture::Emitting(about.icon()),
                    ..icon(about.icon(), self.say("Sending", "Enviando"), self.say("Let go of OK to stop", "Solte OK para parar"))
                }),
            )
            .show(to),
            Screen::Sent(about) => {
                let message = icon(Icon::Check, self.say("Sent", "Enviado"), "");
                View { action: Some(self.send()), more, ..named(self.name(*about).as_str(), Content::Message(message)) }
                    .show(to);
            }
            Screen::Tv { thing, layer, pressed, .. } => {
                let pressed = *pressed;
                let pad = match layer {
                    Layer::Volume => Pad {
                        vertical: Axis::Adjust("Volume"),
                        horizontal: Axis::Adjust(self.say("CH", "Canal")),
                        center: Action::press(self.say("More", "Mais")),
                        pressed,
                    },
                    Layer::More => Pad {
                        vertical: Axis::Pair(Some(Side::once(self.say("Power", "Liga/desl."))), Some(Side::shows(self.say("Arrows", "Setas")))),
                        horizontal: Axis::Pair(Some(Side::once(self.say("Mute", "Mudo"))), Some(Side::once(self.say("Input", "Fonte")))),
                        center: Action::press(self.say("All", "Tudo")),
                        pressed,
                    },
                    Layer::Arrows => Pad {
                        vertical: Axis::Pair(Some(Side::repeated(self.say("Up", "Cima"))), Some(Side::repeated(self.say("Down", "Baixo")))),
                        horizontal: Axis::Pair(Some(Side::repeated(self.say("Left", "Esq."))), Some(Side::repeated(self.say("Right", "Dir.")))),
                        center: Action::at_once("OK").sends(),
                        pressed,
                    },
                };
                named(self.name(About::Thing(*thing)).as_str(), Content::Pad(pad)).show(to);
            }
            Screen::Buttons { thing, selected, sent } => {
                let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let Some((english, portuguese)) = BUTTONS.get(index) else {
                        return show(Row::of(Action::press(self.say("Details", "Detalhes"))));
                    };
                    let row = Row::new(Name(self.say(english, portuguese)), self.send());
                    show(row.detail(Detail::Chosen(*sent != Sent::Nothing && index == *selected)));
                };
                let list = List { count: BUTTONS.len() + 1, selected: *selected, row: &row, empty: None };
                named(self.name(About::Thing(*thing)).as_str(), Content::Menu(list)).show(to);
            }
            Screen::Air { thing, pressed } => {
                let number = Line::from_format(format_args!("{}°", self.flows.temperature));
                let fan = [
                    self.say("Low", "Fraco"),
                    self.say("Medium", "Médio"),
                    self.say("High", "Forte"),
                ][self.flows.fan];
                let facts = [
                    Fact::new(self.say("Mode", "Modo"), self.mode()),
                    Fact { sideways: true, ..Fact::new(self.say("Fan", "Vento"), fan) },
                ];
                let state = match self.flows.air {
                    Air::Nothing => "",
                    Air::On => self.say("Sent", "Enviado"),
                    Air::Off => self.say("Sent: off", "Enviado: desligar"),
                };
                let value = Value { number: number.as_str(), facts: &facts, state, is_off: matches!(self.flows.air, Air::Off), sends: true, pressed: *pressed };
                View { action: keep(self.say("More", "Mais")), ..named(self.name(About::Thing(*thing)).as_str(), Content::Value(value)) }
                    .show(to);
            }
            Screen::AirMore { thing, selected, is_sent } => {
                let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(match index {
                        // It never answers, so nobody but the person knows whether it is on.
                        0 | 1 => {
                            let turn = [self.say("Turn off", "Desligar"), self.say("Turn on", "Ligar")][index];
                            // Another mode turns it on as well, and this says so.
                            let is_chosen = *is_sent && (index == 0) == (self.flows.air == Air::Off);
                            Row::of(Action::at_once(turn).sends()).detail(Detail::Chosen(is_chosen))
                        }
                        2 => Row::new(self.say("Mode", "Modo"), Action::at_once(self.say("Change", "Mudar")).sends())
                            .detail(Detail::Choice(self.mode().into())),
                        _ => Row::of(Action::press(self.say("Details", "Detalhes"))),
                    });
                };
                let list = List { count: 4, selected: *selected, row: &row, empty: None };
                named(self.name(About::Thing(*thing)).as_str(), Content::Menu(list)).show(to);
            }
            Screen::Card(about) => {
                let picture = about.icon();
                let words = icon(picture, self.say("On", "Ativo"), self.say("Hold it to the reader", "Encoste no leitor"));
                let content = Content::Message(Message { picture: Picture::Emitting(picture), ..words });
                let more = more.filter(|_| matches!(about, About::Thing(_)));
                View { back: stop, more, ..named(self.name(*about).as_str(), content) }.show(to);
            }
            Screen::Hold => View {
                back: stop,
                ..view(
                    self.say("Read a card", "Ler cartão"),
                    Content::Message(Message {
                        picture: Picture::Holding(Hold::Card),
                        ..icon(
                            Icon::Card,
                            self.say("Hold a card", "Encoste o cartão"),
                            self.say("To the back", "Atrás do aparelho"),
                        )
                    }),
                )
            }
            .show(to),
            Screen::Reading { parts } | Screen::Stopped { parts } => {
                let done = match self.settings.language {
                    Language::English => Line::from_format(format_args!("{parts} of 16 parts")),
                    Language::Portuguese => Line::from_format(format_args!("{parts} de 16 partes")),
                };
                let percent = (u32::from(*parts) * 100 / 16) as u8;
                let message = |heading, progress| {
                    Content::Message(Message { progress: Some(progress), ..icon(Icon::Card, heading, done.as_str()) })
                };
                if let Screen::Stopped { .. } = screen {
                    let words = message(self.say("Stopped", "Parado"), Progress::Paused(percent));
                    let stopped = view(self.say("Read a card", "Ler cartão"), words);
                    View { action: keep(self.say("Go on", "Continuar")), ..stopped }.show(to);
                } else {
                    let words = message(self.say("Hold it still", "Não tire o cartão"), Progress::Known(percent));
                    View { back: stop, ..view(self.say("Reading", "Lendo"), words) }.show(to);
                }
            }
            Screen::Found { about, selected } => {
                let (title, icon, using) = if *about == About::Read {
                    let using = Action::press(self.say("Use", "Usar")).sends();
                    (self.say("Card read", "Cartão lido"), Icon::Card, using)
                } else {
                    (self.say("Signal heard", "Sinal ouvido"), Icon::Radio, self.send())
                };
                let actions = [
                    Action::press(self.say("Save", "Salvar")),
                    using,
                    Action::press(self.say("Details", "Detalhes")),
                ];
                let name = self.name(*about);
                let found = Found { icon, thing: Name(name.as_str()), actions: &actions, selected: *selected };
                view(title, Content::Found(found)).show(to);
            }
            Screen::Names { about, selected } => {
                let names = about.names();
                let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(if let Some((english, portuguese, icon)) = names.get(index) {
                        // The name that it gets, which has a number when there is one like it.
                        let name = self.flows.free_name(self.say(english, portuguese), *about);
                        return show(Row::new(Name(name.as_str()), Action::press(self.say("Save", "Salvar")).commits()).icon(*icon));
                    } else {
                        Row::of(Action::press(self.say("Type it", "Digitar"))).icon(Icon::Pencil)
                    });
                };
                let list = List { count: names.len() + 1, selected: *selected, row: &row, empty: None };
                view(self.say("Save as", "Salvar como"), Content::List(list)).show(to);
            }
            Screen::Typing { .. } | Screen::Password | Screen::Hex => {
                let title = match screen {
                    Screen::Password => self.say("Password", "Senha"),
                    Screen::Hex => "UID",
                    _ => self.say("Name", "Nome"),
                };
                let words = Commands {
                    save: self.say("Save", "Salvar"),
                    space: self.say("Space", "Espaço"),
                    erase: self.say("Delete", "Apagar"),
                    all: self.say("All", "Tudo"),
                    taken: self.say("Name in use", "Nome em uso"),
                };
                view(title, Content::Keyboard { keyboard: &self.flows.keyboard, words }).show(to);
            }
            Screen::Deleted { name } => {
                let message = icon(Icon::Check, self.say("Deleted", "Apagado"), "");
                named(name.as_str(), Content::Message(message)).show(to);
            }
            Screen::Saved { about, is_new } => {
                let (heading, body) = match about {
                    _ if !is_new => (self.say("Renamed", "Renomeado"), ""),
                    About::Thing(Thing { kind: Kind::Card, .. }) => {
                        (self.say("Saved", "Salvo"), self.say("It is in Cards", "Está em Cartões"))
                    }
                    _ => (self.say("Saved", "Salvo"), self.say("It is in Remotes", "Está em Controles")),
                };
                named(self.name(*about).as_str(), Content::Message(icon(Icon::Check, heading, body))).show(to);
            }
            Screen::Facts { about, scroll } => {
                let card = [
                    Fact::new(self.say("Type", "Tipo"), "Mifare Classic 1K"),
                    Fact::new("UID", "04 A2 3F 1B"),
                    Fact::new(self.say("Parts", "Partes"), self.say("16 of 16", "16 de 16")),
                    Fact::new(self.say("Keys", "Chaves"), self.say("32 of 32", "32 de 32")),
                    Fact::new("ATQA", "00 04"),
                    Fact::new("SAK", "08"),
                    Fact::new(self.say("Read", "Lido"), "24/12 14:32"),
                ];
                let (protocol, _, code) = match about {
                    About::Signal(index) | About::Thing(Thing { heard: Some(index), .. }) => HEARD[*index],
                    _ => HEARD[2],
                };
                let radio = [
                    Fact::new(self.say("Type", "Tipo"), protocol),
                    Fact::new(self.say("Frequency", "Frequência"), "433.92 MHz"),
                    Fact::new(self.say("Code", "Código"), code),
                    Fact::new(self.say("Read", "Lido"), "24/12 14:32"),
                ];
                let infrared = [
                    Fact::new(self.say("Type", "Tipo"), self.say("Infrared", "Infravermelho")),
                    Fact::new(self.say("Buttons", "Botões"), "24"),
                    Fact::new(self.say("Size", "Tamanho"), "2 KB"),
                ];
                let heard = [
                    Fact::new(self.say("Type", "Tipo"), protocol),
                    Fact::new(self.say("Frequency", "Frequência"), "433.92 MHz"),
                    Fact::new(self.say("Code", "Código"), code),
                    Fact::new(self.say("Heard", "Ouvido"), "14:32"),
                ];
                let facts = match about {
                    About::Signal(_) => &heard[..],
                    About::Read | About::Thing(Thing { kind: Kind::Card, .. }) => &card[..],
                    About::Thing(Thing { kind: Kind::Gate, .. }) => &radio,
                    About::Thing(_) => &infrared,
                };
                let action = if let About::Read | About::Signal(_) = about { self.say("Save", "Salvar") } else { self.say("Edit", "Editar") };
                View {
                    action: keep(action),
                    ..named(self.name(*about).as_str(), Content::Details(Details { facts, scroll }))
                }
                .show(to);
            }
            Screen::Edit { about, selected } => {
                let rows = self.flows.edits(*about);
                let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(match (rows[index], about) {
                        (Edit::Favorite, About::Thing(thing)) => {
                            Row::new(self.say("Favorite", "Favorito"), Action::press(self.say("Change", "Mudar")))
                                .icon(Icon::Star)
                                .detail(Detail::Switch(self.flows.place_of(*thing).is_some()))
                        }
                        (Edit::Move, _) => Row::of(Action::press(self.say("Move", "Mover"))).icon(Icon::Move),
                        (Edit::Delete, _) => Row::of(Action::press(self.say("Delete", "Apagar"))).icon(Icon::Trash),
                        _ => Row::of(Action::press(self.say("Rename", "Renomear"))).icon(Icon::Pencil),
                    });
                };
                let list = List { count: rows.len(), selected: *selected, row: &row, empty: None };
                named(self.name(*about).as_str(), Content::Menu(list)).show(to);
            }
            Screen::Move { thing, .. } => {
                let selected = self.flows.place_of(*thing).unwrap_or(0);
                let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let thing = self.flows.favorites[index];
                    let name = self.name(About::Thing(thing));
                    let row = Row::new(Name(name.as_str()), Action::press(self.say("Drop", "Soltar"))).icon(thing.icon);
                    show(if index == selected { row.detail(Detail::Carried) } else { row });
                };
                let list = List { count: self.flows.favorites.len(), selected, row: &row, empty: None };
                view(self.say("Move", "Mover"), Content::List(list)).show(to);
            }
            Screen::Delete { about, selected } => {
                let answers = [
                    Action::press(self.say("Keep", "Manter")),
                    Action::press(self.say("Delete", "Apagar")),
                ];
                let name = self.name(*about);
                let thing = Name(name.as_str());
                view(
                    self.say("Delete for good?", "Apagar de vez?"),
                    Content::Question(Question { icon: Icon::Trash, thing, words: "", by: "", answers: &answers, selected: *selected }),
                )
                .show(to);
            }
            Screen::Moved => View {
                action: keep(self.say("Try again", "Repetir")),
                ..view(
                    self.say("Read a card", "Ler cartão"),
                    Content::Message(icon(
                        Icon::Warning,
                        self.say("The card moved", "O cartão mexeu"),
                        self.say("Hold it still and try again", "Deixe parado e tente de novo"),
                    )),
                )
            }
            .show(to),
            Screen::NoCard => view(
                self.say("Files", "Arquivos"),
                Content::Message(icon(
                    Icon::SdCard,
                    self.say("No SD card", "Sem cartão SD"),
                    self.say("Put one in to save things", "Coloque um para salvar"),
                )),
            )
            .show(to),
            Screen::LowBattery => view(
                self.say("Battery", "Bateria"),
                Content::Message(icon(
                    Icon::Warning,
                    self.say("Battery low", "Bateria fraca"),
                    self.say("Plug it in", "Ligue na tomada"),
                )),
            )
            .show(to),
            Screen::LongName(_) => View {
                action: keep(self.say("New name", "Novo nome")),
                ..view(
                    self.say("Rename", "Renomear"),
                    Content::Message(icon(
                        Icon::Pencil,
                        self.say("Name too long", "Nome longo demais"),
                        self.say("It cannot be changed, only typed again", "Não dá para mudar, só digitar de novo"),
                    )),
                )
            }
            .show(to),
            Screen::Empty => View {
                ..view(
                    self.say("Games", "Jogos"),
                    Content::Message(Message { body: self.say("Copy them to the SD card", "Copie para o cartão SD"), ..self.none_yet() }),
                )
            }
            .show(to),
            Screen::Settings { selected } => self.draw_settings(to, *selected),
            Screen::Files { selected } => {
                let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(Row::new(Name(self.name(About::Thing(self.flows.files[index])).as_str()), Action::press(self.say("Open", "Abrir"))));
                };
                let list = List { count: self.flows.files.len(), selected: *selected, row: &row, empty: Some(self.none_yet()) };
                view(self.say("Files", "Arquivos"), Content::List(list)).show(to);
            }
            Screen::Live { selected, count, is_on } => {
                let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let Some((_, strength, _)) = HEARD.get(index).copied().filter(|_| index < *count) else {
                        return show(Row::of(Action::press(self.say("Listen more", "Ouvir mais"))));
                    };
                    let open = Action::press(self.say("Open", "Abrir"));
                    let (about, detail) = match self.flows.saved_as(index) {
                        Some(thing) => (About::Thing(thing), Detail::Chosen(true)),
                        None => (About::Signal(index), Detail::Strength(strength)),
                    };
                    show(Row::new(Name(self.name(about).as_str()), open).detail(detail));
                };
                let empty = Message {
                    picture: Picture::Receiving(Icon::Radio),
                    ..icon(
                        Icon::Radio,
                        self.say("Press the remote", "Aperte o controle"),
                        self.say("Close to here", "Aqui perto"),
                    )
                };
                let (title, back) = if *is_on {
                    (self.say("Listening 433.92", "Ouvindo 433.92"), stop)
                } else {
                    (self.say("Heard at 433.92", "Ouvido em 433.92"), None)
                };
                let count = *count + usize::from(!*is_on);
                let list = List { count, selected: *selected, row: &row, empty: Some(empty) };
                View { back, ..view(title, Content::List(list)) }.show(to);
            }
            Screen::Frequency => {
                let (action, note) = if can_use(&self.flows.dial) {
                    (keep(self.say("Use", "Usar")), "")
                } else {
                    (None, self.say("Out of reach for this radio", "Este rádio não alcança"))
                };
                let dialing = Dialing { dial: &self.flows.dial, unit: "MHz", note };
                View { action, ..view(self.say("Frequency", "Frequência"), Content::Dial(dialing)) }.show(to);
            }
            Screen::Spectrum { is_on, .. } => {
                let graph = Content::Graph(Graph { number: "433.92", unit: "MHz", samples: &SAMPLES, threshold: 45, marks: None });
                if *is_on {
                    View { back: stop, ..view(self.say("Signals", "Sinais"), graph) }
                } else {
                    View {
                        action: keep(self.say("Listen", "Ouvir")),
                        right: keep(self.say("Go on", "Continuar")),
                        ..view(self.say("Strongest signal", "Sinal mais forte"), graph)
                    }
                }
                .show(to);
            }
            Screen::Script { scroll } => View {
                action: Some(Action::press(self.say("Run", "Rodar")).sends().commits()),
                ..named("demo.txt",
                    Content::Page(Page::new("REM Hello\nDELAY 500\nGUI r\nDELAY 200\nSTRING notepad\nENTER\nDELAY 500\nSTRING Hello from a dolphin\nENTER", scroll)),
                )
            }
            .show(to),
            Screen::Running { percent } | Screen::Paused { percent } => {
                let done = done(self.settings.language, *percent);
                let message = |heading, progress| Message {
                    progress: Some(progress),
                    ..icon(Icon::Keyboard, heading, done.as_str())
                };
                let end = Action::press(self.say("End", "Encerrar"));
                if let Screen::Paused { .. } = screen {
                    show_paused(self.settings.language, "demo.txt", *percent, &mut |view| view.show(to));
                } else {
                    let picture = Picture::Emitting(Icon::Keyboard);
                    let content = Content::Message(Message { picture, ..message(self.say("Typing", "Digitando"), Progress::Known(*percent)) });
                    let pause = self.say("Pause", "Pausar");
                    let (back, right) = (Some(pause), Some(Action::press(pause)));
                    View { action: Some(end), back, right, ..named("demo.txt", content) }.show(to);
                }
            }
            Screen::Searching => View {
                back: stop,
                ..view(
                    self.say("TV remote", "Controle de TV"),
                    Content::Message(Message {
                        picture: Picture::Receiving(Icon::Remote),
                        ..icon(
                            Icon::Remote,
                            self.say("Point and press", "Aponte e aperte"),
                            self.say("Any key", "Qualquer botão"),
                        )
                    }),
                )
            }
            .show(to),
            Screen::Checking => View {
                back: stop,
                ..view(self.say("Update", "Atualização"), Content::Loading(self.say("Looking for a new version", "Procurando uma versão nova")))
            }
            .show(to),
            Screen::Update => View {
                action: Some(Action::press(self.say("Install", "Instalar")).commits()),
                more: Some(self.say("What is new", "Novidades")),
                ..view(
                    self.say("Update", "Atualização"),
                    Content::Message(icon(
                        Icon::Update,
                        "Oxiflipper 1.3",
                        self.say("It takes a minute", "Leva um minuto"),
                    )),
                )
            }
            .show(to),
            Screen::NoUpdate(why) => {
                let (action, picture, heading, body) = match why {
                    NoUpdate::Newest => (
                        None,
                        Icon::Check,
                        self.say("Up to date", "Tudo em dia"),
                        self.say("1.3 is the newest", "A 1.3 é a mais nova"),
                    ),
                    NoUpdate::Battery => (
                        Some(Action::press(self.say("Try again", "Repetir")).commits()),
                        Icon::Warning,
                        self.say("Battery too low", "Pouca bateria"),
                        self.say("Plug it in to install", "Ligue na tomada para instalar"),
                    ),
                    NoUpdate::Stopped => (
                        Some(Action::press(self.say("Install", "Instalar")).commits()),
                        Icon::Update,
                        self.say("Copy stopped", "Cópia parada"),
                        self.say("Nothing has changed", "Nada mudou"),
                    ),
                    NoUpdate::Copy => (
                        Some(Action::press(self.say("Try again", "Repetir")).commits()),
                        Icon::Warning,
                        self.say("The copy failed", "A cópia falhou"),
                        self.say("Check the SD card", "Veja o cartão SD"),
                    ),
                };
                let message = Content::Message(icon(picture, heading, body));
                View { action, ..view(self.say("Update", "Atualização"), message) }.show(to);
            }
            Screen::News { scroll } => {
                let text = self.say(
                    "A badge is used with one press.\nA script goes on from where it stopped.\nThe dolphin leaps when the device starts.",
                    "O crachá é usado com um toque.\nUm script continua de onde parou.\nO golfinho salta quando o aparelho liga.",
                );
                view("Oxiflipper 1.3", Content::Page(Page::new(text, scroll))).show(to);
            }
            Screen::Updating { percent } => {
                let journey = |heading, body| Content::Journey(Journey { heading, body, percent: *percent });
                let title = self.say("Update", "Atualização");
                if *percent < COPIED {
                    let copying = journey(self.say("Copying", "Copiando"), "");
                    View { back: stop, ..view(title, copying) }.show(to);
                } else {
                    let keep_on = self.say("Do not turn it off", "Não desligue");
                    view(title, journey(self.say("Installing", "Instalando"), keep_on)).show(to);
                }
            }
            Screen::Updated => View {
                action: keep(self.say("Close", "Fechar")),
                ..view(
                    "Oxiflipper 1.3",
                    Content::Message(Message {
                        picture: Picture::Dolphin,
                        ..icon(Icon::Check, self.say("Updated", "Atualizado"), self.say("Everything is as it was", "Está tudo como antes"))
                    }),
                )
            }
            .show(to),
            Screen::Language { selected } => {
                let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let name = Language::ALL[index].name();
                    let choose = Action::press(self.say("Use", "Usar"));
                    show(Row::new(name, choose).detail(Detail::Chosen(Language::ALL[index] == self.settings.language)));
                };
                let list = List { count: 2, selected: *selected, row: &row, empty: None };
                view(self.say("Language", "Idioma"), Content::List(list)).show(to);
            }
            Screen::Prompt => Prompt {
                who: Who::Mod(self.say("Weather", "Clima")),
                what: self.say("Let it always listen to the radio?", "Deixar sempre ouvir o rádio?"),
                no: self.say("No", "Não"),
                yes: Action::hold(self.say("Allow", "Permitir")),
            }
            .show(to),
            Screen::Login => Prompt {
                who: Who::Site("github.com"),
                what: self.say("wants you to log in", "pede para entrar"),
                no: self.say("No", "Não"),
                yes: Action::press(self.say("Log in", "Entrar")),
            }
            .show(to),
            Screen::Allowed { is_login } => {
                let (title, body) = if *is_login {
                    ("github.com", self.say("Go on at the computer", "Continue no computador"))
                } else {
                    (self.say("Weather", "Clima"), self.say("It can always listen to the radio", "Sempre pode ouvir o rádio"))
                };
                named(title, Content::Message(icon(Icon::Check, self.say("Allowed", "Permitido"), body))).show(to);
            }
            Screen::Expired => {
                let body = self.say("The computer did not wait", "O computador não esperou");
                named("github.com", Content::Message(icon(Icon::Clock, self.say("Expired", "Expirou"), body)))
                    .show(to);
            }
            Screen::Welcome => View {
                action: keep(self.say("Start", "Começar")),
                ..view(
                    "Oxiflipper",
                    Content::Message(Message {
                        picture: Picture::Dolphin,
                        ..icon(Icon::Star, self.say("Hello", "Olá"), self.say("Let us set it up", "Vamos preparar tudo"))
                    }),
                )
            }
            .show(to),
            Screen::Shortcuts => View {
                action: keep(self.say("Got it", "Entendi")),
                ..view(
                    self.say("Wherever you are", "Em qualquer tela"),
                    Content::Message(icon(
                        Icon::Lock,
                        self.say("Hold Back", "Segure Voltar"),
                        self.say("To lock, turn or silence", "Bloqueia, gira e silencia"),
                    )),
                )
            }
            .show(to),
            Screen::Finished => View {
                action: keep(self.say("Close", "Fechar")),
                ..named(
                    "demo.txt",
                    Content::Message(Message {
                        picture: Picture::Dolphin,
                        ..icon(Icon::Check, self.say("Finished", "Terminou"), self.say("It ran to the end", "Rodou até o fim"))
                    }),
                )
            }
            .show(to),
        }
    }

    fn draw_settings(&self, to: &mut Shown<'_>, selected: usize) {
        let language = self.settings.language;
        let minutes = ["1 min", "5 min", self.say("Never", "Nunca")][lock(self.settings)];
        let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
            let (open, change) = (Action::press(self.say("Open", "Abrir")), Action::press(self.say("Change", "Mudar")));
            show(match index {
                0 => Row::new(self.say("Language", "Idioma"), open).detail(Detail::More),
                1 => Row::new(words::GRIP.of(language), change)
                    .detail(Detail::Choice(words::turn(self.settings.turn).of(language).into())),
                2 => Row::new(self.say("Lock", "Bloqueio"), change).detail(Detail::Choice(minutes.into())),
                3 => Row::new(self.say("Sound", "Som"), change)
                    .detail(Detail::Switch(self.settings.sound.unwrap_or_default())),
                4 => Row::new("Bluetooth", change).detail(Detail::Switch(self.flows.bluetooth)),
                _ => Row::new(self.say("Update", "Atualização"), open).detail(Detail::More),
            });
        };
        let list = List { count: 6, selected, row: &row, empty: None };
        View::new(self.say("Settings", "Ajustes"), Content::List(list)).show(to);
    }
}
