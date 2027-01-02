// SPDX-License-Identifier: GPL-3.0-only

//! The pieces that no screen of the gallery has a use for yet, with what their first screens will have in them. When a
//! real screen has one, it goes from here.

use oxiflipper_design::{
    About, Action, Alphabet, Area, Axis, Battery, Button, Bytes, Canvas, Commands, Content, Dial, Dialing, Drawing,
    Face, Fixture, Gauge, Graph, Ground, Hold, Icon, Ink, Key, Keyboard, LONGEST, Launch, Launcher, Line, List, Mark,
    Marks, Message, Moment, Motion, Name, Pad, Page, Panel, Past, Picture, Portrait, Progress, Question, Reading, Row,
    Scroll, Side, Status, Style, Tabs, Text, Touch, Turn, Typewriter, TypewriterFace, TypewriterWords, View, Weight,
    brand::MARK,
    system::{Lock, Prompt, Who},
};
use oxiflipper_ui::Language;

use crate::{poses::Extreme, say};

const START: Moment = Moment {
    now: 0,
    age: 0,
    name_late: 0,
    ok_down_for: 0,
    ok_held_for: None,
    names_read: oxiflipper_design::NamesRead::NONE,
    reads_all: false,
    hides_hold: false,
    too_early: [false; 6],
    armed: None,
    motion: Motion::Less,
    past: Past::NOTHING,
};
/// What came in has arrived.
const SETTLED: Moment = Moment { age: 800, ..START };
/// OK is on its way to what a held one does.
const HOLDING: Moment = Moment { ok_down_for: 300, ..START };

/// It was held, and still is. By now the waves took the dolphin down.
const HELD: Moment = Moment { ok_held_for: Some(480), ..START };

