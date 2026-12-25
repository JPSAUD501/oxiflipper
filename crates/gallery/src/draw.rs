// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Action, Axis, Canvas, Commands, Content, Detail, Details, Dialing, Fact, Graph, Icon, Line, List, Message, Name,
    Pad, Page, Picture, Progress, Question, Row, Side, Status, Tabs, Value, View,
    brand::MARK,
    system::{Prompt, Who},
};
use oxiflipper_ui::{Language, Settings};

use crate::{
    About, Air, BUTTONS, Edit, Flows, HEARD, Kept, Kind, Layer, MODES, MORE, READING, Screen, TABS, Thing, can_use,
    lock, say,
};

const SAMPLES: [u8; 40] = [
    4, 6, 5, 9, 6, 4, 12, 8, 5, 4, 7, 60, 82, 74, 88, 70, 9, 6, 5, 8, 4, 6, 10, 5, 4, 66, 90, 84, 78, 92, 71, 8, 5, 6,
    4, 9, 7, 5, 6, 8,
];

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

    fn action_of(&self, thing: Thing) -> Action<'static> {
        match thing.kind {
            Kind::Gate => Action::hold(self.say("Send", "Enviar")).sends(),
            Kind::Card => Action::hold(self.say("Use", "Usar")).sends(),
            Kind::Tv | Kind::Air => Action::press(self.say("Open", "Abrir")),
        }
    }

    fn action_on(&self, about: About) -> Action<'static> {
        match about {
            About::Thing(thing) => self.action_of(thing),
            _ => Action::hold(self.say("Send", "Enviar")).sends(),
        }
    }

    fn mode(&self) -> &'static str {
        let (english, portuguese) = MODES[self.flows.mode];
        self.say(english, portuguese)
    }

    fn none_yet(&self) -> Message<'static> {
        Message {
            picture: Picture::Large(&MARK),
            heading: self.say("None yet", "Nenhum ainda"),
            body: self.say("Read the first", "Leia o primeiro"),
            progress: None,
        }
    }

    fn draw_home(&self, canvas: &mut Canvas<'_>, tab: usize) {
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
                    Row::new(name, Action::press(self.say("Open", "Abrir"))).icon(icon).detail(Detail::More)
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
                battery: self.flows.battery,
                charging: self.flows.is_charging,
                is_silent,
            }),
            action,
            ..View::new(title, Content::List(List { count, selected, row: &row, empty: Some(empty) }))
        }
        .draw(canvas);
    }

    pub fn draw(&self, canvas: &mut Canvas<'_>, screen: &Screen) {
        let icon = |icon, heading, body| Message { picture: Picture::Icon(icon), heading, body, progress: None };
        let view = |title, content| View::new(title, content);
        let named = |name, content| View::new(Name(name), content);
        let stop = Some(self.say("Stop", "Parar"));
        let keep = |label| Some(Action::press(label));
        let more = Some(self.say("Details", "Detalhes"));
        match screen {
            Screen::Home { tab } => self.draw_home(canvas, *tab),
            Screen::Thing(thing) => View {
                more,
                action: Some(self.action_of(*thing)),
                ..named(self.name(About::Thing(*thing)).as_str(),
                    Content::Invite(icon(
                        thing.icon,
                        self.say("Hold OK", "Segure OK"),
                        if thing.kind == Kind::Card {
                            self.say("Then hold it to the reader", "E encoste no leitor")
                        } else {
                            self.say("It sends while you hold it", "Envia enquanto segura")
                        },
                    )),
                )
            }
            .draw(canvas),
            Screen::Sending(about) => named(self.name(*about).as_str(),
                Content::Message(Message {
                    picture: Picture::Emitting(about.icon()),
                    ..icon(about.icon(), self.say("Sending", "Enviando"), self.say("Let go of OK to stop", "Solte OK para parar"))
                }),
            )
            .draw(canvas),
            Screen::Sent(about) => {
                let message = icon(Icon::Check, self.say("Sent", "Enviado"), "");
                View { action: Some(self.action_on(*about)), ..named(self.name(*about).as_str(), Content::Message(message)) }
                    .draw(canvas);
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
                        center: Action::press("OK").sends(),
                        pressed,
                    },
                };
                named(self.name(About::Thing(*thing)).as_str(), Content::Pad(pad)).draw(canvas);
            }
            Screen::Buttons { thing, selected, is_sent } => {
                let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let Some((english, portuguese)) = BUTTONS.get(index) else {
                        return show(Row::of(Action::press(self.say("Details", "Detalhes"))));
                    };
                    let row = Row::new(Name(self.say(english, portuguese)), Action::press(self.say("Send", "Enviar")).sends());
                    show(row.detail(Detail::Chosen(*is_sent && index == *selected)));
                };
                let list = List { count: BUTTONS.len() + 1, selected: *selected, row: &row, empty: None };
                named(self.name(About::Thing(*thing)).as_str(), Content::Menu(list)).draw(canvas);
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
                    Air::On => self.say("Sent: on", "Enviado: ligar"),
                    Air::Off => self.say("Sent: off", "Enviado: desl."),
                };
                let value = Value { number: number.as_str(), facts: &facts, state, sends: true, pressed: *pressed };
                View { action: keep(self.say("More", "Mais")), ..named(self.name(About::Thing(*thing)).as_str(), Content::Value(value)) }
                    .draw(canvas);
            }
            Screen::AirMore { thing, selected, is_sent } => {
                let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(match index {
                        // It never answers, so nobody but the person knows whether it is on.
                        0 | 1 => {
                            let turn = [self.say("Turn off", "Desligar"), self.say("Turn on", "Ligar")][index];
                            // Another mode turns it on as well, and this says so.
                            let is_chosen = *is_sent && (index == 0) == (self.flows.air == Air::Off);
                            Row::of(Action::press(turn).sends()).detail(Detail::Chosen(is_chosen))
                        }
                        2 => Row::new(self.say("Mode", "Modo"), Action::press(self.say("Change", "Mudar")).sends())
                            .detail(Detail::Choice(self.mode().into())),
                        _ => Row::of(Action::press(self.say("Details", "Detalhes"))),
                    });
                };
                let list = List { count: 4, selected: *selected, row: &row, empty: None };
                named(self.name(About::Thing(*thing)).as_str(), Content::Menu(list)).draw(canvas);
            }
            Screen::Card(about) => {
                let picture = about.icon();
                let words = icon(picture, self.say("On", "Ativo"), self.say("Hold it to the reader", "Encoste no leitor"));
                let content = Content::Message(Message { picture: Picture::Emitting(picture), ..words });
                View { back: stop, ..named(self.name(*about).as_str(), content) }.draw(canvas);
            }
            Screen::Hold => View {
                back: stop,
                ..view(
                    self.say("Read a card", "Ler cartão"),
                    Content::Message(Message {
                        progress: Some(Progress::Unknown),
                        ..icon(
                            Icon::Card,
                            self.say("Hold a card", "Encoste o cartão"),
                            self.say("To the back", "Atrás do aparelho"),
                        )
                    }),
                )
            }
            .draw(canvas),
            Screen::Reading { parts } | Screen::Stopped { parts } => {
                let done = match self.settings.language {
                    Language::English => Line::from_format(format_args!("{parts} of 16 parts")),
                    Language::Portuguese => Line::from_format(format_args!("{parts} de 16 partes")),
                };
                let progress = Some(Progress::Known((u32::from(*parts) * 100 / 16) as u8));
                let message = |heading| Content::Message(Message { progress, ..icon(Icon::Card, heading, done.as_str()) });
                if let Screen::Stopped { .. } = screen {
                    let stopped = view(self.say("Read a card", "Ler cartão"), message(self.say("Stopped", "Parado")));
                    View { action: keep(self.say("Go on", "Continuar")), ..stopped }.draw(canvas);
                } else {
                    let reading = message(self.say("Hold it still", "Não tire o cartão"));
                    View { back: stop, ..view(self.say("Reading", "Lendo"), reading) }.draw(canvas);
                }
            }
            Screen::Found { about, selected } => {
                let (title, icon, using) = if *about == About::Read {
                    (self.say("Card read", "Cartão lido"), Icon::Card, self.say("Use", "Usar"))
                } else {
                    (self.say("Signal heard", "Sinal ouvido"), Icon::Radio, self.say("Send", "Enviar"))
                };
                let answers = [
                    Action::press(self.say("Save", "Salvar")),
                    Action::hold(using).sends(),
                    Action::press(self.say("Details", "Detalhes")),
                ];
                let name = self.name(*about);
                let question = Question { icon, thing: Name(name.as_str()), answers: &answers, selected: *selected };
                view(title, Content::Question(question)).draw(canvas);
            }
            Screen::Names { about, selected } => {
                let names = about.names();
                let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(if let Some((english, portuguese, icon)) = names.get(index) {
                        // The name that it gets, which has a number when there is one like it.
                        let name = self.flows.free_name(self.say(english, portuguese), *about);
                        return show(Row::new(Name(name.as_str()), Action::press(self.say("Save", "Salvar"))).icon(*icon));
                    } else {
                        Row::of(Action::press(self.say("Type it", "Digitar"))).icon(Icon::Pencil)
                    });
                };
                let list = List { count: names.len() + 1, selected: *selected, row: &row, empty: None };
                view(self.say("Save as", "Salvar como"), Content::List(list)).draw(canvas);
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
                view(title, Content::Keyboard { keyboard: &self.flows.keyboard, words }).draw(canvas);
            }
            Screen::Deleted { name } => {
                let message = icon(Icon::Check, self.say("Deleted", "Apagado"), "");
                named(name.as_str(), Content::Message(message)).draw(canvas);
            }
            Screen::Saved { about, is_new } => {
                let (heading, body) = match about {
                    _ if !is_new => (self.say("Renamed", "Renomeado"), ""),
                    About::Thing(Thing { kind: Kind::Card, .. }) => {
                        (self.say("Saved", "Salvo"), self.say("It is in Cards", "Está em Cartões"))
                    }
                    _ => (self.say("Saved", "Salvo"), self.say("It is in Remotes", "Está em Controles")),
                };
                named(self.name(*about).as_str(), Content::Message(icon(Icon::Check, heading, body))).draw(canvas);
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
                .draw(canvas);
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
                named(self.name(*about).as_str(), Content::Menu(list)).draw(canvas);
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
                view(self.say("Move", "Mover"), Content::List(list)).draw(canvas);
            }
            Screen::Delete { about, selected } => {
                let answers = [
                    Action::press(self.say("Keep", "Manter")),
                    Action::hold(self.say("Delete", "Apagar")),
                ];
                let name = self.name(*about);
                let thing = Name(name.as_str());
                view(
                    self.say("Delete for good?", "Apagar de vez?"),
                    Content::Question(Question { icon: Icon::Trash, thing, answers: &answers, selected: *selected }),
                )
                .draw(canvas);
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
            .draw(canvas),
            Screen::NoCard => view(
                self.say("Files", "Arquivos"),
                Content::Message(icon(
                    Icon::SdCard,
                    self.say("No SD card", "Sem cartão SD"),
                    self.say("Put one in to save things", "Coloque um para salvar"),
                )),
            )
            .draw(canvas),
            Screen::LowBattery => view(
                self.say("Battery", "Bateria"),
                Content::Message(icon(
                    Icon::Warning,
                    self.say("Battery low", "Bateria fraca"),
                    self.say("Plug it in", "Ligue na tomada"),
                )),
            )
            .draw(canvas),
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
            .draw(canvas),
            Screen::Empty => View {
                ..view(
                    self.say("Games", "Jogos"),
                    Content::Message(Message { body: self.say("Copy them to the SD card", "Copie para o cartão SD"), ..self.none_yet() }),
                )
            }
            .draw(canvas),
            Screen::Settings { selected } => self.draw_settings(canvas, *selected),
            Screen::Files { selected } => {
                let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(Row::new(Name(self.name(About::Thing(self.flows.files[index])).as_str()), Action::press(self.say("Open", "Abrir"))));
                };
                let list = List { count: self.flows.files.len(), selected: *selected, row: &row, empty: Some(self.none_yet()) };
                view(self.say("Files", "Arquivos"), Content::List(list)).draw(canvas);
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
                    progress: Some(Progress::Unknown),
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
                View { back, ..view(title, Content::List(list)) }.draw(canvas);
            }
            Screen::Frequency => {
                let (action, note) = if can_use(&self.flows.dial) {
                    (keep(self.say("Use", "Usar")), "")
                } else {
                    (None, self.say("Out of reach for this radio", "Este rádio não alcança"))
                };
                let dialing = Dialing { dial: &self.flows.dial, unit: "MHz", note };
                View { action, ..view(self.say("Frequency", "Frequência"), Content::Dial(dialing)) }.draw(canvas);
            }
            Screen::Spectrum { is_on, .. } => {
                let graph = Content::Graph(Graph { number: "433.92", unit: "MHz", samples: &SAMPLES, threshold: 45 });
                if *is_on {
                    View { back: stop, ..view(self.say("Signals", "Sinais"), graph) }
                } else {
                    View {
                        action: keep(self.say("Listen", "Ouvir")),
                        more: Some(self.say("Go on", "Continuar")),
                        ..view(self.say("Strongest signal", "Sinal mais forte"), graph)
                    }
                }
                .draw(canvas);
            }
            Screen::Script { scroll } => View {
                action: Some(Action::hold(self.say("Run", "Rodar")).sends()),
                ..named("demo.txt",
                    Content::Page(Page {
                        text: "REM Hello\nDELAY 500\nGUI r\nDELAY 200\nSTRING notepad\nENTER\nDELAY 500\nSTRING Hello from a dolphin\nENTER",
                        scroll,
                    }),
                )
            }
            .draw(canvas),
            Screen::Running { percent } => {
                let done = match self.settings.language {
                    Language::English => Line::from_format(format_args!("{percent}% done")),
                    Language::Portuguese => Line::from_format(format_args!("{percent}% pronto")),
                };
                View {
                    back: stop,
                    ..named("demo.txt",
                        Content::Message(Message {
                            progress: Some(Progress::Known(*percent)),
                            ..icon(Icon::Keyboard, self.say("Typing", "Digitando"), done.as_str())
                        }),
                    )
                }
                .draw(canvas);
            }
            Screen::Searching => View {
                back: stop,
                ..view(
                    self.say("TV remote", "Controle de TV"),
                    Content::Message(Message {
                        progress: Some(Progress::Unknown),
                        ..icon(
                            Icon::Remote,
                            self.say("Point and press", "Aponte e aperte"),
                            self.say("Any key", "Qualquer botão"),
                        )
                    }),
                )
            }
            .draw(canvas),
            Screen::Language { selected } => {
                let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let name = Language::ALL[index].name();
                    let choose = Action::press(self.say("Use", "Usar"));
                    show(Row::new(name, choose).detail(Detail::Chosen(Language::ALL[index] == self.settings.language)));
                };
                let list = List { count: 2, selected: *selected, row: &row, empty: None };
                view(self.say("Language", "Idioma"), Content::List(list)).draw(canvas);
            }
            Screen::Prompt => Prompt {
                who: Who::Mod(self.say("Weather", "Clima")),
                what: self.say("wants to listen to the radio", "quer ouvir o rádio"),
                no: self.say("No", "Não"),
                yes: self.say("Allow", "Permitir"),
            }
            .draw(canvas),
            Screen::Login => Prompt {
                who: Who::Site("github.com"),
                what: self.say("wants you to log in", "pede para entrar"),
                no: self.say("No", "Não"),
                yes: self.say("Log in", "Entrar"),
            }
            .draw(canvas),
            Screen::Allowed { is_login } => {
                let (title, body) = if *is_login {
                    ("github.com", self.say("Go on at the computer", "Continue no computador"))
                } else {
                    (self.say("Weather", "Clima"), self.say("It can listen to the radio", "Já pode ouvir o rádio"))
                };
                named(title, Content::Message(icon(Icon::Check, self.say("Allowed", "Permitido"), body))).draw(canvas);
            }
            Screen::Expired => {
                let body = self.say("The computer did not wait", "O computador não esperou");
                named("github.com", Content::Message(icon(Icon::Clock, self.say("Expired", "Expirou"), body)))
                    .draw(canvas);
            }
            Screen::Welcome => View {
                action: keep(self.say("Start", "Começar")),
                ..view(
                    "Oxiflipper",
                    Content::Message(Message {
                        picture: Picture::Large(&MARK),
                        ..icon(Icon::Star, self.say("Hello", "Olá"), self.say("Let us set it up", "Vamos preparar tudo"))
                    }),
                )
            }
            .draw(canvas),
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
            .draw(canvas),
            Screen::Finished => View {
                action: keep(self.say("Close", "Fechar")),
                ..named(
                    "demo.txt",
                    Content::Message(Message {
                        picture: Picture::Large(&MARK),
                        ..icon(Icon::Check, self.say("Finished", "Terminou"), self.say("It ran to the end", "Rodou até o fim"))
                    }),
                )
            }
            .draw(canvas),
        }
    }

    fn draw_settings(&self, canvas: &mut Canvas<'_>, selected: usize) {
        let language = self.settings.language;
        let minutes = ["1 min", "5 min", self.say("Never", "Nunca")][lock(self.settings)];
        let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
            let (open, change) = (Action::press(self.say("Open", "Abrir")), Action::press(self.say("Change", "Mudar")));
            show(match index {
                0 => Row::new(self.say("Language", "Idioma"), open).detail(Detail::More),
                1 => Row::new(language.grip(), change).detail(Detail::Choice(language.turn(self.settings.turn).into())),
                2 => Row::new(self.say("Lock", "Bloqueio"), change).detail(Detail::Choice(minutes.into())),
                3 => Row::new(self.say("Sound", "Som"), change)
                    .detail(Detail::Switch(self.settings.sound.unwrap_or_default())),
                _ => Row::new("Bluetooth", change).detail(Detail::Switch(self.flows.bluetooth)),
            });
        };
        let list = List { count: 5, selected, row: &row, empty: None };
        View::new(self.say("Settings", "Ajustes"), Content::List(list)).draw(canvas);
    }
}
