// SPDX-License-Identifier: GPL-3.0-only

//! What each screen shows.

use oxiflipper_design::{
    Action, Bytes, Commands, Content, Detail, Details, Fact, Label, List as Rows, Message, Name, Page, Picture,
    Progress, Question, Reading, Row, View,
};
use oxiflipper_trash::Who;
use oxiflipper_ui::Language;

use crate::names::{grouped, kind_of, moment, size};
#[allow(clippy::wildcard_imports, reason = "it is the other half of the same thing")]
use crate::*;

const TRASH: Both = Both("Trash", "Lixeira");
const MORE: Both = Both("More", "Mais");
const EMPTY: Both = Both("Empty", "Vazia");
const FIND: Both = Both("Find", "Procurar");
const DELETE: Both = Both("Delete", "Apagar");
const NOT_THERE: Both = Both("It was moved or deleted", "Foi movida ou apagada");
const WORKING_OUT: Both = Both("Working it out", "Contando");
const NOT_DONE: Both = Both("Not read", "Não leu");
const UNKNOWN: Both = Both("Unknown", "Desconhecido");
const KEEP_IN: Both = Both("Keep the SD card in", "Não tire o cartão SD");
const NOTHING: Both = Both("", "");
/// A folder with more than this takes long enough to say so.
const MANY: u32 = 300;

type Seen<'a, 'b> = &'a Sight<'b, Options>;

