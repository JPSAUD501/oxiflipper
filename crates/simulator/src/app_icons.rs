// SPDX-License-Identifier: GPL-3.0-only

//! The pictures of the external apps, together: in the rows of their list, and then by themselves, light and dark.

use std::{error::Error, path::Path};

use oxiflipper_apps::{Visit, each};
use oxiflipper_design::{
    Action, Area, Canvas, Content, Drawing, Fit, Frame, HEIGHT, List, Moment, Name, Row, Turn, View, WIDTH,
};
use oxiflipper_kit::{App, Both, Group, Language};

use oxiflipper_pictures::Sheet;

use crate::gallery;

struct Entry {
    name: Both<&'static str>,
    group: Group,
    icon: Drawing<'static>,
}

#[derive(Default)]
struct Entries(Vec<Entry>);

impl Visit for Entries {
    fn visit<A: App + 'static>(&mut self) {
        let (name, group) = (A::ABOUT.name, A::ABOUT.group);
        self.0.extend(A::ICON.map(|icon| Entry { name, group, icon }));
    }
}

/// Where a person finds them, in this order. Some groups of the card are one to them.
const LISTS: [(Both<&str>, &[Group]); 9] = [
    (Both { english: "Games", portuguese: "Jogos" }, &[Group::Games]),
    (Both { english: "Cards", portuguese: "Cartões" }, &[Group::Nfc, Group::Rfid]),
    (Both { english: "Keys", portuguese: "Chaves" }, &[Group::IButton]),
    (Both { english: "Signals", portuguese: "Sinais" }, &[Group::SubGhz]),
    (Both { english: "Remotes", portuguese: "Controles" }, &[Group::Infrared]),
    (Both { english: "Pins", portuguese: "Pinos" }, &[Group::Gpio]),
    (Both { english: "Computer", portuguese: "PC" }, &[Group::Bluetooth, Group::Usb]),
    (Both { english: "Sound", portuguese: "Som" }, &[Group::Media]),
    (Both { english: "Tools", portuguese: "Utilitários" }, &[Group::Tools]),
];

pub fn write(folder: &Path) -> Result<(), Box<dyn Error>> {
    let mut entries = Entries::default();
    each(&mut entries);
    let entries = entries.0;
    for (language, suffix) in [(Language::English, "en"), (Language::Portuguese, "pt-BR")] {
        for (turn, held, columns, most) in [(Turn::Landscape, "landscape", 6, 4), (Turn::Portrait, "portrait", 8, 7)] {
            let name = format!("apps.{held}.{suffix}");
            let mut frames = Vec::new();
            for (title, groups) in &LISTS {
                let mut found: Vec<_> = entries.iter().filter(|entry| groups.contains(&entry.group)).collect();
                found.sort_by_key(|entry| entry.name.of(language).to_lowercase());
                for some in found.chunks(most) {
                    let frame = list(some, title.of(language), frames.len(), language, turn);
                    gallery::check(&name, &frame, Fit::Shortened)?;
                    frames.push(frame);
                }
            }
            Sheet { scale: 3, columns, turn }.save(&frames, &folder.join(format!("{name}.png")))?;
        }
    }
    let frames =
        [false, true].into_iter().flat_map(|is_dark| entries.chunks(PLACES).map(move |some| bare(some, is_dark)));
    let sheet = Sheet { scale: 4, columns: entries.len().div_ceil(PLACES), turn: Turn::Landscape };
    sheet.save(&frames.collect::<Vec<_>>(), &folder.join("apps.png"))
}

/// Another row is chosen in each picture.
fn list(some: &[&Entry], title: &str, number: usize, language: Language, turn: Turn) -> Frame {
    let open = Action::press(Both { english: "Open", portuguese: "Abrir" }.of(language));
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
        if let Some(entry) = some.get(at) {
            show(Row::new(Name(entry.name.of(language)), open).picture(&entry.icon));
        }
    };
    let list = List { count: some.len(), selected: number % some.len(), row: &row, empty: None };
    let mut frame = Frame::new();
    View::new(title, Content::List(list)).draw(&mut Canvas::new(&mut frame, turn, Moment::default()));
    frame
}

const ACROSS: usize = 12;
const PLACES: usize = ACROSS * 5;

fn bare(some: &[Entry], is_dark: bool) -> Frame {
    let mut frame = Frame::new();
    let mut canvas = Canvas::new(&mut frame, Turn::Landscape, Moment::default());
    for (at, entry) in some.iter().enumerate() {
        canvas.draw(&entry.icon, 5 + (at % ACROSS * 10) as i32, 5 + (at / ACROSS * 11) as i32);
    }
    if is_dark {
        canvas.select(Area::new(0, 0, WIDTH as i32, HEIGHT as i32));
    }
    frame
}
