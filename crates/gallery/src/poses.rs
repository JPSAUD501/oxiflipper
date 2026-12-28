// SPDX-License-Identifier: GPL-3.0-only

//! Every kind of screen as a person finds it, and the pieces with more or less in them than anyone would like.

use oxiflipper_design::{
    Action, Alphabet, Axis, Canvas, Commands, Content, Detail, Details, Fact, Icon, Journey, Key, Keyboard, Line, List,
    Message, Moment, Motion, Name, NamesRead, Pad, Past, Picture, Progress, Question, Row, Scroll, Side, Touch, Turn,
    Value, View,
    system::{Passcode, Prompt, Who},
};
use oxiflipper_ui::{Change, Language, settings::LockAfter};

use crate::{
    AIR, About, BADGE, GATE, Gallery, Layer, NoUpdate, PASSCODE, Screen, Sent, TV,
    draw::show_paused,
    guests::{ALARM, BATTERY, FORMAT, PAIRING},
    line, say,
};

pub type Pose = (&'static str, fn(Gallery) -> Gallery);

pub const SCREENS: &[Pose] = &[
    ("home", |gallery| gallery),
    ("home-long-name", |gallery| gallery.press(&[Key::Down; 4])),
    ("home-holding", |mut gallery| {
        gallery.down(Key::Ok);
        gallery.after(300)
    }),
    ("home-silent", |mut gallery| {
        gallery.shell.settings.sound = Some(false);
        gallery
    }),
    ("home-charging", |gallery| {
        gallery.happened(|flows| {
            (flows.battery, flows.is_charging) = (78, true);
            Change::Moved
        })
    }),
    ("home-kept", |gallery| {
        gallery.show(Screen::Found { about: About::Read, selected: 0 }).press(&[Key::Back, Key::Left])
    }),
    ("home-empty", |gallery| {
        let gallery = gallery.happened(|flows| {
            flows.favorites.clear();
            Change::Moved
        });
        gallery.after(500)
    }),
    ("home-more", |gallery| gallery.press(&[Key::Right, Key::Right, Key::Right])),
    ("home-read", |gallery| gallery.press(&[Key::Left])),
    ("panel", |gallery| gallery.hold(Key::Back)),
    ("panel-more", |gallery| gallery.hold(Key::Back).press(&[Key::Down; 4])),
    ("panel-last", |gallery| gallery.hold(Key::Back).press(&[Key::Up])),
    ("lock", Gallery::locked),
    ("alarm", |gallery| gallery.locked().comes(&ALARM)),
    ("lock-waiting", |gallery| gallery.locked().asked()),
    ("passcode", |gallery| gallery.locked().press(&[Key::Back]).press(&PASSCODE[..3])),
    ("passcode-wrong", |gallery| gallery.locked().press(&[Key::Back]).press(&[Key::Up; PASSCODE.len()]).after(500)),
    ("passcode-wait", |gallery| gallery.locked().press(&[Key::Back]).press(&[Key::Up; 3 * PASSCODE.len()]).after(500)),
    ("thing", |gallery| gallery.show(Screen::Thing(GATE))),
    ("sending", |mut gallery| {
        gallery = gallery.show(Screen::Thing(GATE));
        gallery.down(Key::Ok);
        gallery.after(100)
    }),
    ("sent", |gallery| gallery.show(Screen::Sent(About::Thing(GATE))).after(500)),
    ("tv", |gallery| {
        gallery.show(Screen::Tv {
            thing: TV,
            next: None,
            layer: Layer::Volume,
            pressed: Some(Key::Up),
            is_sending: false,
        })
    }),
    ("tv-more", |gallery| {
        gallery.show(Screen::Tv { thing: TV, next: None, layer: Layer::More, pressed: None, is_sending: false })
    }),
    ("tv-arrows", |gallery| {
        gallery.show(Screen::Tv {
            thing: TV,
            next: None,
            layer: Layer::Arrows,
            pressed: Some(Key::Ok),
            is_sending: false,
        })
    }),
    ("tv-all", |gallery| gallery.show(Screen::Buttons { thing: TV, selected: 1, sent: Sent::Done })),
    ("air", |gallery| gallery.show(Screen::Air { thing: AIR, pressed: None })),
    ("air-used", |gallery| gallery.show(Screen::Air { thing: AIR, pressed: None }).press(&[Key::Up])),
    ("air-off", |gallery| {
        let more = gallery.show(Screen::Air { thing: AIR, pressed: None }).press(&[Key::Ok]).after(400);
        more.press(&[Key::Ok, Key::Back])
    }),
    ("air-more", |gallery| gallery.show(Screen::AirMore { thing: AIR, selected: 0, is_sent: false }).press(&[Key::Ok])),
    ("badge", |gallery| gallery.show(Screen::Thing(BADGE))),
    ("card", |gallery| gallery.press(&[Key::Down, Key::Ok])),
    ("hold", |gallery| gallery.show(Screen::Hold)),
    ("reading", |gallery| gallery.show(Screen::Reading { parts: 11 })),
    ("stopped", |gallery| gallery.show(Screen::Reading { parts: 11 }).press(&[Key::Back])),
    ("moved", |gallery| gallery.show(Screen::Moved).after(500)),
    ("found", |gallery| gallery.show(Screen::Found { about: About::Read, selected: 0 })),
    ("names", |gallery| gallery.show(Screen::Names { about: About::Read, selected: 0 }).after(500)),
    ("typing", |gallery| {
        gallery.show(Screen::Typing { about: About::Read, text: Line::default() }).press(&[
            Key::Down,
            Key::Down,
            Key::Right,
            Key::Ok,
        ])
    }),
    ("accents", |gallery| {
        gallery.show(Screen::Typing { about: About::Read, text: Line::default() }).press(&[Key::Ok]).hold(Key::Ok)
    }),
    ("name-in-use", |gallery| {
        let to_save: &[Key] = match gallery.turn() {
            Turn::Portrait => &[Key::Up, Key::Up, Key::Ok],
            Turn::Landscape | Turn::LeftHanded => &[Key::Left, Key::Down, Key::Down, Key::Down, Key::Down, Key::Ok],
        };
        gallery.show(Screen::Typing { about: About::Read, text: line("Portão") }).after(500).press(to_save)
    }),
    ("rename", |gallery| {
        gallery.show(Screen::Typing { about: About::Thing(GATE), text: line("Portão 2") }).press(&[
            Key::Up,
            Key::Left,
            Key::Left,
        ])
    }),
    ("clearing", |gallery| {
        let to_erase: &[Key] = match gallery.turn() {
            Turn::Portrait => &[Key::Up, Key::Up, Key::Up, Key::Up, Key::Right],
            Turn::Landscape | Turn::LeftHanded => &[Key::Left, Key::Down],
        };
        let mut gallery = gallery
            .show(Screen::Typing { about: About::Thing(GATE), text: line("Portão 2") })
            .press(to_erase)
            .after(300);
        gallery.down(Key::Ok);
        gallery.after(300)
    }),
    ("long-name", |gallery| gallery.show(Screen::LongName(About::Thing(GATE)))),
    ("password", |gallery| gallery.show(Screen::Password).press(&[Key::Ok, Key::Right, Key::Ok, Key::Right, Key::Ok])),
    ("hex", |gallery| gallery.show(Screen::Hex).press(&[Key::Ok, Key::Down, Key::Ok])),
    ("saved", |gallery| gallery.show(Screen::Saved { about: About::Thing(BADGE), is_new: true }).after(500)),
    ("renamed", |gallery| gallery.show(Screen::Saved { about: About::Thing(BADGE), is_new: false }).after(500)),
    ("facts", |gallery| gallery.show(Screen::Facts { about: About::Thing(BADGE), scroll: Scroll::default() })),
    ("move", |gallery| gallery.show(Screen::Edit { about: About::Thing(TV), selected: 2 }).press(&[Key::Ok, Key::Up])),
    ("edit", |gallery| gallery.show(Screen::Edit { about: About::Thing(BADGE), selected: 1 })),
    ("facts-unsaved", |gallery| gallery.show(Screen::Facts { about: About::Read, scroll: Scroll::default() })),
    ("delete", |gallery| gallery.show(Screen::Delete { about: About::Thing(BADGE), selected: 1 }).after(500)),
    ("delete-down", |gallery| {
        let mut gallery = gallery.show(Screen::Delete { about: About::Thing(GATE), selected: 1 }).after(1000);
        gallery.down(Key::Ok);
        gallery.after(100)
    }),
    ("deleted", |gallery| {
        gallery.show(Screen::Delete { about: About::Thing(BADGE), selected: 1 }).after(500).press(&[Key::Ok]).after(500)
    }),
    ("empty", |gallery| gallery.show(Screen::Empty).after(500)),
    ("no-card", |gallery| gallery.show(Screen::NoCard)),
    ("low-battery", |gallery| gallery.show(Screen::LowBattery).after(500)),
    ("settings-off", |gallery| gallery.show(Screen::Settings { selected: 4 }).press(&[Key::Ok, Key::Up])),
    ("settings", |gallery| gallery.show(Screen::Settings { selected: 2 })),
    ("files", |gallery| gallery.show(Screen::Files { selected: 141 })),
    ("listening", |gallery| gallery.show(Screen::Live { selected: 0, count: 0, is_on: true })),
    ("live", |gallery| gallery.show(Screen::Live { selected: 0, count: 4, is_on: true })),
    ("live-stopped", |gallery| {
        gallery.show(Screen::Live { selected: 0, count: 4, is_on: true }).press(&[Key::Back, Key::Up])
    }),
    ("heard", |gallery| gallery.show(Screen::Live { selected: 0, count: 4, is_on: true }).press(&[Key::Back, Key::Ok])),
    ("heard-saved", |gallery| {
        let live = gallery.show(Screen::Live { selected: 0, count: 4, is_on: true }).press(&[Key::Back]);
        live.press_slowly(&[Key::Ok; 3]).after(2000)
    }),
    ("frequency", |gallery| gallery.show(Screen::Frequency).press(&[Key::Right, Key::Right])),
    ("frequency-wrong", |gallery| gallery.show(Screen::Frequency).press(&[Key::Up; 5])),
    ("spectrum", |gallery| gallery.show(Screen::Spectrum { is_on: true, is_used: false })),
    ("spectrum-stopped", |gallery| gallery.show(Screen::Spectrum { is_on: true, is_used: false }).press(&[Key::Back])),
    ("script", |gallery| gallery.show(Screen::Script { scroll: Scroll::default() }).after(500)),
    ("running", |gallery| {
        gallery.show(Screen::Script { scroll: Scroll::default() }).after(300).press(&[Key::Ok]).after(2000)
    }),
    ("paused", |gallery| {
        gallery
            .show(Screen::Script { scroll: Scroll::default() })
            .after(300)
            .press(&[Key::Ok])
            .after(2000)
            .press(&[Key::Back])
            .after(500)
    }),
    ("paused-early", |gallery| {
        let running =
            gallery.show(Screen::Script { scroll: Scroll::default() }).after(300).press(&[Key::Ok]).after(2000);
        running.press(&[Key::Right]).after(100)
    }),
    ("script-found", |gallery| {
        let paused =
            gallery.show(Screen::Script { scroll: Scroll::default() }).after(300).press(&[Key::Ok]).after(2000);
        let home = paused.press(&[Key::Back]).after(500).press(&[Key::Back]).after(500);
        home.press(&[Key::Right, Key::Right, Key::Right, Key::Down, Key::Down, Key::Down])
    }),
    ("searching", |gallery| gallery.show(Screen::Searching)),
    ("loading", |gallery| gallery.show(Screen::Checking).after(1100)),
    ("update", |gallery| gallery.show(Screen::Update).after(500)),
    ("update-newest", |gallery| gallery.show(Screen::NoUpdate(NoUpdate::Newest)).after(500)),
    ("update-battery", |gallery| gallery.show(Screen::NoUpdate(NoUpdate::Battery)).after(500)),
    ("copy-stopped", |gallery| {
        gallery.show(Screen::Updating { percent: 20 }).after(500).press(&[Key::Back]).after(500)
    }),
    ("update-stopped", |gallery| gallery.show(Screen::NoUpdate(NoUpdate::Copy)).after(500)),
    ("news", |gallery| gallery.show(Screen::News { scroll: Scroll::default() })),
    ("copying", |gallery| gallery.show(Screen::Updating { percent: 0 }).after(2600)),
    ("installing", |gallery| gallery.show(Screen::Updating { percent: 70 }).after(400)),
    ("updated", |gallery| gallery.show(Screen::Updated).after(400)),
    ("language", |gallery| gallery.show(Screen::Language { selected: 1 })),
    ("prompt", |gallery| gallery.show(Screen::Prompt).after(1000)),
    ("login", |gallery| gallery.asked().after(1000)),
    ("login-down", |gallery| {
        let mut gallery = gallery.show(Screen::Login).after(1000);
        gallery.down(Key::Ok);
        gallery.after(100)
    }),
    ("login-early", |gallery| gallery.asked().after(200)),
    ("allowed", |gallery| gallery.asked().after(800).press(&[Key::Ok]).after(500)),
    ("mod-allowed", |gallery| gallery.show(Screen::Prompt).after(400).hold(Key::Ok).after(500)),
    ("expired", |gallery| gallery.asked().expired().after(500)),
    ("pairing", |gallery| gallery.comes(&PAIRING)),
    ("pairing-allowed", |gallery| gallery.comes(&PAIRING).press(&[Key::Ok]).after(500)),
    ("pairing-expired", |mut gallery| {
        gallery.shell.settings.lock.after = LockAfter::Never;
        gallery.comes(&PAIRING).after(60_000)
    }),
    ("format", |gallery| gallery.comes(&FORMAT)),
    ("battery-empty", |gallery| gallery.comes(&BATTERY)),
    ("welcome", |gallery| gallery.show(Screen::Welcome).after(500)),
    ("shortcuts", |gallery| gallery.show(Screen::Shortcuts)),
    ("file", |gallery| gallery.show(Screen::Files { selected: 141 }).press(&[Key::Ok])),
    ("finished", |gallery| gallery.show(Screen::Finished).after(500)),
];

/// How it begins, and how long there is from one picture of it to the next, in milliseconds.
type Moves = (&'static str, fn(Gallery) -> Gallery, u32);

/// Everything that moves.
pub const MOTIONS: &[Moves] = &[
    ("start", started, 160),
    ("off", |gallery| gallery.hold(Key::Back).press(&[Key::Up]).hold(Key::Ok), 80),
    ("dolphin", |gallery| gallery.show(Screen::Welcome), 80),
    ("done", |gallery| gallery.show(Screen::Saved { about: About::Thing(BADGE), is_new: true }), 80),
    ("failed", |gallery| gallery.show(Screen::Moved), 80),
    ("wrong", |gallery| gallery.locked().press(&[Key::Back]).press(&[Key::Up; PASSCODE.len()]), 80),
    ("hold", |gallery| gallery.show(Screen::Hold), 80),
    ("receiving", |gallery| gallery.show(Screen::Searching), 240),
    ("emitting", |gallery| gallery.show(Screen::Thing(BADGE)).press(&[Key::Ok]), 240),
    ("loading", |gallery| gallery.show(Screen::Checking), 240),
    ("reading", |gallery| gallery.show(Screen::Reading { parts: 11 }), 80),
    ("time-that-is-left", |gallery| gallery.comes(&BATTERY), 7_000),
    ("journey", |gallery| gallery.show(Screen::Updating { percent: 20 }), 160),
];

fn started(mut gallery: Gallery) -> Gallery {
    gallery.shell.settings.code = None;
    gallery.start_up();
    gallery
}

pub type Extreme = (&'static str, Moment, fn(&mut Canvas<'_>, Language));

const START: Moment = after(0);

const fn after(age: u32) -> Moment {
    Moment {
        now: 0,
        age,
        name_late: 0,
        ok_down_for: 0,
        ok_held_for: None,
        reads_all: false,
        names_read: NamesRead::NONE,
        hides_hold: false,
        too_early: [false; 6],
        armed: None,
        motion: Motion::Less,
        past: Past::NOTHING,
    }
}

/// OK is on its way to a hold.
const HOLDING: Moment = Moment { ok_down_for: 300, ..START };

/// The longest name the keyboard takes, and two that only differ at the end.
const LONG: [(&str, &str); 3] = [
    ("Remote for the condo garage A", "Controle garagem condomínio A"),
    ("Remote for the condo garage B", "Controle garagem condomínio B"),
    ("remote_of_the_gate_at_home_old_201.sub", "controle_do_portao_de_casa_antigo_201.sub"),
];
const LINK: &str = "https://example.com/a/very/long/link/that/came/from/a/tag?with=many&things=in&it=0123456789";

/// As other firmware names its files.
const FILE: &str = "2024-11-03_Controle_do_portao_do_estacionamento_norte_bloco_B_reserva_02.sub";

/// Longer than any title.
const LONGER: &str = "Backup_2023_Controles_antigos_da_casa_da_praia_e_do_sitio_que_ninguem_usa_mais_mas_ficam_\
                      guardados_por_seguranca_Portao_da_frente_lado_esquerdo_copia_2.sub";

/// The longest name that can be typed.
const TYPED: &str = "Portão do estacionamento do prédio da avó, entrada atrás, lado B";

/// Its words leave much of each line empty.
const GARAGE: &str = "Garagem_Principal_Condominio_A_101_Estacionamento_Subterraneo";

/// Our words have to be readable whole, and only a name may have "…" in it.
pub const EXTREMES: &[Extreme] = &[
    ("empty", START, |canvas, language| list(canvas, language, 0, 0)),
    ("one", START, |canvas, language| list(canvas, language, 1, 0)),
    ("long-names", START, |canvas, language| list(canvas, language, 12, 1)),
    ("long-file", START, |canvas, language| list(canvas, language, 12, 2)),
    ("choice-down", Moment { armed: Some(Key::Ok), ..START }, |canvas, language| keep_for(canvas, language)),
    ("early-choice", Moment { too_early: [true; 6], ..START }, |canvas, language| keep_for(canvas, language)),
    ("long-choice", START, |canvas, language| choices(canvas, language, 0)),
    ("long-value", START, |canvas, language| choices(canvas, language, 1)),
    ("long-title", HOLDING, |canvas, language| {
        let message = Message {
            picture: Picture::Icon(Icon::Card),
            heading: say(language, "Hold OK", "Segure OK"),
            body: say(language, "It is written to the tag", "Grava na tag"),
            progress: None,
        };
        let action = Some(Action::hold(say(language, "Write", "Gravar")).sends());
        View { action, ..View::new(Name(say(language, LONG[0].0, LONG[0].1)), Content::Message(message)) }.draw(canvas);
    }),
    ("long-message", START, |canvas, language| {
        let message = Message {
            picture: Picture::Icon(Icon::Warning),
            heading: say(language, "Could not read it", "Não foi possível ler"),
            body: say(language, "This card uses a key nobody knows", "Este cartão usa uma chave que ninguém conhece"),
            progress: Some(Progress::Known(55)),
        };
        View {
            action: Some(Action::press(say(language, "Try again", "Repetir"))),
            back: Some(say(language, "Stop", "Parar")),
            ..View::new(say(language, "Read a card", "Ler cartão"), Content::Message(message))
        }
        .draw(canvas);
    }),
    ("long-question", HOLDING, |canvas, language| {
        let answers =
            [Action::press(say(language, "Keep", "Manter")), Action::press(say(language, "Delete", "Apagar"))];
        let question =
            Question { icon: Icon::Trash, thing: Name(FILE), words: "", by: "", answers: &answers, selected: 1 };
        View::new(say(language, "Delete for good?", "Apagar de vez?"), Content::Question(question)).draw(canvas);
    }),
    ("long-details", START, |canvas, _| details(canvas, 0)),
    ("long-details-end", START, |canvas, _| details(canvas, i32::MAX)),
    // No two values look the same where OK writes them.
    ("details-to-write", START, |canvas, language| {
        let facts = [
            Fact::new(say(language, "Network", "Rede"), "Reception- Private-West "),
            Fact::new(say(language, "Owner", "Dono"), "Office 東京"),
            Fact::new(say(language, "Channel", "Canal"), "11"),
        ];
        let content = Content::Details(Details { facts: &facts, scroll: &Scroll::default() });
        let action = Some(Action::hold(say(language, "Write", "Gravar")));
        View { action, ..View::new(Name("Office"), content) }.draw(canvas);
    }),
    ("long-facts", START, |canvas, language| {
        let facts = [
            Fact::new(say(language, "Mode", "Modo"), say(language, "Automatic", "Automático")),
            Fact { sideways: true, ..Fact::new(say(language, "Fan", "Vento"), say(language, "High", "Forte")) },
        ];
        let value = Value {
            number: "23°",
            facts: &facts,
            state: say(language, "Sent", "Enviado"),
            is_off: false,
            sends: true,
            pressed: None,
        };
        let action = Some(Action::press(say(language, "Turn off", "Desligar")).sends());
        View { action, ..View::new(Name(say(language, "Bedroom AC", "Ar do quarto")), Content::Value(value)) }
            .draw(canvas);
    }),
    ("long-keys", START, |canvas, language| long_keys(canvas, language, Key::Right)),
    ("long-keys-up", START, |canvas, language| long_keys(canvas, language, Key::Up)),
    ("wide-pair", START, |canvas, language| {
        let pad = Pad {
            vertical: Axis::Adjust("Volume"),
            horizontal: Axis::Pair(
                Some(Side::once(say(language, "Previous song", "Música anterior"))),
                Some(Side::once(say(language, "Next song", "Próxima música"))),
            ),
            center: Action::press("OK").sends(),
            pressed: Some(Key::Left),
        };
        View::new(Name(say(language, "Sound", "Som")), Content::Pad(pad)).draw(canvas);
    }),
    ("foreign-value", START, |canvas, language| {
        let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
            let (name, value) = [("Wi-Fi", "Кафе Пушкинъ"), ("NFC", LINK)][index];
            let delete = Action::hold(say(language, "Delete", "Apagar"));
            show(Row::new(name, delete).detail(Detail::Text(Name(value).into())));
        };
        let list = List { count: 2, selected: 1, row: &row, empty: None };
        View::new(say(language, "Last ones", "Últimos"), Content::List(list)).draw(canvas);
    }),
    ("foreign-name-and-value", after(1000), |canvas, language| {
        let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| {
            let delete = Action::hold(say(language, "Delete", "Apagar"));
            show(Row::new(Name(say(language, LONG[0].0, LONG[0].1)), delete).detail(Detail::Text(Name(LINK).into())));
        };
        let list = List { count: 6, selected: 0, row: &row, empty: None };
        View::new(say(language, "Last ones", "Últimos"), Content::List(list)).draw(canvas);
    }),
    ("few-keys", START, |canvas, language| {
        let pad = Pad {
            vertical: Axis::Adjust("Volume"),
            horizontal: Axis::Pair(None, Some(Side::once(say(language, "Input", "Fonte")))),
            center: Action::press("OK").sends(),
            pressed: None,
        };
        View::new(Name(say(language, "Sound", "Som")), Content::Pad(pad)).draw(canvas);
    }),
    ("remote-long-name", START, |canvas, language| {
        let pad = Pad {
            vertical: Axis::Pair(
                Some(Side::once(say(language, "Up", "Cima"))),
                Some(Side::once(say(language, "Down", "Baixo"))),
            ),
            horizontal: Axis::Pair(
                Some(Side::once(say(language, "Left", "Esq."))),
                Some(Side::once(say(language, "Right", "Dir."))),
            ),
            center: Action::press("OK").sends(),
            pressed: None,
        };
        View::new(Name("Living_room_TV_upstairs_2.ir"), Content::Pad(pad)).draw(canvas);
    }),
    ("long-password", START, |canvas, language| {
        let empty = || Keyboard::new(Alphabet::Password, 63);
        let keyboard = empty().with_text(&LINK[..63]).unwrap_or_else(empty);
        typing(canvas, language, &keyboard, say(language, "Password", "Senha"));
    }),
    ("full-name", START, |canvas, language| {
        let empty = || Keyboard::new(Alphabet::Name, 30);
        let keyboard = empty().with_text(LONG[2].0).unwrap_or_else(empty);
        typing(canvas, language, &keyboard, say(language, "Name", "Nome"));
    }),
    ("foreign-name", START, |canvas, language| {
        let empty = || Keyboard::new(Alphabet::Name, 30);
        let mut keyboard = empty().with_text("東京  2").unwrap_or_else(empty);
        for key in [Key::Left, Key::Down, Key::Down, Key::Down, Key::Down] {
            keyboard.touch(Touch::Press(key), false, Turn::Landscape, 0);
        }
        typing(canvas, language, &keyboard, say(language, "Name", "Nome"));
    }),
    ("long-name-to-save", START, |canvas, language| {
        let empty = || Keyboard::new(Alphabet::Name, 30);
        let mut keyboard = empty().with_text("portao_do_estacionamento_2").unwrap_or_else(empty);
        for key in [Key::Left, Key::Down, Key::Down, Key::Down, Key::Down] {
            keyboard.touch(Touch::Press(key), false, Turn::Landscape, 0);
        }
        typing(canvas, language, &keyboard, say(language, "Name", "Nome"));
    }),
    ("long-name-in-the-middle", START, |canvas, language| {
        let empty = || Keyboard::new(Alphabet::Name, 30);
        let name = "Controle do portão da garagem do prédio";
        let mut keyboard = empty().with_text(name).unwrap_or_else(empty);
        for key in [Key::Up].into_iter().chain([Key::Left; 20]) {
            keyboard.touch(Touch::Press(key), false, Turn::Landscape, 0);
        }
        typing(canvas, language, &keyboard, say(language, "Name", "Nome"));
    }),
    ("longest-name-to-save", START, |canvas, language| {
        let empty = || Keyboard::new(Alphabet::Name, 30);
        let name = "Controle do portão da garagem do prédio da minha avó na praia 12";
        let mut keyboard = empty().with_text(name).unwrap_or_else(empty);
        for key in [Key::Left, Key::Down, Key::Down, Key::Down, Key::Down] {
            keyboard.touch(Touch::Press(key), false, Turn::Landscape, 0);
        }
        typing(canvas, language, &keyboard, say(language, "Name", "Nome"));
    }),
    ("foreign-name-in-use", START, |canvas, language| {
        let empty = || Keyboard::new(Alphabet::Name, 30);
        let mut keyboard = empty().with_text("東京").unwrap_or_else(empty);
        for key in [Key::Left, Key::Down, Key::Down, Key::Down, Key::Down] {
            keyboard.touch(Touch::Press(key), false, Turn::Landscape, 0);
        }
        keyboard.offer("東京 2");
        typing(canvas, language, &keyboard, say(language, "Name", "Nome"));
    }),
    ("long-prompt", START, |canvas, language| {
        Prompt {
            who: Who::Mod(say(language, "Weather for the whole south", "Previsão do litoral todo")),
            what: say(language, "Let it always change the SD card files?", "Deixar sempre mudar os arquivos do SD?"),
            no: say(language, "No", "Não"),
            yes: Action::hold(say(language, "Allow", "Permitir")),
        }
        .draw(canvas);
    }),
    ("long-site", START, |canvas, language| {
        Prompt {
            who: Who::Site("github.com.login-verify.example.com"),
            what: say(language, "wants you to log in", "pede para entrar"),
            no: say(language, "No", "Não"),
            yes: Action::press(say(language, "Log in", "Entrar")),
        }
        .draw(canvas);
    }),
    ("unknown-site", START, |canvas, language| {
        Prompt {
            who: Who::Unknown { words: say(language, "Unknown site", "Site desconhecido"), number: "3F2A 91C0" },
            what: say(language, "wants you to log in", "pede para entrar"),
            no: say(language, "No", "Não"),
            yes: Action::press(say(language, "Log in", "Entrar")),
        }
        .draw(canvas);
    }),
    ("long-menu", START, |canvas, language| menu(canvas, language, FILE, 0)),
    ("long-menu-choice", START, |canvas, language| menu(canvas, language, FILE, 1)),
    ("menu-gone-by", after(60_000), |canvas, language| menu(canvas, language, LONGER, 0)),
    ("three-facts", START, |canvas, language| {
        let facts = [
            Fact::new(say(language, "Mode", "Modo"), say(language, "Cool", "Frio")),
            Fact { sideways: true, ..Fact::new(say(language, "Fan", "Vento"), say(language, "High", "Forte")) },
            Fact::new(say(language, "Swing", "Aletas"), say(language, "On", "Sim")),
        ];
        let value = Value {
            number: "23°",
            facts: &facts,
            state: say(language, "Sent: off", "Enviado: desligar"),
            is_off: true,
            sends: true,
            pressed: None,
        };
        let action = Some(Action::press(say(language, "Turn on", "Ligar")).sends());
        View { action, ..View::new(Name(say(language, "Bedroom AC", "Ar do quarto")), Content::Value(value)) }
            .draw(canvas);
    }),
    ("two-long-facts", START, |canvas, language| {
        let automatic = say(language, "Automatic", "Automático");
        let facts = [
            Fact::new(say(language, "Mode", "Modo"), automatic),
            Fact { sideways: true, ..Fact::new(say(language, "Fan", "Vento"), automatic) },
        ];
        air(canvas, language, &facts);
    }),
    ("three-long-facts", START, |canvas, language| {
        let facts = [
            Fact::new(say(language, "Mode", "Modo"), say(language, "Dehumidify", "Desumidificar")),
            Fact {
                sideways: true,
                ..Fact::new(say(language, "Fan", "Vento"), say(language, "Automatic", "Automático"))
            },
            Fact::new(say(language, "Swing", "Aletas"), say(language, "Up and down", "Para cima e para baixo")),
        ];
        air(canvas, language, &facts);
    }),
    ("wide-fact", START, |canvas, language| {
        let mode = Fact::new(say(language, "Mode", "Modo"), say(language, "Dehumidify", "Aquecimento"));
        let facts = [Fact { sideways: true, ..mode }];
        let value = Value {
            number: "23°",
            facts: &facts,
            state: say(language, "Sent", "Enviado"),
            is_off: false,
            sends: true,
            pressed: None,
        };
        let action = Some(Action::press(say(language, "Turn off", "Desligar")).sends());
        View { action, ..View::new(Name(say(language, "Bedroom AC", "Ar do quarto")), Content::Value(value)) }
            .draw(canvas);
    }),
    ("long-gate", START, |canvas, language| gate(canvas, language, FILE)),
    ("gate-going-by", after(1500), |canvas, language| gate(canvas, language, LONGER)),
    ("gate-gone-by", after(60_000), |canvas, language| gate(canvas, language, LONGER)),
    ("long-hold", START, |canvas, language| gate(canvas, language, TYPED)),
    ("wide-hold", START, |canvas, language| gate(canvas, language, GARAGE)),
    ("unseen-spaces", START, |canvas, language| gate(canvas, language, " Gate  2 ")),
    ("other-letters", START, |canvas, language| gate(canvas, language, "ворота 2.sub")),
    ("long-answers", after(60_000), |canvas, language| {
        let answers = [
            Action::press(say(language, "Keep", "Manter")),
            Action::press(say(language, "Rename", "Renomear")),
            Action::hold(say(language, "Delete", "Apagar")),
        ];
        let question =
            Question { icon: Icon::Radio, thing: Name(FILE), words: "", by: "", answers: &answers, selected: 0 };
        View::new(say(language, "Same name", "Nome repetido"), Content::Question(question)).draw(canvas);
    }),
    ("long-paused", after(1500), |canvas, language| {
        show_paused(language, LONGER, 40, &mut |view| view.draw(canvas));
    }),
    ("long-write", after(60_000), |canvas, language| {
        let message = Message {
            picture: Picture::Icon(Icon::Card),
            heading: say(language, "It stopped halfway", "Parou no meio"),
            body: say(language, "Hold it there again to go on", "Encoste de novo para continuar"),
            progress: Some(Progress::Known(40)),
        };
        let action = Some(Action::hold(say(language, "Write", "Gravar")).sends());
        View { action, ..View::new(Name(TYPED), Content::Message(message)) }.draw(canvas);
    }),
    ("long-journey", after(480), |canvas, language| {
        let journey = Journey {
            heading: say(language, "Writing the new version", "Gravando a versão nova"),
            body: say(language, "Keep the cable in until it starts again", "Não tire o cabo até ele ligar de novo"),
            percent: 0,
        };
        View::new(say(language, "Update", "Atualização"), Content::Journey(journey)).draw(canvas);
    }),
    ("long-loading", after(1000), |canvas, language| {
        let words = say(language, "Looking for what is new on the SD card", "Procurando o que há de novo no cartão SD");
        let back = Some(say(language, "Stop", "Parar"));
        View { back, ..View::new(say(language, "Update", "Atualização"), Content::Loading(words)) }.draw(canvas);
    }),
    ("long-in-use", START, |canvas, language| in_use(canvas, language)),
    ("long-in-use-wave", after(500), |canvas, language| in_use(canvas, language)),
    ("long-work", START, work),
    ("passcode-ten", START, |canvas, language| {
        let hint = say(language, "Wrong. Wait 240 s", "Errado. Espere 240 s");
        let heading = say(language, "Passcode", "Código");
        Passcode { heading, length: 10, given: 7, last: None, refused_for: None, waits: 0, hint }.draw(canvas);
    }),
];

