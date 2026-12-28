// SPDX-License-Identifier: GPL-3.0-only

//! What the screens of the [browser](crate::browser) show, and what other parts show in the same way.

use oxiflipper_design::{
    Action, Bytes, Commands, Content, Detail, Details, Fact, Label, List as Rows, Message, Name, Page, Picture,
    Reading, Row, Turn, View,
};
use oxiflipper_trash::Who;
use oxiflipper_ui::Language;

use crate::names::{grouped, kind_of, moment, size};
#[allow(clippy::wildcard_imports, reason = "it is the other half of the same thing")]
use crate::*;

pub(crate) const TRASH: Both = Both("Trash", "Lixeira");
pub(crate) const MORE: Both = Both("More", "Mais");
const EMPTY: Both = Both("Empty", "Vazia");
const SEARCHING: Both = Both("Searching", "Procurando");
const FIND: Both = Both("Find", "Procurar");
pub(crate) const DELETE: Both = Both("Delete", "Apagar");
const NOT_THERE: Both = Both("It was moved or deleted", "Foi movida ou apagada");
const WORKING_OUT: Both = Both("Working it out", "Contando");
const NOT_DONE: Both = Both("Not read", "Não leu");
pub(crate) const GO_BACK: Both = Both("Go back", "Voltar");
const UNKNOWN: Both = Both("Unknown", "Desconhecido");
/// A folder with more than this takes long enough to say so.
const MANY: u32 = 300;

pub(crate) type Seen<'a, 'b> = &'a Sight<'b, Options>;

pub(crate) type ShowRow<'a> = &'a mut dyn FnMut(Row<'_>);

/// What a list has that is not the same in all of them.
pub(crate) struct Listed<'a> {
    pub name: &'static str,
    pub title: Label<'a>,
    /// What its first row does is done to the folder in the title.
    pub is_of_title: bool,
    pub row: &'a dyn Fn(On<'_>, ShowRow<'_>),
    pub empty: Message<'a>,
    /// What OK does when it is empty.
    pub action: Option<Both>,
}

pub(crate) const fn blank<'a>(picture: Picture<'a>, heading: &'a str, body: &'a str) -> Message<'a> {
    Message { picture, heading, body, progress: None }
}

pub(crate) const fn message<'a>(picture: Picture<'a>, heading: &'a str, body: &'a str) -> Content<'a> {
    Content::Message(blank(picture, heading, body))
}

pub(crate) fn empty_folder<'a>(sight: Seen<'_, '_>) -> Message<'a> {
    let body = sight.say(Both("Copy or make something here", "Copie ou crie algo aqui"));
    blank(Picture::Dolphin, sight.say(EMPTY), body)
}

impl Files {
    /// What the person calls it.
    pub(crate) fn name(&self) -> &str {
        match &self.why {
            Why::Errand { name } if !name.as_str().is_empty() => name.as_str(),
            _ => split(self.path.as_str()).1,
        }
    }

