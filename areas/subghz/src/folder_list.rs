// SPDX-License-Identifier: GPL-3.0-only

//! What is saved, folder by folder.

use oxiflipper_design::{
    Action, Content, Detail, Icon, Key, Line, List, Message, Name, Picture, Row, Text, Touch, View,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Both, CardTrouble, Change, Shown, Sight, Step, words::common};

use crate::{
    FOLDER, Folder, Options, Problem, Screen, Sent, Sheet, Subghz, folder::AUTOSAVE, name::icon_of, name_of, words,
};

const TO_SAVE_IT: Both = Both("Listen to a remote to save it", "Ouça um controle para salvar");
const THERE_ARE_MORE: Both = Both("There are more", "Há mais");
const USE_FOLDERS: Both = Both("Use folders", "Use pastas");
const TO_SEE_THEM: Both = Both("Put one in to see them", "Coloque um para ver");

impl Subghz {
    pub(crate) fn press_folder(&mut self, touch: Touch) -> Step {
        let Some(folder) = self.sheet.folder() else { return Change::Stay.into() };
        if folder.rows() == 0 {
            return self.go(Screen::Listen { is_on: true });
        }
        let Some(entry) = folder.get(self.row()) else { return Change::Stay.into() };
        let slash = if self.inside.as_str().is_empty() { "" } else { "/" };
        if entry.is_folder {
            let inside = Text::from_format(format_args!("{}{slash}{}", self.inside.as_str(), entry.name));
            self.inside = inside;
            self.list_again();
            return self.go(Screen::Folder);
        }
        let path = format_args!("{FOLDER}/{}{slash}{}", self.inside.as_str(), entry.name);
        self.path = Line::from_format(path);
        self.opened_of = None;
        if touch == Touch::Hold(Key::Ok) {
            self.way.top_mut().sent = Sent::Now(oxiflipper_ports::codes::Key::Ok);
            return Change::Moved.into();
        }
        self.go(Screen::Gate)
    }

    /// Out of the folder that is open. Whoever has the list reads it again.
    pub(crate) fn go_up(&mut self) {
        if !self.inside.as_str().is_empty() {
            let above = self.inside.as_str().rsplit_once('/').map_or("", |(above, _)| above);
            self.inside = Text::of(above);
            self.list_again();
        }
    }

    /// What is in the folder changed, or it is another one.
    pub(crate) fn list_again(&mut self) {
        if let Sheet::Folder(_) = self.sheet {
            self.sheet = Sheet::Nothing;
        }
    }

    /// There is no more to read of this folder.
    pub(crate) fn end_list(&mut self) {
        if !matches!(self.sheet, Sheet::Folder(_)) {
            self.sheet = Sheet::Folder(Folder::default());
        }
        if let Sheet::Folder(folder) = &mut self.sheet {
            folder.is_read = true;
        }
    }

    pub(crate) fn was_listed(&mut self, failure: Option<ProblemCode>) -> Step {
        if let Some(trouble) = failure.and_then(CardTrouble::of) {
            return Step::Card(trouble.saying(TO_SEE_THEM));
        }
        self.end_list();
        match failure {
            // Nobody saved anything yet, and the folder comes with the first one.
            None | Some(ProblemCode::NotFound) => Change::Moved.into(),
            Some(code) => self.fail_instead(Problem::file(words::DOES_NOT_OPEN, code)),
        }
    }

    pub(crate) fn show_folder(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let inside = self.inside.as_str().rsplit('/').next().unwrap_or_default();
        let view = |content| match inside {
            "" => View::new(sight.say(words::SAVED_ONES), content),
            _ if self.inside.as_str() == AUTOSAVE => View::new(sight.say(words::AUTOSAVED), content),
            folder => View::new(Name(folder), content),
        };
        let Some(folder) = self.sheet.folder() else {
            return to.view("saved", &view(Content::Loading(sight.say(common::OPENING))));
        };
        let sent = self.way.top().sent;
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let open = Action::press(sight.say(common::OPEN));
            show(match folder.get(at) {
                None => Row::fact(sight.say(THERE_ARE_MORE), sight.say(USE_FOLDERS)),
                Some(entry) if entry.is_folder && entry.name == AUTOSAVE && inside.is_empty() => {
                    Row::new(sight.say(words::AUTOSAVED), open).icon(Icon::Folder).detail(Detail::More)
                }
                Some(entry) if entry.is_folder => {
                    Row::new(Name(entry.name), open).icon(Icon::Folder).detail(Detail::More)
                }
                Some(entry) => {
                    let send = Action::hold(sight.say(common::SEND)).harmless().sends();
                    let is_sent = at == self.row() && sent != Sent::Nothing;
                    let detail = if is_sent { Detail::Chosen(true) } else { Detail::None };
                    let name = name_of(entry.name);
                    let row = Row::new(Name(name), open).held(send).detail(detail);
                    if let Some(icon) = icon_of(name) { row.icon(icon) } else { row }
                }
            });
        };
        let empty = Message {
            picture: Picture::Icon(Icon::Radio),
            heading: sight.say(words::NONE_YET),
            body: sight.say(TO_SAVE_IT),
            progress: None,
        };
        let list = List { count: folder.rows(), selected: self.row(), row: &row, empty: Some(empty) };
        let action = (folder.rows() == 0).then(|| Action::press(sight.say(words::LISTEN)));
        to.view("saved", &View { action, ..view(Content::List(list)) });
    }
}