pub const PIECES: &[Extreme] = &[
    ("hold-a-card", SETTLED, |canvas, language| holding(canvas, language, Picture::Hold(Hold::Card))),
    ("hold-to-a-reader", SETTLED, |canvas, language| holding(canvas, language, Picture::Hold(Hold::Reader))),
    ("hold-a-key", SETTLED, |canvas, language| holding(canvas, language, Picture::Hold(Hold::Key))),
    ("hold-to-a-reader-for-keys", SETTLED, |canvas, language| {
        holding(canvas, language, Picture::Hold(Hold::KeyReader));
    }),
    ("holding-to-a-reader", SETTLED, |canvas, language| holding(canvas, language, Picture::Holding(Hold::Reader))),
    ("holding-a-key", SETTLED, |canvas, language| holding(canvas, language, Picture::Holding(Hold::Key))),
    ("holding-to-a-reader-for-keys", SETTLED, |canvas, language| {
        holding(canvas, language, Picture::Holding(Hold::KeyReader));
    }),
    ("dial-of-a-clock", START, |canvas, language| {
        let dial = Dial::new("07:00").with_words(&["AM", "PM"], 0);
        dialing(canvas, say(language, "Alarm", "Alarme"), &dial, "", "", say(language, "Save", "Salvar"));
    }),
    ("dial-at-its-word", START, |canvas, language| {
        let mut dial = Dial::new("07:00").with_words(&["AM", "PM"], 1);
        (0..4).for_each(|_| dial.press(Key::Right));
        dialing(canvas, say(language, "Alarm", "Alarme"), &dial, "", "", say(language, "Save", "Salvar"));
    }),
    ("dial-with-a-sign", START, |canvas, language| {
        let mut dial = Dial::new("+03");
        dial.press(Key::Left);
        let title = say(language, "Hours from London", "Horas de Londres");
        dialing(canvas, title, &dial, "h", "", say(language, "Save", "Salvar"));
    }),
    ("dial-of-a-day", START, |canvas, language| {
        let dial = Dial::new("25/12/2026");
        dialing(canvas, say(language, "Valid until", "Válido até"), &dial, "", "", say(language, "Save", "Salvar"));
    }),
    ("dial-of-no-day", START, |canvas, language| {
        let note = say(language, "No such day", "Esse dia não existe");
        let title = say(language, "Valid until", "Válido até");
        View::new(title, Content::Dial(Dialing { dial: &Dial::new("31/02/2026"), unit: "", note })).draw(canvas);
    }),
    ("dial-of-a-speed", START, |canvas, language| {
        let note = say(language, "From 100 to 4000000", "De 100 a 4000000");
        let title = say(language, "Other speed", "Outra velocidade");
        View::new(title, Content::Dial(Dialing { dial: &Dial::new("0115200"), unit: "baud", note })).draw(canvas);
    }),
    ("dial-of-many-digits", START, |canvas, language| {
        let dial = Dial::new("-2147483648");
        dialing(canvas, say(language, "Start at", "Começar em"), &dial, "", "", say(language, "Save", "Salvar"));
    }),
    ("typing-the-name-of-a-file", START, |canvas, language| {
        let keyboard = Keyboard::new(Alphabet::File, LONGEST).with_text("gate.sub").map(|text| text.with_cursor(4));
        keyboard.iter().for_each(|keyboard| typing(canvas, language, keyboard, say(language, "Rename", "Renomear")));
    }),
    ("typing-the-symbols-of-a-file", START, |canvas, language| {
        let mut keyboard = Keyboard::new(Alphabet::File, LONGEST);
        let turn = canvas.turn();
        // To the command that changes the page, and twice on it.
        let keys: &[Key] = if turn == Turn::Portrait {
            &[Key::Down, Key::Down, Key::Down, Key::Down, Key::Down, Key::Right]
        } else {
            &[Key::Left, Key::Down, Key::Down, Key::Down]
        };
        press(&mut keyboard, keys, turn);
        press(&mut keyboard, &[Key::Ok, Key::Ok], turn);
        typing(canvas, language, &keyboard, say(language, "Rename", "Renomear"));
    }),
    ("typing-letters-and-digits", START, |canvas, language| {
        let keyboard = Keyboard::new(Alphabet::Plain, 8).with_text("Flip");
        keyboard.iter().for_each(|keyboard| typing(canvas, language, keyboard, say(language, "Name", "Nome")));
    }),
    ("typing-what-may-be-left-out", START, |canvas, language| {
        let keyboard = Keyboard::new(Alphabet::Name, LONGEST).or_nothing();
        typing(canvas, language, &keyboard, say(language, "Phone", "Telefone"));
    }),
    ("typing-what-is-refused", START, |canvas, language| {
        let keyboard = Keyboard::new(Alphabet::Password, LONGEST).with_text("JBSWY3DP1");
        let turn = canvas.turn();
        let to_save: &[Key] = if turn == Turn::Portrait { &[Key::Up, Key::Up] } else { &[Key::Up, Key::Up, Key::Left] };
        keyboard.into_iter().for_each(|mut keyboard| {
            press(&mut keyboard, to_save, turn);
            keyboard.refuse();
            let words = Commands {
                taken: say(language, "Only A to Z and 2 to 7", "Só de A a Z e de 2 a 7"),
                ..words(language)
            };
            let content = Content::Keyboard { keyboard: &keyboard, words };
            View::new(say(language, "Key", "Chave"), content).draw(canvas);
        });
    }),
    ("row-that-is-locked", START, |canvas, language| {
        let open = Action::press(say(language, "Choose", "Escolher"));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(match at {
                0 => Row::fact(Name("NTAG213"), say(language, "Too small for it", "Pequeno demais")).icon(Icon::Lock),
                1 => Row::new(Name("NTAG215"), open).icon(Icon::Card),
                _ => Row::new(Name("NTAG216"), open).icon(Icon::Card),
            });
        };
        let list = List { count: 3, selected: 0, row: &row, empty: None };
        View::new(say(language, "Kind of card", "Tipo de cartão"), Content::List(list)).draw(canvas);
    }),
    ("code-to-type", START, |canvas, language| {
        let message = Message {
            picture: Picture::Number("048 213"),
            heading: say(language, "Type it there", "Digite lá"),
            body: say(language, "On the phone or PC", "No celular ou PC"),
            progress: None,
        };
        let back = Some(say(language, "Cancel", "Cancelar"));
        View { back, ..View::new(say(language, "Pair", "Parear"), Content::Message(message)) }.draw(canvas);
    }),
    ("wiring", START, |canvas, language| {
        let pins = [
            (9, say(language, "Power", "Energia")),
            (15, say(language, "Data", "Dados")),
            (16, say(language, "Clock", "Relógio")),
            (18, say(language, "Ground", "Terra")),
        ];
        let message = Message { picture: Picture::Pins(&pins), heading: "", body: "", progress: None };
        View {
            action: Some(Action::press(say(language, "Look again", "Procurar"))),
            ..View::new(say(language, "Connect a chip", "Ligue um chip"), Content::Message(message))
        }
        .draw(canvas);
    }),
    ("wiring-of-a-door", START, |canvas, language| {
        let pins = [
            (1, "5 V"),
            (2, "D1"),
            (4, "D0"),
            (8, say(language, "Ground", "Terra")),
            (17, say(language, "One wire", "Um fio")),
        ];
        let message = Message { picture: Picture::Pins(&pins), heading: "", body: "", progress: None };
        View::new(say(language, "Door reader", "Leitor da porta"), Content::Message(message)).draw(canvas);
    }),
    ("three-answers", START, |canvas, language| {
        let message = Message {
            picture: Picture::Icon(Icon::Program),
            heading: say(language, "Which one?", "Qual deles?"),
            body: "",
            progress: None,
        };
        View {
            left: Some(Action::press("A")),
            right: Some(Action::press("C")),
            action: Some(Action::press("B")),
            ..View::new(Name("demo.js"), Content::Message(message))
        }
        .draw(canvas);
    }),
    ("question-with-a-sentence", START, |canvas, language| {
        let words = say(
            language,
            "Settings, passcode, pairings. The SD card stays",
            "Ajustes, código, pareamentos. O cartão fica",
        );
        ask(canvas, language, say(language, "All of this device", "Todo este aparelho"), words, "", 0);
    }),
    ("prompt-of-a-phone", START, |canvas, language| {
        let what = say(language, "Does it show this?", "Ele mostra isto?");
        let yes = Action::press(say(language, "Yes", "Sim"));
        prompt(canvas, language, Who::Device { name: "Pixel 9", digits: "048 213" }, what, yes);
    }),
    ("prompt-of-the-cable", START, |canvas, language| {
        let who = Who::Cable(say(language, "By cable", "Pelo cabo"));
        let what =
            say(language, "Allow this computer until you unplug it?", "Permitir este computador até tirar o cabo?");
        prompt(canvas, language, who, what, Action::press(say(language, "Allow", "Permitir")));
    }),
    ("graph-with-seconds", START, |canvas, language| {
        const SAMPLES: [u8; 40] = [
            12, 10, 14, 11, 13, 80, 85, 82, 78, 12, 9, 13, 84, 80, 86, 12, 11, 14, 10, 12, 13, 81, 83, 85, 80, 79, 12,
            10, 11, 12, 85, 82, 12, 13, 11, 10, 14, 12, 11, 13,
        ];
        let marks = Some(Marks { every: 10, since: 3 });
        let graph = Graph { number: "433.92", unit: "MHz", samples: &SAMPLES, threshold: 45, marks };
        View::new(say(language, "Recording", "Gravando"), Content::Graph(graph)).draw(canvas);
    }),
    ("what-a-script-prints", START, |canvas, language| {
        let stop = Some(Action::press(say(language, "Stop", "Parar")));
        let scroll = Scroll::end();
        let page = Page::of(Reading::Columns(PRINTED), &scroll);
        View { action: stop, ..View::new(Name("demo.js"), Content::Page(page)) }.draw(canvas);
    }),
    ("what-a-script-printed-before", START, |canvas, language| {
        let stop = Some(Action::press(say(language, "Stop", "Parar")));
        let scroll = Scroll::end();
        scroll.touch(Touch::Press(Key::Up));
        let page = Page {
            before: 4000,
            state: say(language, "New below", "Mais abaixo"),
            ..Page::of(Reading::Columns(PRINTED), &scroll)
        };
        View { action: stop, ..View::new(Name("demo.js"), Content::Page(page)) }.draw(canvas);
    }),
    ("why-a-script-stopped", START, |canvas, language| script(canvas, language, &Scroll::default())),
    ("where-a-script-stopped", START, |canvas, language| script(canvas, language, &Scroll::at(63))),
    ("bytes-of-a-file", START, |canvas, language| {
        let byte = |at: usize| FILE.get(at % FILE.len()).copied();
        let bytes = Bytes { count: 20_000, byte: &byte, name: None };
        bytes_of(canvas, say(language, "As text", "Em texto"), bytes, &Scroll::at(1024));
    }),
    ("bytes-of-a-card", START, |canvas, language| {
        // Pages of four bytes, and two of them that the card did not give.
        let byte = |at: usize| if (20..28).contains(&at) { None } else { FILE.get(at).copied() };
        let name = |at: usize| Text::from_format(format_args!("{}", at / 4));
        let bytes = Bytes { count: 180, byte: &byte, name: Some(&name) };
        bytes_of(canvas, say(language, "As text", "Em texto"), bytes, &Scroll::default());
    }),
    ("status", START, |canvas, language| {
        let status = Status { time: "14:32", battery: charge(80, Gauge::BarAndNumber), ..Status::default() };
        home(canvas, language, Status { marks: &[Mark::Waiting, Mark::Silent], ..status });
    }),
    ("status-with-a-frame", START, |canvas, language| {
        let status = Status { time: "14:32", battery: charge(55, Gauge::ThreeBlocks), ..Status::default() };
        home(canvas, language, Status { marks: &[Mark::Connected], ground: Ground::Framed, ..status });
    }),
    ("status-on-dark", START, |canvas, language| {
        let status = Status { time: "2:32 PM", battery: charge(100, Gauge::NumberOnBlack), ..Status::default() };
        home(canvas, language, Status { marks: &[Mark::Silent], ground: Ground::Dark, ..status });
    }),
    ("every-battery", START, |canvas, _| batteries(canvas)),
    ("every-mark", START, |canvas, _| marks(canvas)),
    ("lock-with-all-of-it", START, |canvas, language| {
        let battery = Battery { is_limited: true, ..charge(90, Gauge::Bar) };
        let status = Status { battery, marks: &[Mark::OpenWhileLocked, Mark::Connected], ..Status::default() };
        Lock {
            time: "~07:32:40",
            half: "PM",
            date: say(language, "Friday, 25 December", "Sexta, 25 de\u{a0}dezembro"),
            note: say(language, "Something is waiting", "Algo espera você"),
            hint: say(language, "Passcode", "Código"),
            status: Some(status),
            ..Lock::default()
        }
        .draw(canvas);
    }),
    ("lock-with-a-date-alone", START, |canvas, language| {
        Lock {
            date: say(language, "Wednesday, 25 December", "Quarta-feira, 25 de dezembro"),
            hint: say(language, "Open", "Abrir"),
            is_held: true,
            down_for: 200,
            ..Lock::default()
        }
        .draw(canvas);
    }),
    ("lock-after-another-key", START, |canvas, language| {
        Lock {
            time: "07:32",
            date: say(language, "Friday, 25 December", "Sexta, 25 de\u{a0}dezembro"),
            hint: say(language, "Open", "Abrir"),
            is_held: true,
            tried_for: Some(400),
            ..Lock::default()
        }
        .draw(canvas);
    }),
    ("lock-over-a-picture", START, |canvas, language| {
        let status = Status { battery: charge(40, Gauge::Bar), ..Status::default() };
        Lock {
            time: "07:32",
            hint: say(language, "Open", "Abrir"),
            is_held: true,
            status: Some(status),
            behind: Some(&|canvas| {
                let (width, height) = (canvas.width(), canvas.height());
                for (y, x) in (0..height).flat_map(|y| (0..width).map(move |x| (y, x))) {
                    if (x + 3 * y) % 7 == 0 && y > 20 {
                        canvas.dot(x, y, Ink::Dark);
                    }
                }
                canvas.draw(&MARK, 4, canvas.height() - 40);
            }),
            ..Lock::default()
        }
        .draw(canvas);
    }),
    ("dolphin-young-and-happy", START, |canvas, language| portrait(canvas, language, 1, Face::Happy)),
    ("dolphin-young-and-calm", START, |canvas, language| portrait(canvas, language, 7, Face::Calm)),
    ("dolphin-young-and-angry", START, |canvas, language| portrait(canvas, language, 10, Face::Angry)),
    ("dolphin-grown-up-and-happy", START, |canvas, language| portrait(canvas, language, 11, Face::Happy)),
    ("dolphin-grown-up-and-calm", START, |canvas, language| portrait(canvas, language, 14, Face::Calm)),
    ("dolphin-grown-up-and-angry", START, |canvas, language| portrait(canvas, language, 20, Face::Angry)),
    ("dolphin-old-and-happy", START, |canvas, language| portrait(canvas, language, 21, Face::Happy)),
    ("dolphin-old-and-calm", START, |canvas, language| portrait(canvas, language, 26, Face::Calm)),
    ("dolphin-old-and-angry", START, |canvas, language| portrait(canvas, language, 30, Face::Angry)),
    ("dolphin-under-a-held-ok", HELD, |canvas, language| portrait(canvas, language, 14, Face::Happy)),
    ("two-uses-of-ok", START, |canvas, language| things(canvas, language, 0)),
    ("two-uses-of-ok-held", HOLDING, |canvas, language| things(canvas, language, 0)),
    ("two-uses-of-a-long-name", START, |canvas, language| things(canvas, language, 1)),
    ("pictures-from-elsewhere", START, |canvas, language| things(canvas, language, 2)),
    ("pointer", START, |canvas, language| pointer(canvas, language)),
    ("pointer-held", HOLDING, |canvas, language| pointer(canvas, language)),
    ("menu-as-a-list", START, |canvas, language| menu(canvas, language, Style::List, 1)),
    ("menu-of-tiles", START, |canvas, language| menu(canvas, language, Style::Wii, 0)),
    ("menu-with-a-window", START, |canvas, language| menu(canvas, language, Style::Dsi, 4)),
    ("menu-of-a-console", START, |canvas, language| menu(canvas, language, Style::Ps4, 1)),
    ("menu-upright", START, |canvas, language| menu(canvas, language, Style::Vertical, 2)),
    ("menu-of-an-old-computer", START, |canvas, language| menu(canvas, language, Style::C64, 2)),
    ("menu-of-names", START, |canvas, language| menu(canvas, language, Style::Compact, 3)),
    ("menu-beside-a-panel", START, |canvas, language| menu(canvas, language, Style::Mntm, 0)),
    ("menu-of-covers", START, |canvas, language| menu(canvas, language, Style::CoverFlow, 4)),
    ("menu-as-a-list-at-a-long-name", START, |canvas, language| menu(canvas, language, Style::List, LONG)),
    ("menu-of-tiles-at-a-long-name", START, |canvas, language| menu(canvas, language, Style::Wii, LONG)),
    ("menu-with-a-window-at-a-long-name", START, |canvas, language| menu(canvas, language, Style::Dsi, LONG)),
    ("menu-of-a-console-at-a-long-name", START, |canvas, language| menu(canvas, language, Style::Ps4, LONG)),
    ("menu-upright-at-a-long-name", START, |canvas, language| menu(canvas, language, Style::Vertical, LONG)),
    ("menu-of-an-old-computer-at-a-long-name", START, |canvas, language| menu(canvas, language, Style::C64, LONG)),
    ("menu-of-names-at-a-long-name", START, |canvas, language| menu(canvas, language, Style::Compact, LONG)),
    ("menu-beside-a-panel-at-a-long-name", START, |canvas, language| menu(canvas, language, Style::Mntm, LONG)),
    ("menu-of-covers-at-a-long-name", START, |canvas, language| menu(canvas, language, Style::CoverFlow, LONG)),
    ("menu-with-nothing", START, |canvas, language| {
        launcher(language, Style::List, 0, 0).draw(canvas);
    }),
    ("computer-letters", START, |canvas, language| {
        typewriter(canvas, language, &Typewriter::new("", |_| true));
    }),
    ("computer-letter-that-is-down", START, |canvas, language| {
        let mut keys = Typewriter::new("ç", |_| true);
        [Key::Right, Key::Down].into_iter().for_each(|key| _ = keys.touch(Touch::Press(key), true, canvas.turn()));
        keys.touch(Touch::Hold(Key::Ok), true, canvas.turn());
        typewriter(canvas, language, &keys);
    }),
    ("computer-shift-once-and-control-kept", START, |canvas, language| {
        let mut keys = beside(canvas.turn(), 1, true);
        keys.touch(Touch::Press(Key::Ok), true, canvas.turn());
        keys.touch(Touch::Press(Key::Down), true, canvas.turn());
        (0..2).for_each(|_| _ = keys.touch(Touch::Press(Key::Ok), true, canvas.turn()));
        typewriter(canvas, language, &keys);
    }),
    ("computer-digits", START, |canvas, language| typewriter(canvas, language, &beside(canvas.turn(), 1, false))),
    ("computer-symbols", START, |canvas, language| typewriter(canvas, language, &beside(canvas.turn(), 2, false))),
    ("computer-named-keys", START, |canvas, language| typewriter(canvas, language, &beside(canvas.turn(), 3, false))),
    ("computer-functions", START, |canvas, language| typewriter(canvas, language, &beside(canvas.turn(), 4, false))),
    ("computer-number-pad", START, |canvas, language| {
        let mut keys = Typewriter::numbers();
        keys.set_num_lock(true);
        typewriter(canvas, language, &keys);
    }),
    ("panel-of-buttons", START, |canvas, language| panel(canvas, language, false)),
    ("panel-with-a-button-that-is-down", START, |canvas, language| panel(canvas, language, true)),
];