    /// The name of the thing. The card itself has none.
    pub(crate) fn title<'a>(&'a self, sight: Seen<'_, '_>) -> Label<'a> {
        if self.path.as_str() == CARD { sight.say(FILES).into() } else { Name(self.name()).into() }
    }

    /// What the title says of the folder that is open.
    fn folder_title<'a>(&'a self, short: &'a mut Line, sight: Seen<'_, '_>) -> Label<'a> {
        let folder = self.folder.as_str();
        match sight.settings.files.path {
            _ if self.is_root() => sight.say(FILES).into(),
            PathShown::None => sight.say(FILES).into(),
            PathShown::Folder => Name(split(folder).1).into(),
            PathShown::Whole => Name(names::on_card(folder)).into(),
            PathShown::Short => {
                let (over, name) = split(folder);
                for one in names::on_card(over).split('/').filter_map(|one| one.chars().next()) {
                    let _ = write!(short, "{one}/");
                }
                let _ = write!(short, "{name}");
                Name(short.as_str()).into()
            }
        }
    }

    pub(crate) fn show_screen(&self, to: &mut Shown<'_>, sight: Seen<'_, '_>) {
        let title = self.title(sight);
        match &self.screen {
            Screen::List(list) => self.show_list(list, to, sight),
            Screen::Menu => self.show_menu(to, sight),
            Screen::Typing { naming, keyboard: typed, .. } => keyboard(*naming, typed, to, sight),
            Screen::Reader(reader) => show_reader(title, reader, to, sight),
            Screen::Details(known) => self.show_details(known, to, sight),
            Screen::Options { selected } => show_options(*selected, to, sight),
            Screen::Sizes { selected } => disks::show_sizes(*selected, to, sight),
            Screen::Lent => {
                if let Some(lent) = &sight.options.lent {
                    let is_on = sight.is_on(Beside::Disk);
                    let is_ending = !is_on && sight.is_at_work(Beside::Disk);
                    lent.show(if is_ending { How::Ending } else { How::Beside }, to, sight.language());
                }
            }
            Screen::Lend { lent, how } => lent.show(*how, to, sight.language()),
            Screen::Note(note, _) => self.show_note(*note, to, sight),
            Screen::Answer { is_over, .. } => {
                let title = sight.say(FILES);
                if *is_over {
                    let heading = sight.say(Both("Files read", "Arquivos lidos"));
                    return to.view("answer", &View::new(title, message(Picture::Icon(Icon::Check), heading, "")));
                }
                let content = Content::Loading(sight.say(Both("Reading files", "Lendo arquivos")));
                to.view("answer", &View { back: Some(sight.say(common::STOP)), ..View::new(title, content) });
            }
            _ => {}
        }
    }

    pub(crate) fn show_rows(&self, list: &List, listed: &Listed<'_>, to: &mut Shown<'_>, sight: Seen<'_, '_>) {
        let Listed { name, title, is_of_title, row, empty, action } = *listed;
        let back = list.is_searching().then(|| sight.say(common::STOP));
        if !list.was_there && (list.kind != Kind::Results || list.total == 0) {
            let seen = list.seen;
            let words = match sight.language() {
                _ if list.kind == Kind::Results => Line::of(sight.say(SEARCHING)),
                _ if seen <= MANY => Line::of(sight.say(common::OPENING)),
                Language::English => Line::from_format(format_args!("Putting {seen} files in order")),
                Language::Portuguese => Line::from_format(format_args!("Ordenando {seen} arquivos")),
            };
            return to.view(name, &View { back, ..View::new(title, Content::Loading(words.as_str())) });
        }
        let front = self.front(list.kind);
        let row = |at: usize, show: ShowRow<'_>| match list.on(front, at) {
            On::Unread => show(Row::coming()),
            on => row(on, show),
        };
        let rows = Rows { count: list.count(front), selected: list.selected, row: &row, empty: Some(empty) };
        let content = if is_of_title { Content::Menu(rows) } else { Content::List(rows) };
        let action = action.map(|words| Action::press(sight.say(words)));
        to.view(name, &View { back, action, ..View::new(title, content) });
    }

    /// Something in the folder that is open.
    pub(crate) fn show_thing(&self, thing: &rows::Row<'_>, list: &List, show: ShowRow<'_>, sight: Seen<'_, '_>) {
        let kind = list.kind;
        let path = join(self.folder.as_str(), thing.name).unwrap_or_default();
        let does = if kind == Kind::Pick && !thing.is_folder { common::USE } else { common::OPEN };
        let row = Row::new(Name(thing.name), Action::press(sight.say(does)));
        let row = row.icon(icon_of(path.as_str(), thing.is_folder));
        // An image is one there.
        let is_way = thing.is_folder || matches!(kind, Kind::Place(_));
        let is_lent = || self.is_lent(path.as_str(), sight);
        let row = if is_way {
            row.detail(Detail::More)
        } else if is_image(thing.name) && is_lent() {
            row.detail(Detail::Text(sight.say(Both("On the PC", "No PC")).into()))
        } else {
            row
        };
        // What can be done here is far below in a long list.
        let has_more = kind == Kind::Browse && list.is_long();
        show(if has_more { row.held(Action::hold(sight.say(MORE)).harmless()) } else { row });
    }

    fn is_lent(&self, path: &str, sight: Seen<'_, '_>) -> bool {
        let is_out = sight.is_on(Beside::Disk) || sight.is_at_work(Beside::Disk);
        is_out && sight.options.lent.as_ref().is_some_and(|lent| lent.path.as_str() == path)
    }

    fn show_list(&self, list: &List, to: &mut Shown<'_>, sight: Seen<'_, '_>) {
        let kind = list.kind;
        let (mut short, mut found) = (Line::default(), Line::default());
        let (name, title): (_, Label<'_>) = match kind {
            Kind::Trash => ("trash", sight.say(TRASH).into()),
            Kind::Results if list.seek == Some(Seek::Start) => ("found", sight.say(SEARCHING).into()),
            Kind::Results => {
                // There are more than what fits in the list.
                let plus = if list.is_cut { "+" } else { "" };
                let _ = match (list.total, sight.language()) {
                    (0, _) => found.write_str(sight.say(FIND)),
                    (count, Language::English) => write!(found, "{count}{plus} found"),
                    (1, Language::Portuguese) => found.write_str("1 achado"),
                    (count, Language::Portuguese) => write!(found, "{count}{plus} achados"),
                };
                ("found", found.as_str().into())
            }
            _ => ("list", self.folder_title(&mut short, sight)),
        };
        let row = |on: On<'_>, show: ShowRow<'_>| {
            let words = match (on, kind) {
                (On::Thing(thing), Kind::Trash | Kind::Results) => {
                    // Its folder is under it.
                    let (folder, name) = split(thing.name);
                    let row = Row::new(Name(name), Action::press(sight.say(common::OPEN)));
                    let row = row.icon(icon_of(thing.name, thing.is_folder));
                    let is_known = !folder.is_empty();
                    return show(if is_known { row.detail(Detail::Text(place(folder, sight))) } else { row });
                }
                (On::Thing(thing), _) => return self.show_thing(&thing, list, show, sight),
                (_, Kind::Trash) => Both("Empty it", "Esvaziar"),
                (_, Kind::Results) if list.failed.is_some() => common::TRY_AGAIN,
                (_, Kind::Results) => Both("New search", "Nova busca"),
                _ => MORE,
            };
            show(Row::of(Action::press(sight.say(words))));
        };
        let icon = |icon, heading: Both, body: Both| blank(Picture::Icon(icon), sight.say(heading), sight.say(body));
        let (empty, action) = match (kind, list.failed) {
            (Kind::Trash, _) => {
                let body = sight.say(Both("What is deleted can wait here", "O que é apagado pode esperar aqui"));
                (blank(Picture::Dolphin, sight.say(EMPTY), body), Some(common::CLOSE))
            }
            (Kind::Results, None) => {
                let body = Both("Try a shorter word", "Tente uma palavra menor");
                (icon(Icon::File, Both("Nothing found", "Nada encontrado"), body), Some(FIND))
            }
            (Kind::Results, Some(_)) => {
                let heading = Both("The search stopped", "A busca parou");
                (icon(Icon::SdCard, heading, card::NOT_READ), Some(common::TRY_AGAIN))
            }
            _ => (empty_folder(sight), Some(MORE)),
        };
        self.show_rows(list, &Listed { name, title, is_of_title: false, row: &row, empty, action }, to, sight);
    }

    fn show_menu(&self, to: &mut Shown<'_>, sight: Seen<'_, '_>) {
        let is_favorite = sight.favorites.row(&self.target()).is_some();
        let menu = self.menu(self.opens(sight.menu()), is_favorite);
        let row = |at: usize, show: ShowRow<'_>| {
            let Some(what) = menu.get(at) else { return };
            let words = sight.say(what.words());
            show(match what {
                Do::Favorite => {
                    Row::new(words, Action::press(sight.say(common::CHANGE))).detail(Detail::Switch(is_favorite))
                }
                // It comes back, and there is no question before it.
                Do::Restore => Row::of(Action::press(words).commits()),
                // It goes at once, whatever used the cable until now.
                Do::ToComputer => Row::of(Action::press(words).commits()),
                Do::Delete => Row::of(Action::press(words)).icon(Icon::Trash),
                _ => Row::of(Action::press(words)),
            });
        };
        let name = match self.source {
            Source::Trash { .. } => "trash.item",
            _ if self.is_folder => "folder",
            _ => "item",
        };
        let rows = Rows { count: menu.count(), selected: menu.row(self.chosen), row: &row, empty: None };
        to.view(name, &View::new(self.title(sight), Content::Menu(rows)));
    }

    pub(crate) fn show_note(&self, note: Note, to: &mut Shown<'_>, sight: Seen<'_, '_>) {
        let press = |words: Both| Some(Action::press(sight.say(words)));
        let picture = |icon| Picture::Icon(icon);
        let of_folder = Name(split(self.folder.as_str()).1);
        let of_mod;
        let title = self.title(sight);
        let close = press(common::CLOSE);
        let (name, title, content, action) = match note {
            Note::Gone => {
                let content = message(picture(Icon::Folder), sight.say(job::GONE), sight.say(NOT_THERE));
                ("gone", of_folder.into(), content, press(LIST))
            }
            Note::FolderNotRead(code) => {
                let (icon, mut heading, mut body) = match split_image(self.folder.as_str()) {
                    None => (
                        Icon::Folder,
                        Both("Folder not read", "Pasta não lida"),
                        Both("A computer may be able to repair the card", "Talvez um computador conserte o cartão"),
                    ),
                    Some(_) => (
                        Icon::Disk,
                        Both("Disk image not read", "Imagem não lida"),
                        Both("It is damaged, or of another kind", "Tem defeito, ou é de outro tipo"),
                    ),
                };
                if code == ProblemCode::Busy {
                    (heading, body) = job::IN_USE;
                }
                ("not-read", of_folder.into(), message(picture(icon), sight.say(heading), sight.say(body)), close)
            }
            Note::DoesNotOpen { is_full } => {
                let (heading, body) = match is_full {
                    true => (common::TOO_MANY, common::GO_BACK_A_FEW),
                    false => (common::DOES_NOT_OPEN, common::GO_BACK),
                };
                let content = message(picture(Icon::Warning), sight.say(heading), sight.say(body));
                ("problem", title, content, close)
            }
            Note::NobodyOpens => {
                let heading = sight.say(Both("It does not open", "Não abre"));
                let why = Both("No mod on the card opens it", "Nenhum mod do cartão abre");
                ("problem", title, message(picture(Icon::Mod), heading, sight.say(why)), None)
            }
            Note::NoMod => {
                let name = names::kind_of(self.path.as_str()).and_then(|kind| kind.of_mod).unwrap_or_default();
                let heading = sight.say(Both("Its mod is missing", "Falta o mod dele"));
                of_mod = match sight.language() {
                    Language::English => Line::from_format(format_args!("{name} opens it. Put its files back")),
                    Language::Portuguese => {
                        Line::from_format(format_args!("Quem abre é o {name}. Reponha os arquivos"))
                    }
                };
                let content = message(picture(Icon::Mod), heading, of_mod.as_str());
                ("no-mod", title, content, press(Both("Put back", "Repor")))
            }
            Note::TooLong => {
                let body = sight.say(Both("Use a computer for this one", "Use um computador para este"));
                ("too-long", title, message(picture(Icon::Warning), sight.say(NAME_TOO_LONG), body), close)
            }
            Note::Damaged => {
                let heading = sight.say(Both("Damaged", "Com defeito"));
                let body = sight.say(Both("It can only be deleted", "Só dá para apagar"));
                // It opens the question.
                ("text", title, message(picture(Icon::Warning), heading, body), press(DELETE))
            }
            Note::NotRead(ProblemCode::NotFound, _) => {
                let heading = sight.say(job::GONE);
                let body = sight.say(Both("It was moved or deleted", "Foi movido ou apagado"));
                ("problem", title, message(picture(Icon::Warning), heading, body), close)
            }
            Note::NotRead(_, reads) => {
                let heading = sight.say(Both("The card was not read", "O cartão não foi lido"));
                let body = sight.say(Both("Take it out and put it back", "Tire e ponha de novo"));
                let action = if reads == Reads::ForProgram { close } else { press(common::TRY_AGAIN) };
                ("problem", title, message(picture(Icon::SdCard), heading, body), action)
            }
            Note::NotSaved(code, naming) => {
                let is_new = matches!(naming, Naming::NewFolder(_));
                let (heading, why) = Task::Rename.trouble(code, self.writes_in_image());
                let heading = match (is_new, code) {
                    (true, ProblemCode::Busy | ProblemCode::FileInUse) | (false, _) => heading,
                    (true, _) => Both("Not saved", "Não salvou"),
                };
                let why = sight.say(why);
                (
                    "name.problem",
                    title,
                    message(picture(Icon::Warning), sight.say(heading), why),
                    press(common::TRY_AGAIN),
                )
            }
        };
        to.view(name, &View { action, ..View::new(title, content) });
    }

    fn show_details(&self, known: &Known, to: &mut Shown<'_>, sight: Seen<'_, '_>) {
        let language = sight.language();
        let waiting = sight.say(match known.end {
            None => WORKING_OUT,
            Some(Ending::Failed(ProblemCode::NotFound)) => job::GONE,
            Some(Ending::Failed(_)) => NOT_DONE,
            Some(_) => UNKNOWN,
        });
        let path = self.path.as_str();
        let is_folder = known.info.map_or(self.is_folder, |info| info.is_folder);
        let bytes = if is_folder { known.measured.map(|all| all.bytes) } else { known.info.map(|info| info.size) };
        let weight = bytes.map(|bytes| Line::of(size(bytes, language).as_str()));
        // Under that the size says it already.
        let exact = bytes.filter(|bytes| *bytes >= 1024).map(|bytes| grouped(bytes, language));
        let date = known.info.map(|info| moment(info.modified, language));
        let kind = match kind_of(path) {
            _ if is_folder => sight.say(FOLDER),
            Some(kind) => sight.say(kind.words),
            None if ending(path).is_empty() => sight.say(UNKNOWN),
            None => ending(path),
        };
        let or_waiting = |line: &'_ Option<Line>| line.clone().unwrap_or_else(|| Line::of(waiting));
        let (weight, date) = (or_waiting(&weight), or_waiting(&date));
        let mut md5 = Line::default();
        for byte in known.md5.iter().flatten() {
            let _ = write!(md5, "{byte:02x}");
        }
        let md5 = if known.md5.is_some() { md5.as_str() } else { waiting };
        let count = |of: fn(&Measured) -> u32| {
            known
                .measured
                .as_ref()
                .map_or_else(|| Line::of(waiting), |all| Line::of(grouped(of(all).into(), language).as_str()))
        };
        let (files, folders) = (count(|all| all.files), count(|all| all.folders));

        let mut facts = [Fact::new("", ""); 8];
        let mut all = 0;
        let mut add = |name: Both, value| {
            facts[all] = Fact::new(sight.say(name), value);
            all += 1;
        };
        let (when, by);
        if let Source::Trash { .. } = self.source {
            let kept = known.kept.as_ref();
            let unknown = if kept.is_some() { sight.say(UNKNOWN) } else { waiting };
            when = kept.and_then(|kept| kept.when).map(|when| moment(when, language));
            by = match kept.map(|kept| &kept.who) {
                Some(Who::Person) => Line::of(sight.say(Both("You", "Você"))),
                Some(Who::Program(name)) if !name.as_str().is_empty() => Line::of(name.as_str()),
                Some(Who::Program(_)) => Line::of(sight.say(Both("A program", "Um programa"))),
                Some(Who::Unknown) | None => Line::of(unknown),
            };
            let was_in = kept.and_then(|kept| kept.was_in.as_ref()).map_or(unknown, Line::as_str);
            add(Both("Was in", "Estava em"), was_in);
            add(Both("Deleted", "Apagado"), when.as_ref().map_or(unknown, Line::as_str));
            add(Both("By", "Por"), by.as_str());
        }
        add(Both("Size", "Tamanho"), weight.as_str());
        if !is_folder {
            add(Both("Type", "Tipo"), kind);
        }
        if !matches!(self.source, Source::Trash { .. }) {
            add(Both("Date", "Data"), date.as_str());
            // Whole, as every guide writes it.
            add(FOLDER, split(path).0);
        }
        if is_folder {
            add(Both("Files", "Arquivos"), files.as_str());
            add(Both("Folders", "Pastas"), folders.as_str());
        }
        if let Some(exact) = &exact {
            add(Both("Bytes", "Bytes"), exact.as_str());
        }
        if !is_folder {
            add(Both("MD5", "MD5"), md5);
        }
        let details = Details { facts: &facts[..all], scroll: &known.scroll };
        to.view("details", &View::new(self.title(sight), Content::Details(details)));
    }
}

