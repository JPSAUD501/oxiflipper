// SPDX-License-Identifier: GPL-3.0-only

//! Each screen with made-up things in it.

use oxiflipper_storage::Stamp;
use oxiflipper_trash::Who;
use oxiflipper_ui::Title;

#[allow(clippy::wildcard_imports, reason = "it is the other half of the same thing")]
use crate::*;

const GATE: &str = "/ext/subghz/Portão da garagem.sub";
const BADGE: &str = "/ext/nfc/Crachá do trabalho.nfc";
const PENDRIVE: &str = "/ext/Pendrive.img";
const NOTES: &str = "/ext/notes.txt";
const SOME: [(&str, bool); 4] =
    [("Praia", true), ("Alarme.sub", false), ("Portão da garagem.sub", false), ("Portão 2.sub", false)];
const WHEN: Stamp = Stamp { year: 2026, month: 12, day: 25, hour: 14, minute: 30, second: 0 };

fn list(kind: Kind, names: &[(&str, bool)], selected: usize) -> List {
    let mut list = List::new(kind, Seek::Start);
    for (name, is_folder) in names {
        list.rows.push(Row { name, is_folder: *is_folder, id: 1 });
    }
    (list.seek, list.was_there, list.total, list.selected) = (None, true, names.len(), selected);
    list
}

fn new(path: &str, screen: Screen) -> Files {
    let mut area = Files { screen, ..Files::default() };
    area.is_about(path);
    area
}

fn browse(folder: &str, list: List) -> Files {
    Files { folder: Line::of(folder), ..new(folder, Screen::List(list)) }
}

fn about(path: &str, is_folder: bool, screen: Screen) -> Files {
    let source = if is_folder { Source::Here } else { Source::List };
    let folder = if is_folder { path } else { split(path).0 };
    let area = new(path, screen);
    Files { is_folder, source, folder: Line::of(folder), ..area }
}

fn in_trash(area: Files) -> Files {
    Files { source: Source::Trash { id: 7, row: 0 }, ..area }
}

fn job(path: &str, task: Task, state: State) -> Files {
    about(path, false, Screen::Job(Job { state, ..Job::new(task, Line::default()) }))
}

fn pick(title: Title, files: &[&str], takes_folder: bool, list: List) -> Files {
    let folder = Line::of("/ext/infrared");
    let files = Kinds::new(files).unwrap_or_default();
    let why = Why::Pick(Pick { takes_folder, ..Pick::new(title, files, folder.clone()) });
    Files { why, begin: Begin::Item, folder, ..new(CARD, Screen::List(list)) }
}

fn reader(bytes: &[u8]) -> Reader {
    let mut reader = Reader::default();
    reader.hear(0, bytes);
    reader.length = Some(bytes.len() as u32);
    reader.is_over();
    reader
}

fn typing(path: &str, is_folder: bool, naming: Naming, name: &str) -> Files {
    let mut area = about(path, is_folder, Screen::Menu);
    area.type_name(naming, name);
    area
}