fn portrait(canvas: &mut Canvas<'_>, language: Language, level: u8, face: Face) {
    let heading = Line::from_format(format_args!("{} {level}", say(language, "Level", "Nível")));
    let message = Message {
        picture: Picture::Portrait(Portrait { level, face }),
        heading: heading.as_str(),
        body: say(language, "120 of 300 points", "120 de 300 pontos"),
        progress: Some(Progress::Known(40)),
    };
    let action = Some(Action::press(say(language, "All points", "Todos")));
    View { action, ..View::new(Name("Tucano"), Content::Message(message)) }.draw(canvas);
}

/// The place of a name that no style has room for beside others.
const LONG: usize = 9;

/// Where to hold it, with the least words that go with it.
fn holding(canvas: &mut Canvas<'_>, language: Language, picture: Picture<'_>) {
    let (heading, body) = match picture {
        Picture::Hold(Hold::Reader | Hold::KeyReader) => {
            (say(language, "Press OK", "Aperte OK"), say(language, "Then hold it to the reader", "E encoste no leitor"))
        }
        Picture::Holding(Hold::Reader | Hold::KeyReader) => {
            (say(language, "On", "Ativo"), say(language, "Hold it to the reader", "Encoste no leitor"))
        }
        _ => (say(language, "Hold it here", "Encoste aqui"), ""),
    };
    let title = say(language, "Where to hold it", "Onde encostar");
    View::new(title, Content::Message(Message { picture, heading, body, progress: None })).draw(canvas);
}