pub(crate) const NAME_TOO_LONG: Both = Both("Name too long", "Nome longo demais");
/// What nothing brings back.
pub(crate) const ONLY_FOR_GOOD: Both = Both("For good", "De vez");
const FOLDER: Both = Both("Folder", "Pasta");

/// Where something is, as a person says it.
fn place<'a>(folder: &'a str, sight: Seen<'_, '_>) -> Label<'a> {
    let folder = names::on_card(folder);
    if folder.is_empty() { sight.say(card::TITLE).into() } else { Name(folder).into() }
}

fn icon_of(path: &str, is_folder: bool) -> Icon {
    if !is_folder {
        return kind_of(path).map_or(Icon::File, |kind| kind.icon);
    }
    match path.strip_prefix("/ext/") {
        Some("subghz") => Icon::Radio,
        Some("nfc") => Icon::Card,
        Some("infrared") => Icon::Remote,
        Some("lfrfid") => Icon::Badge,
        Some("ibutton") => Icon::Contact,
        Some("badusb") => Icon::Keyboard,
        Some("u2f") => Icon::Key,
        Some("apps") => Icon::Mod,
        _ => Icon::Folder,
    }
}

pub(crate) fn keyboard(naming: Naming, keyboard: &Keyboard, to: &mut Shown<'_>, sight: Seen<'_, '_>) {
    let (name, title) = match naming {
        Naming::Rename => ("name", Do::Rename.words()),
        Naming::New(_) => ("name", Both("New name", "Novo nome")),
        Naming::NewFolder(_) => ("new-folder", Do::NewFolder.words()),
        Naming::NewDisk { .. } => ("new-disk.name", Do::NewDisk.words()),
        Naming::Find => ("find", FIND),
    };
    let words = Commands {
        save: sight.say(if naming == Naming::Find { FIND } else { Both("Save", "Salvar") }),
        space: sight.say(Both("Space", "Espaço")),
        erase: sight.say(Both("Erase", "Apagar")),
        all: sight.say(Both("All", "Tudo")),
        taken: sight.say(Both("Name in use", "Nome em uso")),
    };
    to.view(name, &View::new(sight.say(title), Content::Keyboard { keyboard, words }));
}