fn gate(canvas: &mut Canvas<'_>, language: Language, name: &str) {
    let message = Message {
        picture: Picture::Icon(Icon::Radio),
        heading: say(language, "Press OK", "Aperte OK"),
        body: say(language, "It sends while you hold it", "Envia enquanto segura"),
        progress: None,
    };
    let action = Some(Action::at_once(say(language, "Send", "Enviar")).sends());
    let more = Some(say(language, "Details", "Detalhes"));
    View { action, more, ..View::new(Name(name), Content::Invite(message)) }.draw(canvas);
}

fn air(canvas: &mut Canvas<'_>, language: Language, facts: &[Fact<'_>]) {
    let value = Value {
        number: "23°",
        facts,
        state: say(language, "Sent", "Enviado"),
        is_off: false,
        sends: true,
        pressed: None,
    };
    let action = Some(Action::press(say(language, "More", "Mais")));
    View { action, ..View::new(Name(say(language, "Bedroom AC", "Ar do quarto")), Content::Value(value)) }.draw(canvas);
}

/// What to do with a thing. Only the title says which.
fn menu(canvas: &mut Canvas<'_>, language: Language, name: &str, selected: usize) {
    let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
        show(match index {
            0 => Row::of(Action::hold(say(language, "Send", "Enviar")).sends().harmless()),
            1 => Row::new(say(language, "Mode", "Modo"), Action::press(say(language, "Change", "Mudar")).sends())
                .detail(Detail::Choice(say(language, "Cool", "Frio").into())),
            _ => Row::of(Action::press(say(language, "Details", "Detalhes"))),
        });
    };
    let list = List { count: 3, selected, row: &row, empty: None };
    View::new(Name(name), Content::Menu(list)).draw(canvas);
}