fn menu(canvas: &mut Canvas<'_>, language: Language, style: Style, selected: usize) {
    launcher(language, style, 12, selected).draw(canvas);
}

fn launcher(language: Language, style: Style, count: usize, selected: usize) -> Launcher<'static> {
    Launcher {
        style,
        count,
        selected,
        launch: match language {
            Language::English => &|at, show| launch(Language::English, at, show),
            Language::Portuguese => &|at, show| launch(Language::Portuguese, at, show),
        },
        open: say(language, "Open", "Abrir"),
        empty: say(language, "Empty", "Vazio"),
        about: About {
            name: "Anya",
            level: say(language, "Level 3", "Nível 3"),
            time: "16:58",
            battery: charge(70, Gauge::Bar),
            power: say(language, "Off", "Não"),
            memory: say(language, "61440 bytes free", "61440 bytes livres"),
        },
    }
}

fn launch(language: Language, at: usize, show: &mut dyn FnMut(Launch<'_>)) {
    let ours = |english, portuguese, icon| Launch::new(say(language, english, portuguese), icon);
    show(match at {
        0 => ours("Signals", "Sinais", Icon::Radio),
        1 => ours("Remotes", "Controles", Icon::Remote).short(say(language, "Remotes", "TV")),
        2 => ours("Cards", "Cartões", Icon::Card),
        3 => ours("Tags", "Tags", Icon::Fob),
        4 => ours("Login key", "Chave de login", Icon::Key).short("Login"),
        5 => ours("Pins", "Pinos", Icon::Pins),
        6 => ours("Mods", "Mods", Icon::Mod),
        7 => ours("Games", "Jogos", Icon::Game),
        8 => ours("Files", "Arquivos", Icon::Folder).short(say(language, "Files", "Arq.")),
        9 => Launch::new(Name("[NFC] Metroflip Travel Cards"), Icon::Card),
        10 => ours("Scripts", "Scripts", Icon::Program),
        _ => ours("Settings", "Ajustes", Icon::Settings),
    });
}

fn typewriter(canvas: &mut Canvas<'_>, language: Language, typewriter: &Typewriter) {
    let words = TypewriterWords {
        space: say(language, "Space", "Espaço"),
        erase: say(language, "Delete", "Apagar"),
        enter: "Enter",
        command: "Cmd",
    };
    View::new(Name("MacBook"), Content::Typewriter(TypewriterFace::new(typewriter, words))).draw(canvas);
}

/// OK is beside the page, after so many pages. `at_shift` puts it on the first of the modifiers.
fn beside(turn: Turn, pages: usize, at_shift: bool) -> Typewriter {
    let mut keys = Typewriter::new("", |_| true);
    let mut go = |key, times| (0..times).for_each(|_| _ = keys.touch(Touch::Press(key), true, turn));
    match (turn == Turn::Portrait, at_shift) {
        (true, true) => {
            go(Key::Up, 4);
            go(Key::Right, 1);
        }
        (true, false) => go(Key::Up, 1),
        (false, true) => go(Key::Left, 1),
        (false, false) => {
            go(Key::Left, 2);
            go(Key::Down, 3);
        }
    }
    if !at_shift {
        go(Key::Ok, pages);
    }
    keys
}

/// As a script lays out the remote of a gate.
fn panel(canvas: &mut Canvas<'_>, language: Language, is_pressed: bool) {
    const EDGE: u32 = 0x7fffe;
    /// A key 20 dots wide with an arrow on it.
    const fn key(is_up: bool) -> [u8; 60] {
        let mut dots = [0; 60];
        let mut y = 0;
        while y < 20 {
            let from_tip = if is_up { y as i32 - 6 } else { 13 - y as i32 };
            let arrow =
                if from_tip >= 0 && from_tip < 6 { ((1 << (2 * from_tip + 2)) - 1) << (9 - from_tip) } else { 0 };
            let row = match y {
                0 | 19 => EDGE,
                _ => 0x80001 | arrow,
            };
            dots[3 * y] = row as u8;
            dots[3 * y + 1] = (row >> 8) as u8;
            dots[3 * y + 2] = (row >> 16) as u8;
            y += 1;
        }
        dots
    }
    const UP: [u8; 60] = key(true);
    const DOWN: [u8; 60] = key(false);
    let (Some(up), Some(down)) = (Drawing::of(20, 20, &UP), Drawing::of(20, 20, &DOWN)) else { return };
    let words = |x, y, words, weight| Fixture::Words { x, y, words, weight };
    let button = |x, y, column, row, picture| Button { x, y, column, row, picture, selected: None };
    let fixtures = [
        words(4, 4, say(language, "Gates", "Portões"), Weight::Bold),
        Fixture::Picture { x: 51, y: 3, picture: const { &Icon::Gate.drawing() } },
        words(8, 20, say(language, "Front", "Frente"), Weight::Regular),
        words(8, 72, say(language, "Back", "Fundos"), Weight::Regular),
    ];
    let buttons =
        [button(8, 32, 0, 0, &up), button(36, 32, 1, 0, &down), button(8, 84, 0, 1, &up), button(36, 84, 1, 1, &down)];
    let action = Action::press(say(language, "Press", "Apertar"));
    Panel { fixtures: &fixtures, buttons: &buttons, selected: 1, is_pressed, action }.draw(canvas);
}

const PRINTED: &str = "Scanning...\n\nPin  State  Volts\n 2   high   3.29\n 3   low    0.01\n 4   high   3.30\n 5   low    0.00\n 6   low    0.02\nDone in 1240 ms\nWaiting for the next one\n> ";
/// The start of a card, over and over.
const FILE: &[u8] =
    b"\x04\xa2\x7f\x51\x9a\x3c\x6b\x80\x4d\x48\0\0\xe1\x10\x3e\0Hello from a dolphin, and from its card\xfe\0\0\0";

fn bytes_of(canvas: &mut Canvas<'_>, action: &str, bytes: Bytes<'_>, scroll: &Scroll) {
    let action = Some(Action::press(action));
    View { action, ..View::new(Name("Office"), Content::Page(Page::of(Reading::Bytes(bytes), scroll))) }.draw(canvas);
}

fn script(canvas: &mut Canvas<'_>, language: Language, scroll: &Scroll) {
    const SCRIPT: &str = "let gpio = require(\"gpio\");\nlet led = gpio.get(\"pc3\");\n\nled.init(\"output\");\nled.wirte(true);\nprint(\"on\");\n";
    let page = Page {
        notes: say(language, "Line 5: there is no \"wirte\"", "Linha 5: não existe \"wirte\""),
        mark: SCRIPT.find("led.wirte"),
        ..Page::of(Reading::Columns(SCRIPT), scroll)
    };
    View::new(Name("demo.js"), Content::Page(page)).draw(canvas);
}

const fn charge(charge: u8, gauge: Gauge) -> Battery {
    Battery { charge: Some(charge), is_charging: false, is_limited: false, gauge }
}

fn home(canvas: &mut Canvas<'_>, language: Language, status: Status<'_>) {
    let names = [
        (say(language, "Gate", "Portão"), Icon::Gate),
        (say(language, "Badge", "Crachá"), Icon::Badge),
        (say(language, "Living room", "Sala"), Icon::Radio),
    ];
    let open = Action::press(say(language, "Open", "Abrir"));
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
        names.get(at).into_iter().for_each(|(name, icon)| show(Row::new(Name(name), open).icon(*icon)));
    };
    let list = List { count: names.len(), selected: 0, row: &row, empty: None };
    let tabs = Some(Tabs { icons: &[Icon::Radio, Icon::Star, Icon::Badge], selected: 1 });
    let title = say(language, "Favorites", "Favoritos");
    View { status: Some(status), tabs, ..View::new(title, Content::List(list)) }.draw(canvas);
}

