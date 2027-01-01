// SPDX-License-Identifier: GPL-3.0-only

//! What each screen of this part looks like.

use oxiflipper_design::{Action, Content, Detail, Dialing, Label, Line, List, Name, Row, View};
use oxiflipper_tags::{commands, show_saved};
use oxiflipper_ui::{Language, NewNames, Shown, Sight, words::common};

use super::number_rows;
use crate::{
    Options, Rfid,
    card::{BYTES, LOOKS_WRONG, bytes, numbers, wrong},
    screen::Screen,
    view::{DONE, show_any},
};

pub(crate) fn show(area: &Rfid, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let language = sight.language();
    match &area.screen {
        Screen::Naming { naming, .. } => naming.show(&area.wanted(NewNames::of(sight.settings)), to),
        Screen::Saved { name, problem } => show_saved(name.as_str(), *problem, to, language),
        Screen::Numbers { selected, .. } => show_numbers(area, *selected, to, sight),
        Screen::Dial { dial, at } => {
            let Some(number) = area.draft.and_then(|draft| numbers(&draft).nth(*at)) else { return };
            // "At most" is too wide beside a twelve-digit largest, so the note is as short as the Portuguese one.
            let note: Line = match language {
                Language::English => Line::from_format(format_args!("Max {}", number.most)),
                Language::Portuguese => Line::from_format(format_args!("Até {}", number.most)),
            };
            let fits = dial.text().parse().is_ok_and(|value: u64| value <= number.most);
            let action = fits.then(|| Action::press(sight.say(DONE)));
            let content = Content::Dial(Dialing { dial, unit: "", note: note.as_str() });
            to.view("number", &View { action, ..View::new(sight.say(number.words), content) });
        }
        Screen::Bytes { keyboard, of } => {
            let words = commands(language, DONE, LOOKS_WRONG);
            let number = of.and_then(|at| numbers(&area.draft?).nth(at));
            let (name, title) = number.map_or(("bytes", BYTES), |number| ("number", number.words));
            to.view(name, &View::new(sight.say(title), Content::Keyboard { keyboard, words }));
        }
        _ => show_any(area, to, sight),
    }
}

fn show_numbers(area: &Rfid, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let Some(draft) = area.draft else { return };
    let change = Action::press(sight.say(common::CHANGE));
    let count = number_rows(&draft);
    let done = Action::press(sight.say(DONE));
    let done = if area.is_saved() { done.commits() } else { done };
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
        if at + 1 == count {
            return show(Row::of(done));
        }
        let mut numbers = numbers(&draft);
        if let Some(number) = numbers.nth(at) {
            let value = number.shown();
            return show(Row::new(sight.say(number.words), change).detail(Detail::Text(Name(value.as_str()).into())));
        }
        if at + 2 + usize::from(wrong(&draft).is_some()) == count {
            let bytes = bytes(&draft);
            return show(Row::new(sight.say(BYTES), change).detail(Detail::Text(Name(bytes.as_str()).into())));
        }
        let what = wrong(&draft).map_or("", |what| sight.say(what));
        show(Row::fact(sight.say(LOOKS_WRONG), what));
    };
    let name = area.hand.name();
    let title: Label<'_> = match area.is_saved() {
        true => Name(name.as_str()).into(),
        false => draft.protocol().name().into(),
    };
    let list = List { count, selected, row: &row, empty: None };
    // Done writes the file in the title.
    let content = if area.is_saved() { Content::Menu(list) } else { Content::List(list) };
    to.view("numbers", &View::new(title, content));
}