pub fn each(give: &mut dyn FnMut(&'static str, Files)) {
    lists(give);
    things(give);
    questions(give);
    jobs(give);
    problems(give);
    disks(give);
}

fn lists(give: &mut dyn FnMut(&'static str, Files)) {
    let loading = |kind, seen| List { seen, ..List::new(kind, Seek::Start) };
    let root = [("infrared", true), ("nfc", true), ("subghz", true), ("Fotos da viagem", true), ("notes.txt", false)];
    give("", browse("/ext/subghz", list(Kind::Browse, &SOME, 2)));
    give("root", browse(CARD, list(Kind::Browse, &root, 0)));
    give("more", browse(CARD, list(Kind::Browse, &root[1..], 4)));
    give("empty", browse("/ext/Fotos", list(Kind::Browse, &[], 0)));
    give("opening", browse(CARD, loading(Kind::Browse, 0)));
    give("many", browse("/ext/subghz", loading(Kind::Browse, 1200)));
    let far = List { first: 80, total: 1200, ..list(Kind::Browse, &SOME, 82) };
    give("far", browse("/ext/subghz", far));
    let disk = [("DCIM", true), ("LEIAME.TXT", false)];
    give("disk", browse("/ext/apps_data/mass_storage/Pendrive.img", list(Kind::Browse, &disk, 0)));

    let remotes = [("assets", true), ("Ar.ir", false), ("TV da sala.ir", false)];
    let which = || Title::Ours(Both("Which remote", "Qual controle").into());
    give("", pick(which(), &[".ir"], false, list(Kind::Pick, &remotes, 2)));
    give("empty", pick(which(), &[".ir"], false, list(Kind::Pick, &[], 0)));
    give("opening", pick(which(), &[".ir"], false, loading(Kind::Pick, 0)));
    let to = Title::Ours(Both("Where to", "Para onde").into());
    let nowhere = pick(which(), &[".ir"], false, list(Kind::Pick, &[], 0));
    give("empty-card", Files { folder: Line::of(CARD), ..nowhere });
    give("folder", pick(to, &[], true, list(Kind::Pick, &remotes[..1], 0)));
    let theirs = Title::Theirs(Line::of("Wallpaper"));
    give("script", pick(theirs, &[".bmp", ".png"], false, list(Kind::Pick, &[("beach.png", false)], 0)));

    let folders = &root[..4];
    for (words, act, path) in
        [("copy", Act::Copy, GATE), ("move", Act::Move, GATE), ("unpack", Act::Unpack, "/ext/fotos.tar")]
    {
        let screen = Screen::List(list(Kind::Place(act), folders, 0));
        give(words, Files { folder: Line::of(CARD), ..about(path, false, screen) });
    }
    give("folder", about(GATE, false, Screen::List(list(Kind::Place(Act::Copy), &SOME[..1], 0))));
    let with_disk = [("Fotos da viagem", true), ("Pendrive.img", false)];
    let disk = Screen::List(list(Kind::Place(Act::Copy), &with_disk, 2));
    give("disk", Files { folder: Line::of(CARD), ..about(GATE, false, disk) });
    let new = Screen::List(list(Kind::Place(Act::Move), &SOME[..1], 1));
    give("new-folder", about(GATE, false, new));

    let trash = |list| in_trash(browse(CARD, list));
    give("", trash(list(Kind::Trash, &[(GATE, false), (BADGE, false), ("/ext/Fotos da viagem", true)], 0)));
    give("empty-it", trash(list(Kind::Trash, &[(GATE, false)], 1)));
    give("empty", trash(list(Kind::Trash, &[], 0)));
    give("opening", trash(loading(Kind::Trash, 0)));

    let found = [(GATE, false), ("/ext/subghz/Portão 2.sub", false), ("/ext/Portões", true)];
    let results = |list| Files { word: Text::of("portao"), root: Line::of(CARD), ..browse(CARD, list) };
    give("", results(list(Kind::Results, &found, 0)));
    give("last", results(list(Kind::Results, &found, 3)));
    let searching = List { seek: Some(Seek::Start), was_there: false, ..list(Kind::Results, &found[..2], 0) };
    give("searching", results(searching));
    give("begins", results(loading(Kind::Results, 0)));
    give("nothing", results(list(Kind::Results, &[], 0)));
    give("cut", results(List { is_cut: true, ..list(Kind::Results, &found, 3) }));
    let failed = Some(ProblemCode::Failed);
    give("stopped", results(List { failed, ..list(Kind::Results, &found, 3) }));
    give("not-read", results(List { failed, ..list(Kind::Results, &[], 0) }));
}

fn things(give: &mut dyn FnMut(&'static str, Files)) {
    let menu = |path, is_folder, chosen| Files { chosen, ..about(path, is_folder, Screen::Menu) };
    give("", menu("/ext/som.wav", false, Do::Open));
    give("text", menu(NOTES, false, Do::View));
    give("favorite", menu(NOTES, false, Do::Favorite));
    give("archive", menu("/ext/fotos.tar.gz", false, Do::Unpack));
    give("disk", menu(PENDRIVE, false, Do::ToComputer));
    give("", menu("/ext/Fotos da viagem", true, Do::Find));
    give("root", menu(CARD, true, Do::Trash));
    give("", in_trash(menu(GATE, false, Do::Restore)));

    give("", typing(BADGE, false, Naming::Rename, "Crachá do trabalho.nfc"));
    give("new", typing(BADGE, false, Naming::New(Act::Copy), "Crachá do trabalho 2.nfc"));
    let mut taken = typing(BADGE, false, Naming::Rename, "Casa.nfc");
    if let Screen::Typing { keyboard, .. } = &mut taken.screen {
        keyboard.offer("Casa 2.nfc");
    }
    give("taken", taken);
    let mut long = typing(BADGE, false, Naming::Rename, "Crachá do trabalho.nfc");
    if let Screen::Typing { is_too_long, .. } = &mut long.screen {
        *is_too_long = true;
    }
    give("", long);
    give("", typing(CARD, true, Naming::NewFolder(None), ""));
    let mut find = about(CARD, true, Screen::Menu);
    find.word = Text::of("portao");
    find.type_name(Naming::Find, "");
    give("", find);
    give("", about(BADGE, false, Screen::Ending { name: Line::of("Crachá do trabalho.txt"), selected: 0 }));

    const TEXT: &str = "Portas de casa\n\nA garagem abre com o controle azul, e o portão da rua com o crachá.\n\
        Falta copiar:\n- a chave da caixa de correio\n- o alarme\n";
    let read = |reader| about(NOTES, false, Screen::Reader(reader));
    give("", read(reader(TEXT.as_bytes())));
    let mut hex = reader(TEXT.as_bytes());
    hex.is_hex = Some(true);
    give("hex", read(hex));
    give("empty", read(reader(&[])));
    give("opening", read(Reader::default()));

    let info = |is_folder, size| Some(Info { is_folder, is_read_only: false, is_hidden: false, size, modified: WHEN });
    let end = Some(Ending::Done);
    let details = |path, is_folder, known| about(path, is_folder, Screen::Details(known));
    let md5 = Some([0xd4, 0x1d, 0x8c, 0xd9, 0x8f, 0, 0xb2, 4, 0xe9, 0x80, 9, 0x98, 0xec, 0xf8, 0x42, 0x7e]);
    give("", details(BADGE, false, Known { info: info(false, 12_712), md5, end, ..Known::default() }));
    let measured = Some(Measured { bytes: 41 << 20, files: 1204, folders: 12 });
    let folder = Known { info: info(true, 0), measured, end, ..Known::default() };
    give("folder", details("/ext/Fotos da viagem", true, folder));
    give("begins", details("/ext/Fotos da viagem", true, Known { info: info(true, 0), ..Known::default() }));
    let end = Some(Ending::Failed(ProblemCode::Damaged));
    give("not-read", details("/ext/Fotos da viagem", true, Known { info: info(true, 0), end, ..Known::default() }));
    let kept = Kept::new(Line::of("Crachá do trabalho.nfc"), Line::of("/ext/nfc"), WHEN, Who::Person);
    let known = Known { info: info(false, 812), md5, kept: Some(kept), end, ..Known::default() };
    give("trash", in_trash(details(BADGE, false, known)));

    for (words, selected) in [("", 0), ("hidden", 1), ("path", 2), ("close", 3)] {
        give(words, Files { begin: Begin::Options, ..about(CARD, true, Screen::Options { selected }) });
    }
}

fn questions(give: &mut dyn FnMut(&'static str, Files)) {
    let ask = |path, is_folder, ask, selected| about(path, is_folder, Screen::Question { ask, selected });
    let file = Ask::Delete { has_something: false };
    give("", ask(GATE, false, file, 0));
    give("trash", ask(GATE, false, file, 1));
    give("gone", ask(GATE, false, file, 2));
    give("folder", ask("/ext/Fotos da viagem", true, Ask::Delete { has_something: true }, 0));
    give("for-good", ask(GATE, false, Ask::ForGood, 1));
    give("empty-it", in_trash(ask(CARD, true, Ask::Empty { things: 12, bytes: 40 << 20 }, 0)));
    give("opening", about(GATE, false, Screen::Weighing));
    give("", ask("/ext/u2f/key.u2f", false, Ask::Key { fits_trash: true }, 0));
}

fn jobs(give: &mut dyn FnMut(&'static str, Files)) {
    let going = State::Going { done: 40, total: 100 };
    let failed = State::Failed;
    let copy = |state| job(GATE, Task::Copy, state);
    give("copy", copy(going));
    give("copied", copy(State::Done));
    give("stopped", copy(State::Stopped));
    give("copy-failed", copy(failed(ProblemCode::Failed)));
    give("card-out", copy(State::Waiting));
    give("another-card", copy(failed(ProblemCode::Changed)));
    give("copy-damaged", copy(failed(ProblemCode::Damaged)));
    let to = Task::Move { merges: false, is_copy: false };
    give("move", job(GATE, to, State::BEGINS));
    give("moved", job(GATE, to, State::Done));
    let across = Task::Move { merges: false, is_copy: true };
    give("in-both", job("/ext/nfc/Fotos da viagem", across, State::InBoth));
    give("not-moved", job(GATE, to, failed(ProblemCode::Protected)));
    let to_disk = Job { state: failed(ProblemCode::Full), ..Job::new(Task::Copy, Line::of("/ext/Pendrive.img/a")) };
    give("disk-full", about(GATE, false, Screen::Job(to_disk)));
    let unpack = |state| job("/ext/fotos.tar", Task::Unpack, state);
    give("unpack", unpack(going));
    give("unpacked", unpack(State::Done));
    give("not-unpacked", unpack(failed(ProblemCode::Invalid)));
    // The rest of what it shows is as with a copy.
    give("pack", job("/ext/Fotos da viagem", Task::Pack, going));
    give("packed", job("/ext/Fotos da viagem.tar", Task::Pack, State::Done));
    give("", job(BADGE, Task::Rename, State::Done));

    let photos = "/ext/Fotos da viagem";
    give("", job(photos, Task::Delete, State::Done));
    give("trash", job(photos, Task::ToTrash, State::Done));
    give("going", job(photos, Task::Delete, going));
    give("stopped", job(photos, Task::Delete, State::Stopped));
    give("protected", job(photos, Task::Delete, failed(ProblemCode::Protected)));
    give("in-use", job(photos, Task::Delete, failed(ProblemCode::Busy)));
    give("too-full", job(photos, Task::ToTrash, failed(ProblemCode::Full)));
    give("too-big", job(photos, Task::ToTrash, failed(ProblemCode::Unsupported)));

    let back = |state| in_trash(job(GATE, Task::Restore(7), state));
    give("", back(State::Done));
    give("going", back(State::BEGINS));
    give("failed", back(failed(ProblemCode::Failed)));
    give("gone", back(failed(ProblemCode::NotFound)));

    let empty = |state| in_trash(job(CARD, Task::Empty, state));
    give("", empty(State::Done));
    give("going", empty(going));
    give("stopped", empty(State::Stopped));
    give("failed", empty(failed(ProblemCode::Failed)));

    let is_over = true;
    let answer = Screen::Answer { about: About::Trash, from: 0, rows: Text::default(), next: 0, is_over };
    // The one that reads is not here, because it only comes from a program that asks for it.
    give("", Files { why: Why::Program, ..about(CARD, true, answer) });
}

fn disks(give: &mut dyn FnMut(&'static str, Files)) {
    give("", about(CARD, true, Screen::Sizes { selected: 3 }));
    give("", typing(CARD, true, Naming::NewDisk { megabytes: 128 }, "128 MB"));
    let made = |state| {
        let job = Job { state, ..Job::new(Task::MakeDisk { megabytes: 128 }, Line::of(PENDRIVE)) };
        about(CARD, true, Screen::Job(job))
    };
    give("", made(State::BEGINS));
    give("done", made(State::Done));
    give("too-large", made(State::Failed(ProblemCode::Invalid)));
    lent::scenes(PENDRIVE, &mut |words, lent, how| give(words, about(PENDRIVE, false, Screen::Lend { lent, how })));
}

fn problems(give: &mut dyn FnMut(&'static str, Files)) {
    let note = |path, note| about(path, false, Screen::Note(note, After::Menu));
    let photos = |note| Files { folder: Line::of("/ext/Fotos"), ..new("/ext/Fotos", Screen::Note(note, After::Leave)) };
    give("", photos(Note::Gone));
    let not_read = Note::FolderNotRead(ProblemCode::CardUnreadable);
    give("", photos(not_read));
    let screen = Screen::Note(not_read, After::Leave);
    give("disk", Files { folder: Line::of("/ext/Pendrive.img"), ..new("/ext/Pendrive.img", screen) });
    give("", note("/ext/som.wav", Note::NoMod));
    give("", note(GATE, Note::DoesNotOpen { is_full: false }));
    give("too-many", note(GATE, Note::DoesNotOpen { is_full: true }));
    give("nobody", note("/ext/Casa.odd", Note::NobodyOpens));
    give("not-read", note(GATE, Note::NotRead(ProblemCode::Failed, Reads::Text)));
    give("gone", note(GATE, Note::NotRead(ProblemCode::NotFound, Reads::Text)));
    give("", note(GATE, Note::TooLong));
    give("damaged", note(GATE, Note::Damaged));
    give("", note(GATE, Note::NotSaved(ProblemCode::Protected, Naming::Rename)));
    give("new-folder", note(GATE, Note::NotSaved(ProblemCode::Failed, Naming::NewFolder(None))));
}