/// A thing with a long name while it is in use: OK does nothing here.
fn in_use(canvas: &mut Canvas<'_>, language: Language) {
    let message = Message {
        picture: Picture::Emitting(Icon::Badge),
        heading: say(language, "On", "Ativo"),
        body: say(language, "Hold it to the reader", "Encoste no leitor"),
        progress: None,
    };
    let back = Some(say(language, "Stop", "Parar"));
    let name = Name(say(language, "Badge of the new office", "Crachá do escritório novo"));
    View { back, ..View::new(name, Content::Message(message)) }.draw(canvas);
}

fn work(canvas: &mut Canvas<'_>, language: Language) {
    let message = Message {
        picture: Picture::Icon(Icon::Card),
        heading: say(language, "Reading", "Lendo"),
        body: say(language, "11 of 16 parts", "11 de 16 partes"),
        progress: Some(Progress::Known(68)),
    };
    let back = Some(say(language, "Stop", "Parar"));
    View { back, ..View::new(Name(FILE), Content::Message(message)) }.draw(canvas);
}

fn list(canvas: &mut Canvas<'_>, language: Language, count: usize, selected: usize) {
    let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
        let (english, portuguese) = LONG[index % LONG.len()];
        let send = Action::hold(say(language, "Send", "Enviar")).sends().harmless();
        show(Row::new(Name(say(language, english, portuguese)), send).icon(Icon::Radio));
    };
    let empty = Message {
        picture: Picture::Icon(Icon::Radio),
        heading: say(language, "None yet", "Nenhum ainda"),
        body: say(language, "Read the first", "Leia o primeiro"),
        progress: None,
    };
    let content = Content::List(List { count, selected, row: &row, empty: Some(empty) });
    View {
        action: Some(Action::press(say(language, "Read", "Ler"))),
        ..View::new(say(language, "Remotes", "Controles"), content)
    }
    .draw(canvas);
}