fn show_reader(title: Label<'_>, reader: &Reader, to: &mut Shown<'_>, sight: Seen<'_, '_>) {
    let length = reader.length.unwrap_or(0) as usize;
    let Some(is_hex) = reader.is_hex else {
        return to.view("text", &View::new(title, Content::Loading(sight.say(common::OPENING))));
    };
    if length == 0 {
        let heading = sight.say(Both("Nothing in it", "Sem nada"));
        let body = sight.say(Both("The file is empty", "O arquivo está vazio"));
        let action = Some(Action::press(sight.say(common::CLOSE)));
        let content = message(Picture::Icon(Icon::File), heading, body);
        return to.view("text", &View { action, ..View::new(title, content) });
    }
    let (byte, part);
    let page = if is_hex {
        byte = |at| reader.byte(at);
        Page::of(Reading::Bytes(Bytes { count: length, byte: &byte, name: None }), &reader.scroll)
    } else {
        part = reader.part();
        let text = part.text();
        let after = length.saturating_sub(part.start + text.len());
        Page { before: part.start, after, ..Page::of(Reading::Columns(text), &reader.scroll) }
    };
    let words = if is_hex { Both("As text", "Em texto") } else { Both("As hex", "Em hex") };
    let action = Some(Action::press(sight.say(words)));
    to.view("text", &View { action, ..View::new(title, Content::Page(page)) });
}