fn message<'a>(picture: Picture<'a>, heading: &'a str, body: &'a str) -> Content<'a> {
    Content::Message(Message { picture, heading, body, progress: None })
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
    fn title<'a>(&'a self, sight: Seen<'_, '_>) -> Label<'a> {
        if self.path.as_str() == CARD { sight.say(FILES).into() } else { Name(self.name()).into() }
    }

    /// What the title says of the folder that is open.
    fn folder_title<'a>(&'a self, short: &'a mut Line, sight: Seen<'_, '_>) -> Label<'a> {
        let folder = self.folder.as_str();
        match sight.settings.files.path {
            _ if self.is_root() => sight.say(FILES).into(),
            PathShown::None => sight.say(FILES).into(),
            PathShown::Folder => Name(split(folder).1).into(),
            PathShown::Whole => Name(folder).into(),
            PathShown::Short => {
                let (over, name) = split(folder);
                for one in over.split('/').skip(1) {
                    let _ = write!(short, "/{}", one.chars().next().unwrap_or(' '));
                }
                let _ = write!(short, "/{name}");
                Name(short.as_str()).into()
            }
        }
    }

    pub(crate) fn show_screen(&self, to: &mut Shown<'_>, sight: Seen<'_, '_>) {
        let title = self.title(sight);
        match &self.screen {
            Screen::List(list) => self.show_list(list, to, sight),
            Screen::Menu => self.show_menu(to, sight),
            Screen::Typing { naming, keyboard, .. } => show_keyboard(*naming, keyboard, to, sight),
            Screen::Ending { name, selected } => {
                let end = ending(self.path.as_str());
                let keep = match sight.language() {
                    _ if end.is_empty() => Line::of(sight.say(Both("Keep it", "Manter"))),
                    Language::English => Line::from_format(format_args!("Keep {end}")),
                    Language::Portuguese => Line::from_format(format_args!("Manter {end}")),
                };
                let answers =
                    [Action::press(keep.as_str()).commits(), Action::press(sight.say(Both("Change it", "Mudar")))];
                let (icon, thing) = (Icon::Pencil, Name(name.as_str()));
                let question = Question { icon, thing, words: "", by: "", answers: &answers, selected: *selected };
                let title = sight.say(Both("Change the type?", "Mudar o tipo?"));
                to.view("name.type", &View::new(title, Content::Question(question)));
            }
            Screen::Weighing => to.view("delete", &View::new(title, Content::Loading(sight.say(common::OPENING)))),
            Screen::Question { ask, selected } => self.show_question(*ask, *selected, to, sight),
            Screen::Job(job) => self.show_job(job, to, sight),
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
        }
    }

    fn show_list(&self, list: &List, to: &mut Shown<'_>, sight: Seen<'_, '_>) {
        let kind = list.kind;
        let (mut short, mut found) = (Line::default(), Line::default());
        let name = match kind {
            Kind::Browse => "list",
            Kind::Pick => "pick",
            Kind::Place(_) => "place",
            Kind::Trash => "trash",
            Kind::Results => "found",
        };
        let title = match (kind, &self.why) {
            (Kind::Browse, _) => self.folder_title(&mut short, sight),
            (Kind::Pick, Why::Pick(pick)) => pick.title.label(sight.language()),
            (Kind::Pick, _) => sight.say(FILES).into(),
            (Kind::Place(_), _) if self.is_root() => sight.say(card::TITLE).into(),
            (Kind::Place(_), _) => Name(split(self.folder.as_str()).1).into(),
            (Kind::Trash, _) => sight.say(TRASH).into(),
            (Kind::Results, _) if list.seek == Some(Seek::Start) => sight.say(Both("Searching", "Procurando")).into(),
            (Kind::Results, _) => {
                let _ = match (list.total, sight.language()) {
                    (0, _) => found.write_str(sight.say(FIND)),
                    (count, Language::English) => write!(found, "{count} found"),
                    (1, Language::Portuguese) => found.write_str("1 achado"),
                    (count, Language::Portuguese) => write!(found, "{count} achados"),
                };
                found.as_str().into()
            }
        };
        let back = list.is_searching().then(|| sight.say(common::STOP));
        if !list.was_there && (kind != Kind::Results || list.total == 0) {
            let seen = list.seen;
            let words = match sight.language() {
                _ if kind == Kind::Results => Line::of(sight.say(Both("Searching", "Procurando"))),
                _ if seen <= MANY => Line::of(sight.say(common::OPENING)),
                Language::English => Line::from_format(format_args!("Putting {seen} files in order")),
                Language::Portuguese => Line::from_format(format_args!("Ordenando {seen} arquivos")),
            };
            return to.view(name, &View { back, ..View::new(title, Content::Loading(words.as_str())) });
        }
        let front = self.front(kind);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| self.show_row(list, front, at, show, sight);
        let mut kinds = Line::default();
        let (empty, action) = self.when_empty(list, &mut kinds, sight);
        let rows = Rows { count: list.count(front), selected: list.selected, row: &row, empty: Some(empty) };
        // What the first row does is done to the folder in the title.
        let is_of_title = matches!(kind, Kind::Place(_)) && !self.is_root();
        let content = if is_of_title { Content::Menu(rows) } else { Content::List(rows) };
        to.view(name, &View { back, action, ..View::new(title, content) });
    }

    fn show_row(&self, list: &List, front: usize, at: usize, show: &mut dyn FnMut(Row<'_>), sight: Seen<'_, '_>) {
        let open = Action::press(sight.say(common::OPEN));
        let ours = |words: Both| Row::of(Action::press(sight.say(words)));
        let act = |words: Both| Row::of(Action::press(sight.say(words)).commits());
        show(match (list.on(front, at), list.kind) {
            (On::Front, Kind::Place(Act::Copy)) => act(Both("Copy here", "Copiar aqui")),
            (On::Front, Kind::Place(Act::Move)) => act(Both("Put here", "Pôr aqui")),
            (On::Front, Kind::Place(Act::Unpack)) => act(Both("Unpack here", "Extrair aqui")),
            (On::Front, _) => {
                let words = sight.say(Both("Use this", "Usar esta"));
                Row::new(words, Action::press(sight.say(common::USE))).icon(Icon::Check)
            }
            (On::Unread, _) => Row::coming(),
            (On::NotAll, _) => Row::fact(sight.say(common::NOT_ALL), ""),
            (On::Last, Kind::Place(_)) => ours(Do::NewFolder.words()),
            (On::Last, Kind::Trash) => ours(Both("Empty it", "Esvaziar")),
            (On::Last, Kind::Results) if list.failed.is_some() => ours(common::TRY_AGAIN),
            (On::Last, Kind::Results) => ours(Both("Find more", "Buscar mais")),
            (On::Last, _) => ours(MORE),
            (On::Thing(thing), Kind::Trash | Kind::Results) => {
                // Its folder is under it.
                let (folder, name) = split(thing.name);
                let row = Row::new(Name(name), open).icon(icon_of(thing.name, thing.is_folder));
                let is_known = !folder.is_empty();
                return show(if is_known { row.detail(Detail::Text(Name(folder).into())) } else { row });
            }
            (On::Thing(thing), kind) => {
                let path = join(self.folder.as_str(), thing.name).unwrap_or_default();
                let does =
                    if kind == Kind::Pick && !thing.is_folder { Action::press(sight.say(common::USE)) } else { open };
                let row = Row::new(Name(thing.name), does).icon(icon_of(path.as_str(), thing.is_folder));
                // An image is one there.
                let is_way = thing.is_folder || matches!(kind, Kind::Place(_));
                let is_lent = || self.is_lent(path.as_str(), sight);
                return show(if is_way {
                    row.detail(Detail::More)
                } else if is_image(thing.name) && is_lent() {
                    row.detail(Detail::Text(sight.say(Both("On the PC", "No PC")).into()))
                } else {
                    row
                });
            }
        });
    }

    fn is_lent(&self, path: &str, sight: Seen<'_, '_>) -> bool {
        let is_out = sight.is_on(Beside::Disk) || sight.is_at_work(Beside::Disk);
        is_out && sight.options.lent.as_ref().is_some_and(|lent| lent.path.as_str() == path)
    }

    /// What a list says that has nothing in it, and what OK does then.
    fn when_empty<'a>(
        &self,
        list: &List,
        kinds: &'a mut Line,
        sight: Seen<'_, '_>,
    ) -> (Message<'a>, Option<Action<'a>>) {
        let (picture, heading, body, action) = match (list.kind, list.failed) {
            (Kind::Browse | Kind::Place(_), _) => {
                (Picture::Dolphin, EMPTY, Both("Copy or make something here", "Copie ou crie algo aqui"), Some(MORE))
            }
            (Kind::Trash, _) => {
                let body = Both("What is deleted can wait here", "O que é apagado pode esperar aqui");
                (Picture::Dolphin, EMPTY, body, None)
            }
            (Kind::Results, None) => {
                let body = Both("Try a shorter word", "Tente uma palavra menor");
                (Picture::Icon(Icon::File), Both("Nothing found", "Nada encontrado"), body, Some(FIND))
            }
            (Kind::Results, Some(_)) => {
                let heading = Both("The search stopped", "A busca parou");
                (Picture::Icon(Icon::SdCard), heading, card::NOT_READ, Some(common::TRY_AGAIN))
            }
            (Kind::Pick, _) => (Picture::Icon(Icon::Folder), Both("None here", "Nenhum aqui"), NOTHING, None),
        };
        let mut body = sight.say(body);
        if let (Kind::Pick, Why::Pick(pick)) = (list.kind, &self.why) {
            let mut all = Line::default();
            for (at, end) in pick.files.all().enumerate() {
                let _ = write!(all, "{}{end}", if at == 0 { "" } else { ", " });
            }
            *kinds = match (all.as_str(), sight.language()) {
                _ if let Some(words) = pick.empty => Line::of(sight.say(words)),
                ("" | Kinds::ANY, _) => Line::default(),
                (all, Language::English) => Line::from_format(format_args!("It looks for {all} files")),
                (all, Language::Portuguese) => Line::from_format(format_args!("Procura arquivos {all}")),
            };
            body = kinds.as_str();
        }
        let message = Message { picture, heading: sight.say(heading), body, progress: None };
        (message, action.map(|words| Action::press(sight.say(words))))
    }

    fn show_menu(&self, to: &mut Shown<'_>, sight: Seen<'_, '_>) {
        let is_favorite = sight.favorites.row(&self.target()).is_some();
        let menu = self.menu(self.opens(sight.menu()), is_favorite);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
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

    fn show_question(&self, ask: Ask, selected: usize, to: &mut Shown<'_>, sight: Seen<'_, '_>) {
        if let Ask::Key { .. } = ask {
            let heading = sight.say(Both("You may lose your logins", "Você pode perder seus logins"));
            let body =
                Both("Sites that use this key will not let you in", "Sites que usam esta chave não deixam você entrar");
            let action = Some(Action::press(sight.say(Both("Go on", "Continuar"))));
            let content = message(Picture::Icon(Icon::Key), heading, sight.say(body));
            let title = sight.say(Both("Login key", "Chave de login"));
            return to.view("delete-key", &View { action, ..View::new(title, content) });
        }
        let [keep, trash, delete] = [Both("Keep", "Manter"), Both("To trash", "À lixeira"), DELETE]
            .map(|words| Action::press(sight.say(words)));
        let (three, two) = ([keep, trash, delete], [keep, delete]);
        let mut all = Line::default();
        let (title, answers, thing) = match ask {
            Ask::Delete { has_something: true } => {
                (Both("Delete the folder?", "Apagar a pasta?"), &three[..], self.name())
            }
            Ask::Delete { .. } | Ask::Key { .. } => (Both("Delete it?", "Apagar?"), &three[..], self.name()),
            Ask::ForGood => (FOR_GOOD, &two[..], self.name()),
            Ask::Empty { things, bytes } => {
                let size = size(bytes, sight.language());
                let _ = match (things, sight.language()) {
                    (1, Language::English) => write!(all, "1 thing, {}", size.as_str()),
                    (_, Language::English) => write!(all, "{things} things, {}", size.as_str()),
                    (1, Language::Portuguese) => write!(all, "1 coisa, {}", size.as_str()),
                    (_, Language::Portuguese) => write!(all, "{things} coisas, {}", size.as_str()),
                };
                (FOR_GOOD, &two[..], all.as_str())
            }
        };
        let question = Question { icon: Icon::Trash, thing: Name(thing), words: "", by: "", answers, selected };
        to.view("delete", &View::new(sight.say(title), Content::Question(question)));
    }

    fn show_job(&self, job: &Job, to: &mut Shown<'_>, sight: Seen<'_, '_>) {
        let task = job.task;
        let title = match task {
            Task::Empty => sight.say(TRASH).into(),
            Task::MakeDisk { .. } => Name(split(job.to.as_str()).1).into(),
            _ => self.title(sight),
        };
        let press = |words: Both| Some(Action::press(sight.say(words)));
        let view = match job.state {
            State::Going { done, total } => {
                let heading = sight.say(task.going());
                let content = if total == 0 {
                    Content::Loading(heading)
                } else {
                    let percent = u64::from(done.min(total)) * 100 / u64::from(total);
                    let progress = Some(Progress::Known(percent as u8));
                    let is_new = !matches!(task, Task::Delete | Task::Remove(_) | Task::Empty);
                    let picture = Picture::Icon(if is_new { Icon::SdCard } else { Icon::Trash });
                    Content::Message(Message { picture, heading, body: sight.say(KEEP_IN), progress })
                };
                View { back: task.is_long().then(|| sight.say(common::STOP)), ..View::new(title, content) }
            }
            State::Waiting => {
                let content = message(Picture::Icon(Icon::SdCard), sight.say(card::GONE), sight.say(card::PUT_BACK));
                View { back: Some(sight.say(common::STOP)), ..View::new(title, content) }
            }
            State::Done => View::new(title, message(Picture::Icon(Icon::Check), sight.say(task.done()), "")),
            State::Stopped => {
                let heading = sight.say(Both("Stopped", "Parado"));
                let content = message(Picture::Icon(Icon::Stop), heading, sight.say(task.stopped()));
                View { action: press(common::CLOSE), ..View::new(title, content) }
            }
            State::Failed(code) => {
                let action = match code {
                    _ if job.has_to_go_for_good() => press(DELETE),
                    ProblemCode::NotFound => press(common::CLOSE),
                    _ => press(common::TRY_AGAIN).map(Action::commits),
                };
                let content = message(
                    Picture::Icon(Icon::Warning),
                    sight.say(task.failed()),
                    sight.say(task.why(code, self.writes_in_image())),
                );
                View { action, ..View::new(title, content) }
            }
        };
        to.view(task.on_screen(), &view);
    }

    fn show_note(&self, note: Note, to: &mut Shown<'_>, sight: Seen<'_, '_>) {
        let press = |words: Both| Some(Action::press(sight.say(words)));
        let picture = |icon| Picture::Icon(icon);
        let of_folder = Name(split(self.folder.as_str()).1);
        let of_mod;
        let title = self.title(sight);
        let (name, title, content, action) = match note {
            Note::Gone => {
                let content = message(picture(Icon::Folder), sight.say(job::GONE), sight.say(NOT_THERE));
                ("gone", of_folder.into(), content, press(LIST))
            }
            Note::FolderNotRead => {
                let (icon, heading, body) = match split_image(self.folder.as_str()) {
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
                ("not-read", of_folder.into(), message(picture(icon), sight.say(heading), sight.say(body)), None)
            }
            Note::DoesNotOpen { is_full } => {
                let why = if is_full { common::TOO_MANY } else { Both("", "") };
                let heading = sight.say(Both("It does not open", "Não abre"));
                ("problem", title, message(picture(Icon::Warning), heading, sight.say(why)), None)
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
                let heading = sight.say(Both("Name too long", "Nome longo demais"));
                ("name.too-long", title, message(picture(Icon::Warning), heading, ""), None)
            }
            Note::Damaged => {
                let heading = sight.say(Both("Damaged", "Com defeito"));
                let body = sight.say(Both("It can only be deleted", "Só dá para apagar"));
                ("text", title, message(picture(Icon::Warning), heading, body), None)
            }
            Note::NotRead(code) => {
                let heading = sight.say(NOT_DONE);
                let why = if code == ProblemCode::NotFound { job::GONE } else { card::NOT_READ };
                ("problem", title, message(picture(Icon::Warning), heading, sight.say(why)), None)
            }
            Note::NotSaved(code, naming) => {
                let is_new = matches!(naming, Naming::NewFolder(_));
                let heading = if is_new { Both("Not saved", "Não salvou") } else { Task::Rename.failed() };
                let why = sight.say(Task::Rename.why(code, self.writes_in_image()));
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
        let weight = bytes.map(|bytes| {
            let short = size(bytes, language);
            match bytes {
                ..1024 => Line::of(short.as_str()),
                _ => Line::from_format(format_args!("{} ({})", short.as_str(), grouped(bytes, language).as_str())),
            }
        });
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
        add(Both("Name", "Nome"), split(path).1);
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
        } else {
            add(FOLDER, split(path).0);
        }
        if !is_folder {
            add(Both("Type", "Tipo"), kind);
        }
        add(Both("Size", "Tamanho"), weight.as_str());
        if let Source::Trash { .. } = self.source {
        } else {
            add(Both("Date", "Data"), date.as_str());
        }
        if is_folder {
            add(Both("Files", "Arquivos"), files.as_str());
            add(Both("Folders", "Pastas"), folders.as_str());
        } else {
            add(Both("MD5", "MD5"), md5);
        }
        let details = Details { facts: &facts[..all], scroll: &known.scroll };
        to.view("details", &View::new(self.title(sight), Content::Details(details)));
    }
}

const FOLDER: Both = Both("Folder", "Pasta");
const FOR_GOOD: Both = Both("Delete for good?", "Apagar de vez?");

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

fn show_keyboard(naming: Naming, keyboard: &Keyboard, to: &mut Shown<'_>, sight: Seen<'_, '_>) {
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
        return to.view("text", &View::new(title, message(Picture::Icon(Icon::File), heading, body)));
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

fn show_options(selected: usize, to: &mut Shown<'_>, sight: Seen<'_, '_>) {
    let files = &sight.settings.files;
    let after = match files.closes_after.get() {
        0 => Line::of(sight.say(common::NEVER)),
        seconds => Line::from_format(format_args!("{seconds} s")),
    };
    let change = Action::press(sight.say(common::CHANGE));
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
        let (words, detail) = match at {
            0 => (Both("Order", "Ordem"), Detail::Choice(sight.say(files.order.words()).into())),
            1 => (Both("Hidden", "Ocultos"), Detail::Switch(files.hidden)),
            2 => (Both("Path", "Caminho"), Detail::Choice(sight.say(files.path.words()).into())),
            _ => (Both("Close after", "Fechar após"), Detail::Choice(after.as_str().into())),
        };
        show(Row::new(sight.say(words), change).detail(detail));
    };
    let rows = Rows { count: 4, selected, row: &row, empty: None };
    to.view("options", &View::new(sight.say(Do::Options.words()), Content::List(rows)));
}