fn choices(canvas: &mut Canvas<'_>, language: Language, selected: usize) {
    let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
        let change = Action::press(say(language, "Change", "Mudar"));
        show(match index {
            0 => {
                let region = say(language, "South and Central America", "América do Sul e América Central");
                Row::new(say(language, "Region", "Região"), change).detail(Detail::Choice(region.into()))
            }
            1 => Row::fact(
                say(language, "Last backup", "Última cópia"),
                say(language, "yesterday at 14:32, by cable", "ontem às 14:32, pelo cabo"),
            ),
            _ => Row::new("Bluetooth", change).detail(Detail::Switch(true)),
        });
    };
    let content = Content::List(List { count: 3, selected, row: &row, empty: None });
    View::new(say(language, "Settings", "Ajustes"), content).draw(canvas);
}

fn details(canvas: &mut Canvas<'_>, first: i32) {
    let facts = [Fact::new("Tag", "NTAG215"), Fact::new("Link", LINK), Fact::new("Bytes", "504")];
    View::new("Tag", Content::Details(Details { facts: &facts, scroll: &Scroll::down(first) })).draw(canvas);
}

fn typing(canvas: &mut Canvas<'_>, language: Language, keyboard: &Keyboard, title: &str) {
    let words = Commands {
        save: say(language, "Save", "Salvar"),
        space: say(language, "Space", "Espaço"),
        erase: say(language, "Delete", "Apagar"),
        all: say(language, "All", "Tudo"),
        taken: say(language, "Name in use", "Nome em uso"),
    };
    View::new(title, Content::Keyboard { keyboard, words }).draw(canvas);
}

fn long_keys(canvas: &mut Canvas<'_>, language: Language, pressed: Key) {
    let pad = Pad {
        vertical: Axis::Adjust(say(language, "Temperature", "Temperatura")),
        horizontal: Axis::Adjust(say(language, "Channel", "Canal")),
        center: Action::press(say(language, "Pause", "Pausar")).sends(),
        pressed: Some(pressed),
    };
    View::new(Name(say(language, "Sound", "Som")), Content::Pad(pad)).draw(canvas);
}

/// A choice that cannot be taken back: what is older goes at once.
fn keep_for(canvas: &mut Canvas<'_>, language: Language) {
    let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| {
        let change = Action::press(say(language, "Change", "Mudar")).commits();
        let kept = Detail::Choice(say(language, "7 days", "7 dias").into());
        show(Row::new(say(language, "Keep for", "Guardar por"), change).detail(kept));
    };
    let list = List { count: 1, selected: 0, row: &row, empty: None };
    View::new(say(language, "Signals", "Sinais"), Content::List(list)).draw(canvas);
}