/// Every way to show the charge, by day, while it charges, with a limit, and without an answer.
fn batteries(canvas: &mut Canvas<'_>) {
    let gauges =
        [Gauge::Bar, Gauge::BarAndNumber, Gauge::Number, Gauge::NumberOnBlack, Gauge::ThreeBlocks, Gauge::FiveBlocks];
    let wide = 32;
    for (gauge, at) in gauges.into_iter().zip(0..) {
        let kinds = [
            charge(70, gauge),
            Battery { is_charging: true, ..charge(20, gauge) },
            Battery { is_limited: true, ..charge(100, gauge) },
            Battery { charge: None, ..charge(0, gauge) },
        ];
        for (battery, kind) in kinds.into_iter().zip(0..) {
            let (column, row) = if canvas.is_portrait() { (kind % 2, 2 * at + kind / 2) } else { (kind, at) };
            let place = Area::new(column * wide, row * 10, wide, 10);
            Status { battery, ..Status::default() }.draw_over(&mut canvas.part(place));
        }
    }
}

fn marks(canvas: &mut Canvas<'_>) {
    let battery = charge(70, Gauge::Hidden);
    for (marks, y) in Mark::ALL.chunks(5).zip([10, 30, 50]) {
        let place = Area::new(0, y, canvas.width(), 10);
        Status { battery, marks, ..Status::default() }.draw_over(&mut canvas.part(place));
    }
}