const FAVORITE_CLOSES: Both = Both("Favorite closes", "Favorito fecha");
/// The same, where there is no room for more.
const FAVORITE_SHORT: Both = Both("Fav. closes", "Fav. fecha");

fn show_options(selected: usize, to: &mut Shown<'_>, sight: Seen<'_, '_>) {
    let files = &sight.settings.files;
    let after = match files.closes_after.get() {
        0 => Line::of(sight.say(common::NEVER)),
        seconds => Line::from_format(format_args!("{seconds} s")),
    };
    let is_upright = sight.settings.turn == Turn::Portrait;
    let change = Action::press(sight.say(common::CHANGE));
    let row = |at: usize, show: ShowRow<'_>| {
        let (words, detail) = match at {
            0 => (Both("Order", "Ordem"), Detail::Choice(sight.say(files.order.words()).into())),
            1 => (Both("Hidden", "Ocultos"), Detail::Switch(files.hidden)),
            2 => (Both("In the title", "No título"), Detail::Choice(sight.say(files.path.words()).into())),
            // It is what a favorite does once it was sent.
            _ => (if is_upright { FAVORITE_SHORT } else { FAVORITE_CLOSES }, Detail::Choice(after.as_str().into())),
        };
        show(Row::new(sight.say(words), change).detail(detail));
    };
    let rows = Rows { count: 4, selected, row: &row, empty: None };
    to.view("options", &View::new(sight.say(Do::Options.words()), Content::List(rows)));
}
