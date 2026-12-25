// SPDX-License-Identifier: GPL-3.0-only

//! The files of the SD card. It is begun: it lets the person pick a file or a folder for another area, and the list of
//! all files, with what can be done to them, is missing. So the menu does not have it yet.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_design::{
    Action, Content, Icon, Key, Line, List, Message, Name, Picture, Row, Signal, Touch, View, leap,
};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_ui::{
    Answer, Area, Around, Both, Card, CardTrouble, Change, Ending, Errand, Kinds, Language, Nature, NoOptions, Pick,
    Says, Shown, Sight, Step, Title, To, Told,
    settings::{Files as Options, Order},
    words::common,
};

mod entries;

use entries::{Entries, Entry};

const FILES: Both = Both("Files", "Arquivos");
const OPENING: Both = Both("Opening", "Abrindo");
const USE_THIS: Both = Both("Use this", "Usar esta");
const NOT_ALL: Both = Both("Not all fit", "Só cabe isto");
const NONE: Both = Both("None here", "Nenhum aqui");
const DOES_NOT_OPEN: Both = Both("It does not open", "Não abre");
const TOO_LONG: Both = Both("Its name is too long", "O nome é longo demais");

pub struct Files {
    pick: Pick,
    /// The one that is open, which is in the one where the person began.
    folder: Line,
    screen: Screen,
    order: Order,
    /// Whether it shows what the computer hides.
    hidden: bool,
}

#[allow(clippy::large_enum_variant, reason = "there is no heap to put the names in")]
enum Screen {
    Opening { entries: Entries },
    List { entries: Entries, selected: usize },
    Problem(ProblemCode),
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Work {
    /// Goes through a folder, and gives each thing in it as [`Found`], in any order.
    List { folder: Line },
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self {
            Self::List { .. } => Effect::Reads,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::List { .. } => "files.list",
        }
    }
}

/// One thing in a folder.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Found {
    pub name: Line,
    pub is_folder: bool,
}

impl Files {
    fn open_folder(&mut self, folder: Line) {
        (self.folder, self.screen) = (folder, Screen::Opening { entries: Entries::new(self.order) });
    }

    /// The path of something in the folder that is open, if there is room for it.
    fn path(&self, name: &str) -> Option<Line> {
        let folder = self.folder.as_str().trim_end_matches('/');
        let path = Line::from_format(format_args!("{folder}/{name}"));
        (path.as_str().len() == folder.len() + 1 + name.len()).then_some(path)
    }

    /// The folder that this one is in.
    fn above(&self) -> Option<Line> {
        let (above, _) = self.folder.as_str().trim_end_matches('/').rsplit_once('/')?;
        (!above.is_empty()).then(|| Line::of(above))
    }

    fn rows(&self, entries: &Entries) -> usize {
        usize::from(self.pick.takes_folder) + entries.count() + usize::from(entries.is_cut())
    }

    /// What is on a row of the list, when it is something in the folder.
    fn at<'e>(&self, entries: &'e Entries, row: usize) -> Option<Entry<'e>> {
        entries.get(row.checked_sub(usize::from(self.pick.takes_folder))?)
    }

    fn show_list(&self, entries: &Entries, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let picks = Action::press(sight.say(common::USE));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(match self.at(entries, at) {
                Some(Entry { name, is_folder: true }) => {
                    Row::new(Name(name), Action::press(sight.say(common::OPEN))).icon(Icon::Folder)
                }
                Some(Entry { name, .. }) => Row::new(Name(name), picks),
                None if at == 0 && self.pick.takes_folder => Row::new(sight.say(USE_THIS), picks).icon(Icon::Check),
                None => Row::fact(sight.say(NOT_ALL), ""),
            });
        };
        let mut kinds = Line::default();
        for (at, end) in self.pick.files.all().enumerate() {
            let _ = core::fmt::Write::write_fmt(&mut kinds, format_args!("{}{end}", if at == 0 { "" } else { ", " }));
        }
        let kinds = kinds.as_str();
        let body = match sight.language() {
            Language::English => Line::from_format(format_args!("It looks for {kinds} files")),
            Language::Portuguese => Line::from_format(format_args!("Procura arquivos {kinds}")),
        };
        let empty = Message {
            picture: Picture::Icon(Icon::Folder),
            heading: sight.say(NONE),
            body: body.as_str(),
            progress: None,
        };
        let list = List { count: self.rows(entries), selected, row: &row, empty: Some(empty) };
        to.view("pick", &View::new(self.pick.title.label(sight.language()), Content::List(list)));
    }
}

impl Area for Files {
    const CARD: Card = Card {
        name: "files",
        title: FILES,
        icon: Icon::Folder,
        is_in_menu: false,
        entries: &[],
        files: &[],
        operations: &[],
        guests: &[],
    };
    type Options = NoOptions;
    type Work = Work;
    type Found = Found;
    type Held = ();

    fn open(to: To<'_>, around: &mut Around<'_, '_, NoOptions>) -> Option<Self> {
        let To::Errand(Errand::Pick(pick)) = to else { return None };
        let Options { order, hidden, .. } = around.settings().files;
        let screen = Screen::Opening { entries: Entries::new(order) };
        Some(Self { folder: pick.folder.clone(), pick: pick.clone(), screen, order, hidden })
    }