fn dialing(canvas: &mut Canvas<'_>, title: &str, dial: &Dial, unit: &str, note: &str, save: &str) {
    let action = Some(Action::press(save));
    View { action, ..View::new(title, Content::Dial(Dialing { dial, unit, note })) }.draw(canvas);
}

fn press(keyboard: &mut Keyboard, keys: &[Key], turn: Turn) {
    for key in keys {
        keyboard.touch(Touch::Press(*key), true, turn, 0);
    }
}

fn words(language: Language) -> Commands<'static> {
    Commands {
        save: say(language, "Save", "Salvar"),
        space: say(language, "Space", "Espaço"),
        erase: say(language, "Delete", "Apagar"),
        all: say(language, "All", "Tudo"),
        taken: say(language, "Name in use", "Nome em uso"),
    }
}

fn typing(canvas: &mut Canvas<'_>, language: Language, keyboard: &Keyboard, title: &str) {
    View::new(title, Content::Keyboard { keyboard, words: words(language) }).draw(canvas);
}

fn ask(canvas: &mut Canvas<'_>, language: Language, thing: &str, words: &str, by: &str, selected: usize) {
    let erase = say(language, "Erase", "Apagar");
    let answers = [Action::press(say(language, "Cancel", "Cancelar")), Action::hold(erase)];
    let question = Question { icon: Icon::Trash, thing: Name(thing), words, by, answers: &answers, selected };
    View::new(say(language, "Erase for good?", "Apagar de vez?"), Content::Question(question)).draw(canvas);
}

fn prompt(canvas: &mut Canvas<'_>, language: Language, who: Who<'_>, what: &str, yes: Action<'_>) {
    Prompt { who, what, no: say(language, "No", "Não"), yes }.draw(canvas);
}

/// A press opens a thing and a held OK uses it, whatever list it is in.
fn things(canvas: &mut Canvas<'_>, language: Language, selected: usize) {
    /// As an icon of a mod is: the first dot is in the lowest bit.
    const GHOST: [u8; 18] = [0x7c, 0, 0xfe, 0, 0xb6, 0, 0xb6, 0, 0xfe, 0, 0xfe, 0, 0xfe, 0, 0xfe, 0, 0xaa, 0];
    let ghost = Drawing::of(9, 9, &GHOST);
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
        let open = Action::press(say(language, "Open", "Abrir"));
        let does = |words| Action::hold(words).harmless().sends();
        let (send, act) = (does(say(language, "Send", "Enviar")), does(say(language, "Use", "Usar")));
        let long = say(language, "Garage of the building", "Garagem do prédio");
        let row = match at {
            0 => Row::new(Name(say(language, "Gate", "Portão")), open).icon(Icon::Gate).held(send),
            1 => Row::new(Name(long), open).icon(Icon::Radio).held(send),
            2 => {
                let row = Row::new(Name("Pac-Man"), open);
                ghost.as_ref().map_or(row, |ghost| row.picture(ghost))
            }
            _ => Row::new(Name(say(language, "Badge", "Crachá")), open).icon(Icon::Badge).held(act),
        };
        show(row);
    };
    let list = List { count: 4, selected, row: &row, empty: None };
    View::new(say(language, "Favorites", "Favoritos"), Content::List(list)).draw(canvas);
}

fn pointer(canvas: &mut Canvas<'_>, language: Language) {
    let side = |english, portuguese| Some(Side::held(say(language, english, portuguese)));
    let pad = Pad {
        vertical: Axis::Pair(side("Up", "Cima"), side("Down", "Baixo")),
        horizontal: Axis::Pair(side("Left", "Esq."), side("Right", "Dir.")),
        center: Action::press(say(language, "Click", "Clicar")).sends(),
        pressed: None,
    };
    let held = Some(Action::hold(say(language, "Buttons", "Botões")).harmless());
    View { held, ..View::new(Name("MacBook"), Content::Pad(pad)) }.draw(canvas);
}