    fn nature(&self) -> Nature {
        let says = match self.screen {
            Screen::Problem(_) => Says::Signal(Signal::Failed),
            Screen::Opening { .. } | Screen::List { .. } => Says::Nothing,
        };
        Nature { says, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let title = self.pick.title.label(sight.language());
        match &self.screen {
            Screen::Opening { .. } => {
                to.view("pick.opening", &View::new(title, Content::Loading(sight.say(OPENING))));
            }
            Screen::List { entries, selected } => self.show_list(entries, *selected, to, sight),
            Screen::Problem(code) => {
                let body = match code {
                    ProblemCode::TooLong => TOO_LONG.of(sight.language()),
                    _ => "",
                };
                let heading = sight.say(DOES_NOT_OPEN);
                let message = Message { picture: Picture::Icon(Icon::Folder), heading, body, progress: None };
                to.view("pick.problem", &View::new(title, Content::Message(message)));
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, NoOptions>) -> Step {
        if touch == Touch::Press(Key::Back) {
            // What did not open leads nowhere but out.
            let is_problem = matches!(self.screen, Screen::Problem(_));
            let above = self.above().filter(|_| !is_problem && self.folder != self.pick.folder);
            let Some(above) = above else { return Step::Leave };
            self.open_folder(above);
            return Change::Returned.into();
        }
        let Screen::List { entries, selected } = &self.screen else { return Change::Stay.into() };
        if !is_ok {
            let selected = leap(*selected, self.rows(entries), touch);
            if let Screen::List { selected: now, .. } = &mut self.screen {
                *now = selected;
            }
            return Change::Moved.into();
        }
        let Some(Entry { name, is_folder }) = self.at(entries, *selected) else {
            return Step::Give(Answer::Path(self.folder.clone()));
        };
        match self.path(name) {
            Some(path) if is_folder => self.open_folder(path),
            Some(path) => return Step::Give(Answer::Path(path)),
            None => self.screen = Screen::Problem(ProblemCode::TooLong),
        }
        Change::Opened.into()
    }

    fn stop(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        Step::Leave
    }

    fn work(&self) -> Option<Work> {
        matches!(self.screen, Screen::Opening { .. }).then(|| Work::List { folder: self.folder.clone() })
    }

    fn begins(&mut self, work: &Work) {
        let Work::List { folder } = work;
        self.open_folder(folder.clone());
    }

    fn heard(&mut self, _: &Work, told: Told<Found>, _: &mut Around<'_, '_, NoOptions>) -> Step {
        let Screen::Opening { entries } = &mut self.screen else { return Change::Stay.into() };
        self.screen = match told {
            Told::Found(Found { name, is_folder }) => {
                // A name that begins with a dot is one that the computer hides.
                let is_wanted = (self.hidden || !name.as_str().starts_with('.'))
                    && (is_folder || self.pick.files.have(name.as_str()));
                if is_wanted {
                    entries.push(name.as_str(), is_folder);
                }
                return Change::Stay.into();
            }
            Told::Over(Ending::Done) => {
                Screen::List { entries: core::mem::replace(entries, Entries::new(self.order)), selected: 0 }
            }
            Told::Over(Ending::Failed(ProblemCode::NotFound)) if self.above().is_some() => {
                // It is gone, so the person begins in the nearest folder that is there.
                let above = self.above().unwrap_or_default();
                self.pick.folder = above.clone();
                self.open_folder(above);
                return Change::Stay.into();
            }
            Told::Over(Ending::Failed(code)) => match CardTrouble::of(code) {
                Some(trouble) => return Step::Card(trouble.titled(self.pick.title.clone())),
                None => Screen::Problem(code),
            },
            Told::Progress { .. } | Told::Over(Ending::Stopped) => return Change::Stay.into(),
        };
        Change::Opened.into()
    }

    fn is_unsaved(&self) -> bool {
        false
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        let order = Order::FoldersFirst;
        let folder = || Line::of("/ext/infrared");
        let list = |names: &[(&str, bool)]| {
            let mut entries = Entries::new(order);
            names.iter().for_each(|(name, is_folder)| entries.push(name, *is_folder));
            Screen::List { entries, selected: 0 }
        };
        let remote = |screen| {
            let title = Title::Ours(Both("Which remote", "Qual controle"));
            let files = Kinds::new(&[".ir"]).unwrap_or_default();
            let pick = Pick { title, files, takes_folder: false, folder: folder() };
            Self { pick, folder: folder(), screen, order, hidden: false }
        };
        let some = [("TV da sala.ir", false), ("Ar.ir", false), ("assets", true)];
        give("", remote(list(&some)));
        give("empty", remote(list(&[])));
        let mut entries = Entries::new(order);
        (0..101).for_each(|_| entries.push("Key", true));
        give("too-many", remote(Screen::List { entries, selected: 99 }));
        let title = Title::Ours(Both("Where to", "Para onde"));
        let pick = Pick { title, files: Kinds::none(), takes_folder: true, folder: folder() };
        give("folder", Self { pick, folder: folder(), screen: list(&some[2..]), order, hidden: false });
        let files = Kinds::new(&[".bmp", ".png"]).unwrap_or_default();
        let title = Title::Theirs(Line::of("Wallpaper"));
        let pick = Pick { title, files, takes_folder: false, folder: folder() };
        give("script", Self { pick, folder: folder(), screen: list(&[("beach.png", false)]), order, hidden: false });
        give("", remote(Screen::Opening { entries: Entries::new(order) }));
        give("", remote(Screen::Problem(ProblemCode::Failed)));
        give("too-long", remote(Screen::Problem(ProblemCode::TooLong)));
    }
}
