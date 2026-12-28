// SPDX-License-Identifier: GPL-3.0-only

//! The old messages, from the bytes of a program to the card and back. The other end is the crate that a computer uses.

use std::cell::RefCell;

use oxiflipper_client::{
    pb::{CommandStatus as Status, Main, main::Content},
    pb_gui as gui, pb_property as property, pb_storage as storage, pb_system as system,
};
use oxiflipper_device::Messages;
use oxiflipper_link::{Area, Areas, Asked, Link, MOST_PAIRINGS, Manners, Order, SessionId};
use oxiflipper_protocol::oxi::ActorWay;
use prost::Message as _;

use crate::{
    card::run,
    cards,
    commands::empty_card,
    fake::{Fake, Files},
    run_within,
};

const AREAS: Areas = Areas::NONE
    .with(Area::Device)
    .with(Area::Clock)
    .with(Area::Alert)
    .with(Area::Power)
    .with(Area::FactoryReset)
    .with(Area::Storage)
    .with(Area::Keys)
    .with(Area::Lock);
const NOBODY_IS_ASKED: Manners = Manners { asks: false, works_locked: false };

pub struct Desk {
    link: RefCell<Link<'static, 2>>,
    messages: Messages<2>,
    pub device: Fake,
    files: Files,
    /// After so many polls the firmware drops what it does.
    polls: Option<usize>,
}

impl Desk {
    pub fn new(files: Files) -> Self {
        let link = Link::new(Box::leak(Box::default()), AREAS, [None; MOST_PAIRINGS], 1);
        Self { link: RefCell::new(link), messages: Messages::new(), device: Fake::default(), files, polls: None }
    }

    pub fn connect(&mut self) -> SessionId {
        self.link.get_mut().open(ActorWay::Usb, NOBODY_IS_ASKED).expect("a free place")
    }

    /// Hands over what came, and works for as long as there is something to do and room to say it.
    fn settle(&mut self) {
        for _ in 0..10_000 {
            let link = self.link.get_mut();
            while let Some(order) = link.next(1_000) {
                match order {
                    Order::Do { ticket, asked: Asked::Old(asked), has_more, .. } => {
                        assert!(Messages::<2>::takes(&asked), "{asked:?}");
                        link.keep(ticket, has_more);
                    }
                    Order::Abandon(_) => {}
                    Order::Close(id) => link.close(id),
                    Order::Release(_) => {}
                    other => panic!("{other:?}"),
                }
            }
            let work = self.messages.work(&self.link, &mut self.device, &mut self.files);
            if run_within(&mut self.polls, work).is_some_and(|round| !round.goes_on) {
                return;
            }
        }
        panic!("it never ends");
    }

    /// What comes back for these bytes, before anything is made of either.
    pub fn answer(&mut self, id: SessionId, bytes: &[u8]) -> Vec<u8> {
        let mut said = Vec::new();
        for mut piece in bytes.chunks(64) {
            while !piece.is_empty() {
                piece = &piece[self.link.get_mut().feed(id, piece)..];
                said.extend(self.take(id));
            }
        }
        said
    }

    pub fn read(mut bytes: &[u8]) -> Vec<Main> {
        let mut messages = Vec::new();
        while !bytes.is_empty() {
            messages.push(Main::decode_length_delimited(&mut bytes).expect("a message"));
        }
        messages
    }

    fn send(&mut self, id: SessionId, main: &Main) {
        for mut piece in main.encode_length_delimited_to_vec().chunks(64) {
            while !piece.is_empty() {
                piece = &piece[self.link.get_mut().feed(id, piece)..];
                self.settle();
            }
        }
    }

    fn take(&mut self, id: SessionId) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut packet = [0; 64];
        loop {
            self.settle();
            match self.link.get_mut().take(id, &mut packet) {
                0 => return bytes,
                length => bytes.extend_from_slice(&packet[..length]),
            }
        }
    }

    fn received(&mut self, id: SessionId) -> Vec<Main> {
        Self::read(&self.take(id))
    }

    /// The contents of the answer to one request, after a look at what is around them.
    fn ask(&mut self, id: SessionId, content: Content) -> Result<Vec<Content>, Status> {
        self.send(id, &Main { command_id: 7, content: Some(content), ..Default::default() });
        let said = self.received(id);
        let last = said.last().expect("an answer");
        assert!(said.iter().all(|main| main.command_id == 7));
        assert_eq!(said.iter().filter(|main| !main.has_next).count(), 1);
        assert!(!last.has_next);
        if last.command_status() == Status::Ok {
            Ok(said.into_iter().filter_map(|main| main.content).collect())
        } else {
            Err(last.command_status())
        }
    }

    fn list(&mut self, id: SessionId, path: &str, md5: bool, largest: u32) -> Result<Vec<Vec<storage::File>>, Status> {
        let asked = storage::ListRequest { path: path.into(), include_md5: md5, filter_max_size: largest };
        let said = self.ask(id, Content::StorageListRequest(asked))?;
        let files = |content| match content {
            Content::StorageListResponse(list) => list.file,
            other => panic!("{other:?}"),
        };
        Ok(said.into_iter().map(files).collect())
    }

    fn write(&mut self, id: SessionId, path: &str, parts: &[&[u8]]) -> Vec<Main> {
        for (index, part) in parts.iter().enumerate() {
            self.send(id, &write(9, path, part, index + 1 < parts.len()));
        }
        self.received(id)
    }
}

fn write(command_id: u32, path: &str, data: &[u8], has_next: bool) -> Main {
    let file = storage::File { data: data.into(), ..Default::default() };
    let content = Content::StorageWriteRequest(storage::WriteRequest { path: path.into(), file: Some(file) });
    Main { command_id, has_next, content: Some(content), ..Default::default() }
}

fn delete(path: &str, recursive: bool) -> Content {
    Content::StorageDeleteRequest(storage::DeleteRequest { path: path.into(), recursive })
}

fn make_folder(path: &str) -> Content {
    Content::StorageMkdirRequest(storage::MkdirRequest { path: path.into() })
}

fn rename(old: &str, new: &str) -> Content {
    Content::StorageRenameRequest(storage::RenameRequest { old_path: old.into(), new_path: new.into() })
}

fn read(path: &str) -> Content {
    Content::StorageReadRequest(storage::ReadRequest { path: path.into() })
}

fn md5(path: &str) -> Content {
    Content::StorageMd5sumRequest(storage::Md5sumRequest { path: path.into() })
}

fn unpack(archive: &str, folder: &str) -> Content {
    Content::StorageTarExtractRequest(storage::TarExtractRequest { tar_path: archive.into(), out_path: folder.into() })
}

fn stat(path: &str) -> Content {
    Content::StorageStatRequest(storage::StatRequest { path: path.into() })
}

fn done() -> Result<Vec<Content>, Status> {
    Ok(vec![Content::Empty(Default::default())])
}

#[test]
fn a_file_is_written_whole_or_not_at_all() {
    for image in cards() {
        let mut desk = Desk::new(Files::new(image));
        let id = desk.connect();
        let part: Vec<u8> = (0..512u32).map(|number| (number % 251) as u8).collect();
        let whole = [&part[..], &part, &part[..100]];
        let said = desk.write(id, "/ext/new.bin", &whole);
        assert_eq!(
            said,
            [Main { command_id: 9, content: done().ok().and_then(|mut all| all.pop()), ..Default::default() }]
        );
        assert_eq!(desk.files.read("new.bin"), Some(whole.concat()));
        // A shorter one takes its place.
        desk.write(id, "/ext/new.bin", &[b"short"]);
        assert_eq!(desk.files.read("new.bin").as_deref(), Some(&b"short"[..]));
        let before = run(desk.files.get().space()).expect("the space").free;

        // The program does something else halfway, then goes away halfway, and the old file is still there.
        desk.send(id, &write(9, "/ext/new.bin", &part, true));
        let said = desk.ask_with_other(id, stat("/ext/new.bin"));
        assert_eq!(said, [Status::ErrorContinuousCommandInterrupted, Status::Ok]);
        desk.send(id, &write(9, "/ext/new.bin", &part, true));
        desk.link.get_mut().close(id);
        desk.settle();
        assert_eq!(desk.files.read("new.bin").as_deref(), Some(&b"short"[..]));
        assert_eq!(run(desk.files.get().space()).expect("the space").free, before);

        let id = desk.connect();
        for (path, status) in [
            ("/ext/none/new.bin", Status::ErrorStorageNotExist),
            ("/new.bin", Status::ErrorStorageInvalidName),
            ("/ext/a:b", Status::ErrorStorageInvalidName),
        ] {
            let said = desk.write(id, path, &[&part, &part, &part]);
            assert_eq!(said.iter().map(Main::command_status).collect::<Vec<_>>(), [status], "{path}");
        }
    }
}

#[test]
fn a_program_can_ask_for_other_things_between_the_parts_of_a_file() {
    let mut desk = Desk::new(empty_card());
    let id = desk.connect();
    let key = |r#type| {
        let event = gui::SendInputEventRequest { key: gui::InputKey::Ok.into(), r#type };
        Content::GuiSendInputEventRequest(event)
    };
    let others = [
        Content::SystemPowerInfoRequest(Default::default()),
        key(gui::InputType::Press.into()),
        key(gui::InputType::Release.into()),
        Content::SystemGetDatetimeRequest(Default::default()),
        Content::PropertyGetRequest(property::GetRequest { key: "devinfo".into() }),
    ];
    let part = [b'n'; 512];
    desk.files.save("file", b"old");
    for other in &others {
        desk.send(id, &write(9, "/ext/file", &part, true));
        assert!(desk.ask(id, other.clone()).is_ok(), "{other:?}");
    }
    assert_eq!(desk.files.read("file").as_deref(), Some(&b"old"[..]));
    desk.send(id, &write(9, "/ext/file", b"end", false));
    let said = desk.received(id);
    assert_eq!(said.iter().map(|main| (main.command_id, main.command_status())).collect::<Vec<_>>(), [(9, Status::Ok)]);
    assert_eq!(desk.files.read("file"), Some([&part.repeat(others.len())[..], b"end"].concat()));
}

#[test]
fn an_upload_that_is_dropped_leaves_a_whole_file_and_gets_one_answer() {
    let files = empty_card();
    let (old, new) = ([b'o'; 1_000], [b'n'; 1_000]);
    files.save("file", &old);
    let free = run(files.get().space()).expect("the space").free;
    let image = files.ram.image();
    for polls in 0.. {
        let mut desk = Desk::new(Files::new(image.clone()));
        let id = desk.connect();
        desk.polls = Some(polls);
        let said = desk.write(id, "/ext/file", &[&new[..512], &new[512..]]);
        let is_whole = desk.polls.take().is_some();
        let [answer] = &said[..] else { panic!("{polls}: {said:?}") };
        let is_fine = answer.command_status() == Status::Ok;
        let content = desk.files.read("file").expect("a file");
        // When it was told that something went wrong, it can be either.
        assert!(content == new || !is_fine && content == old, "{polls}: {answer:?}");
        assert_eq!(run(desk.files.get().space()).expect("the space").free, free, "{polls}");
        if is_whole {
            assert!(is_fine);
            break;
        }
    }
}

#[test]
fn a_folder_is_deleted_or_an_error_whatever_is_in_it() {
    let files = empty_card();
    let mut desk = Desk::new(files.clone());
    let id = desk.connect();
    for path in ["/ext/d", "/ext/d/in", "/ext/d/in/empty"] {
        assert_eq!(desk.ask(id, make_folder(path)), done());
    }
    files.save("d/in/1", b"1");
    files.save("d/Xqzwyk long.txt", b"2");
    let whole = files.ram.image();
    // Half of a letter, which no text can say. Only a damaged card has it.
    let mut damaged = whole.clone();
    let start = "Xqzwy".encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
    let is_name = |entry: &&mut [u8; 32]| entry[1..11] == start;
    let entry = damaged.blocks.values_mut().flat_map(|block| block.as_chunks_mut().0).find(is_name);
    entry.expect("a long name")[1..3].copy_from_slice(&0xd800u16.to_le_bytes());

    for (image, result) in [(whole, done()), (damaged, Err(Status::Error))] {
        for polls in 0.. {
            let mut desk = Desk::new(Files::new(image.clone()));
            let id = desk.connect();
            desk.polls = Some(polls);
            let answer = desk.ask(id, delete("/ext/d", true));
            let is_whole = desk.polls.take().is_some();
            // When it was dropped before anything was deleted, nobody knows how far it came.
            assert!(answer == result || !is_whole && answer == Err(Status::Error), "{polls}: {answer:?}");
            assert!(answer.is_err() || !desk.files.has("d"), "{polls}");
            if is_whole {
                break;
            }
        }
    }
}

impl Desk {
    /// The status of all that is answered, also to what was asked before.
    fn ask_with_other(&mut self, id: SessionId, content: Content) -> Vec<Status> {
        self.send(id, &Main { command_id: 10, content: Some(content), ..Default::default() });
        self.received(id).iter().map(Main::command_status).collect()
    }
}

#[test]
fn a_file_is_read_in_parts_that_a_program_can_count() {
    let mut desk = Desk::new(empty_card());
    let id = desk.connect();
    let content: Vec<u8> = (0..5_000u32).map(|number| (number / 3) as u8).collect();
    for size in [0, 1, 512, 1_024, 5_000] {
        desk.files.save("file", &content[..size]);
        let said = desk.ask(id, read("/ext/file")).expect("a file");
        let parts: Vec<_> = said
            .into_iter()
            .map(|content| match content {
                Content::StorageReadResponse(read) => read.file.expect("a part").data,
                other => panic!("{other:?}"),
            })
            .collect();
        // An empty one is one part with nothing in it.
        assert_eq!(parts.len(), size.div_ceil(512).max(1));
        assert!(parts[..parts.len() - 1].iter().all(|part| part.len() == 512));
        assert_eq!(parts.concat(), content[..size]);
    }
    assert_eq!(desk.ask(id, read("/ext/none")), Err(Status::ErrorStorageNotExist));
    assert_eq!(desk.ask(id, read("/ext")), Err(Status::ErrorStorageNotExist));
}

#[test]
fn a_list_comes_in_parts_of_eight() {
    for image in cards() {
        let mut desk = Desk::new(Files::new(image));
        let id = desk.connect();
        assert_eq!(desk.ask(id, make_folder("/ext/many")), done());
        assert_eq!(desk.list(id, "/ext/many", false, 0), Ok(vec![vec![]]));
        for number in 0..20 {
            desk.files.save(&format!("many/{number:02}"), &vec![b'x'; number * 10]);
        }
        let parts = desk.list(id, "/ext/many", false, 0).expect("a list");
        assert_eq!(parts.iter().map(Vec::len).collect::<Vec<_>>(), [8, 8, 4]);
        let files: Vec<_> = parts.concat();
        assert_eq!((files[19].name.as_str(), files[19].size, files[19].r#type), ("19", 190, 0));
        // A program that keeps a copy of the small ones asks for those only.
        let small = desk.list(id, "/ext/many", true, 40).expect("a list").concat();
        assert_eq!(small.iter().map(|file| file.size).collect::<Vec<_>>(), [0, 10, 20, 30, 40]);
        // What `md5sum` says about nothing, and about ten of them.
        assert_eq!(small[0].md5sum, "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(small[1].md5sum, "336311a016184326ddbdd61edd4eeb52");
        assert!(files.iter().all(|file| file.md5sum.is_empty()));

        let long = "é".repeat(120);
        assert_eq!(desk.ask(id, make_folder("/ext/long")), done());
        for number in 0..9 {
            desk.files.save(&format!("long/{number}{long}"), b"");
        }
        let names = desk.list(id, "/ext/long", false, 0).expect("a list").concat();
        assert_eq!(names.len(), 9);
        assert!(names.iter().all(|file| file.name.ends_with(&long)));
    }
    let mut desk = Desk::new(empty_card());
    let id = desk.connect();
    let places = desk.list(id, "/", false, 0).expect("a list").concat();
    assert_eq!(places.iter().map(|file| file.name.as_str()).collect::<Vec<_>>(), ["any", "int", "ext"]);
    assert_eq!(desk.list(id, "/ext/none", false, 0), Err(Status::ErrorStorageNotExist));
}

#[test]
fn files_are_moved_and_deleted_as_programs_know_it() {
    let mut desk = Desk::new(empty_card());
    let id = desk.connect();
    for path in ["/ext/a", "/ext/a/b", "/ext/a/b/c", "/ext/empty"] {
        assert_eq!(desk.ask(id, make_folder(path)), done());
    }
    for number in 0..30 {
        desk.files.save(&format!("a/b/c/{number}"), b"some");
    }
    desk.files.save("a/file", b"one");
    desk.files.save("a/other", b"two");
    let changes = desk.files.changes.get();

    assert_eq!(desk.ask(id, make_folder("/ext/a")), Err(Status::ErrorStorageExist));
    assert_eq!(desk.ask(id, make_folder("")), Err(Status::ErrorInvalidParameters));
    assert_eq!(desk.ask(id, delete("/ext/a", false)), Err(Status::ErrorStorageDirNotEmpty));
    assert_eq!(desk.ask(id, rename("/ext/none", "/ext/b")), Err(Status::ErrorStorageNotExist));
    assert_eq!(desk.ask(id, rename("/ext/a", "/ext/a/b/d")), Err(Status::ErrorStorageInvalidName));
    assert_eq!(desk.ask(id, stat("/ext")), Err(Status::ErrorStorageInvalidName));
    // Whoever keeps a copy of the files looks at this to know whether it is old.
    assert_eq!(desk.files.changes.get(), changes);

    // It is no error to delete what is not there.
    assert_eq!(desk.ask(id, delete("/ext/none", true)), done());
    assert_eq!(desk.ask(id, rename("/ext/a/file", "/ext/a/other")), done());
    assert_eq!(desk.files.read("a/other").as_deref(), Some(&b"one"[..]));
    assert_eq!(desk.ask(id, rename("/ext/a", "/ext/z")), done());
    assert_eq!(desk.ask(id, delete("/ext/z", true)), done());
    assert!(!desk.files.has("z") && desk.files.has("empty"));
    assert!(desk.files.changes.get() > changes);

    // A name in any language is a name.
    assert_eq!(desk.ask(id, make_folder("/ext/cartões")), done());
    assert_eq!(desk.ask(id, rename("/ext/cartões", "/ext/カード")), done());
    desk.write(id, "/ext/カード/chave.nfc", &[b"one"]);
    assert_eq!(desk.files.read("カード/chave.nfc").as_deref(), Some(&b"one"[..]));

    let Ok(said) = desk.ask(id, Content::StorageInfoRequest(storage::InfoRequest { path: "/ext".into() })) else {
        panic!("no space")
    };
    let space = run(desk.files.get().space()).expect("the space");
    let expected = storage::InfoResponse { total_space: space.total, free_space: space.free };
    assert_eq!(said, [Content::StorageInfoResponse(expected)]);
}

#[test]
fn to_look_at_the_old_internal_memory_writes_nothing() {
    let mut desk = Desk::new(empty_card());
    let id = desk.connect();
    for sums in [false, true] {
        assert_eq!(desk.list(id, "/int", sums, 0).map(|parts| parts.concat()), Ok(vec![]));
    }
    let folder = storage::File { r#type: storage::file::FileType::Dir as i32, ..Default::default() };
    let expected = Content::StorageStatResponse(storage::StatResponse { file: Some(folder) });
    assert_eq!(desk.ask(id, stat("/int")), Ok(vec![expected]));
    for asked in [stat("/int/x"), read("/int/x"), md5("/int/x"), rename("/ext/none", "/int/x")] {
        assert_eq!(desk.ask(id, asked), Err(Status::ErrorStorageNotExist));
    }
    assert!(!desk.files.has(".int"));
    desk.write(id, "/int/x", &[b"1"]);
    assert_eq!(desk.files.read(".int/x").as_deref(), Some(&b"1"[..]));
}

#[test]
fn a_card_that_is_pulled_out_is_an_answer() {
    let mut desk = Desk::new(empty_card());
    let id = desk.connect();
    desk.files.save("file", &[1; 2_000]);
    desk.send(id, &write(9, "/ext/new", &[2; 512], true));
    desk.files.ram.fail_after(0, oxiflipper_storage::Fault::Gone);
    desk.send(id, &write(9, "/ext/new", &[2; 512], false));
    let said = desk.received(id);
    assert_eq!(said.iter().map(Main::command_status).collect::<Vec<_>>(), [Status::ErrorStorageNotReady]);
    for asked in [read("/ext/file"), stat("/ext/file"), delete("/ext/file", true), make_folder("/ext/x")] {
        assert_eq!(desk.ask(id, asked), Err(Status::ErrorStorageNotReady));
    }
}

#[test]
fn a_card_that_somebody_else_has_is_an_answer_and_nothing_is_left_on_it() {
    let mut desk = Desk::new(empty_card());
    let id = desk.connect();
    // The folder has room for a name from here on.
    desk.write(id, "/ext/old", &[b"1"]);
    let before = run(desk.files.get().space()).expect("the space").free;
    desk.send(id, &write(9, "/ext/new", &[2; 512], true));
    desk.files.is_in_use.set(true);
    desk.send(id, &write(9, "/ext/new", &[2; 512], false));
    let said = desk.received(id);
    assert_eq!(said.iter().map(Main::command_status).collect::<Vec<_>>(), [Status::ErrorStorageAlreadyOpen]);
    assert_eq!(desk.ask(id, stat("/ext/new")), Err(Status::ErrorStorageAlreadyOpen));
    desk.files.is_in_use.set(false);
    assert_eq!(desk.ask(id, stat("/ext/new")), Err(Status::ErrorStorageNotExist));
    assert_eq!(run(desk.files.get().space()).expect("the space").free, before);
}

#[test]
fn what_the_device_is_comes_as_names_and_values() {
    let mut desk = Desk::new(empty_card());
    let id = desk.connect();
    let said = desk.ask(id, Content::SystemDeviceInfoRequest(system::DeviceInfoRequest {})).expect("the facts");
    let facts: Vec<_> = said
        .into_iter()
        .map(|content| match content {
            Content::SystemDeviceInfoResponse(fact) => (fact.key, fact.value),
            other => panic!("{other:?}"),
        })
        .collect();
    let of = |name: &str| facts.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str());
    // The ones without which qFlipper does not go on.
    assert_eq!(of("hardware_name"), Some("Lontra"));
    assert_eq!((of("hardware_target"), of("hardware_color")), (Some("7"), Some("2")));
    assert_eq!((of("firmware_branch"), of("firmware_commit")), (Some("main"), Some("96f9670")));
    assert_eq!((of("protobuf_version_major"), of("radio_alive")), (Some("0"), Some("true")));

    // The link adds one of its own to the first message.
    for (key, count) in
        [("devinfo", facts.len() - 1), ("devinfo.radio.stack", 0), ("devinfo.hardware.uid", 1), ("pwrinfo", 12)]
    {
        let said = desk.ask(id, Content::PropertyGetRequest(property::GetRequest { key: key.into() })).expect(key);
        let found = said.iter().filter(|content| matches!(content, Content::PropertyGetResponse(_))).count();
        // The end is a message of its own.
        assert_eq!(said.len(), found + 1, "{key}");
        assert!(if count == 0 { found > 1 } else { found == count }, "{key}: {found}");
    }
    let wrong = Content::PropertyGetRequest(property::GetRequest { key: "else".into() });
    assert_eq!(desk.ask(id, wrong), Err(Status::ErrorInvalidParameters));
}

#[test]
fn the_device_does_what_an_old_program_asks() {
    let mut desk = Desk::new(empty_card());
    let id = desk.connect();
    let at = |month, weekday| system::DateTime { hour: 3, minute: 4, second: 5, day: 2, month, year: 2027, weekday };
    let set = |month| Content::SystemSetDatetimeRequest(system::SetDateTimeRequest { datetime: Some(at(month, 0)) });
    assert_eq!(desk.ask(id, set(1)), done());
    assert_eq!(desk.ask(id, set(13)), Err(Status::ErrorInvalidParameters));
    let leap = |year| {
        let datetime = system::DateTime { day: 29, year, ..at(2, 0) };
        Content::SystemSetDatetimeRequest(system::SetDateTimeRequest { datetime: Some(datetime) })
    };
    assert_eq!(desk.ask(id, leap(2028)), done());
    assert_eq!(desk.ask(id, leap(2027)), Err(Status::ErrorInvalidParameters));
    assert_eq!(desk.ask(id, set(1)), done());
    let expected = system::GetDateTimeResponse { datetime: Some(at(1, 6)) };
    let get = Content::SystemGetDatetimeRequest(system::GetDateTimeRequest {});
    assert_eq!(desk.ask(id, get), Ok(vec![Content::SystemGetDatetimeResponse(expected)]));

    // Up, Down, Right, Left, OK and Back go down, repeat, are short, are long and go up.
    for (key, r#type) in [(4, 0), (4, 2), (4, 1), (0, 0), (0, 3), (0, 4), (0, 1), (1, 0), (2, 0), (3, 0), (5, 0)] {
        let press = gui::SendInputEventRequest { key, r#type };
        assert_eq!(desk.ask(id, Content::GuiSendInputEventRequest(press)), done());
    }
    let alert = Content::SystemPlayAudiovisualAlertRequest(system::PlayAudiovisualAlertRequest {});
    assert_eq!(desk.ask(id, alert), done());
    // It starts again, and nobody is there to answer.
    let reboot = Content::SystemRebootRequest(system::RebootRequest { mode: 1 });
    desk.send(id, &Main { command_id: 8, content: Some(reboot), ..Default::default() });
    assert_eq!(desk.received(id), []);
    let keys = [
        "Ok Press",
        "Ok Short",
        "Ok Release",
        "Up Press",
        "Up Long",
        "Up Repeat",
        "Up Release",
        "Down Press",
        "Right Press",
        "Left Press",
        "Back Press",
    ];
    let did = desk.device.did.borrow();
    assert_eq!(did[..], [&keys[..], &["alert", "Dfu"]].concat());
}

#[test]
fn two_programs_write_and_read_at_once() {
    let mut desk = Desk::new(empty_card());
    let (usb, phone) = (desk.connect(), desk.connect());
    desk.files.save("long", &[7; 20_000]);
    // It does not take what it asked for yet.
    desk.send(phone, &Main { command_id: 7, content: Some(read("/ext/long")), ..Default::default() });
    desk.send(usb, &write(9, "/ext/one", b"one ", true));
    desk.send(phone, &write(9, "/ext/two", b"two ", true));
    desk.send(usb, &write(9, "/ext/one", b"half", false));
    let read = desk.received(phone);
    assert_eq!(read.len(), 40);
    desk.send(phone, &write(9, "/ext/two", b"half", false));
    assert_eq!((desk.received(usb).len(), desk.received(phone).len()), (1, 1));
    assert_eq!(desk.files.read("one").as_deref(), Some(&b"one half"[..]));
    assert_eq!(desk.files.read("two").as_deref(), Some(&b"two half"[..]));
}

/// The archives of [`Files`] are a list of what is in them.
#[test]
fn an_archive_is_unpacked_with_one_answer_and_closed_whatever_happens() {
    let mut desk = Desk::new(empty_card());
    let id = desk.connect();
    desk.files.save("good.tar", b"folder/\nfolder/file.txt\n");
    desk.files.save("broken.tar", b"file.txt\n!\nlater.txt\n");
    desk.files.save("other.tar", "file.txt\nção.txt\nlater.txt\n".as_bytes());
    for (asked, answer) in [
        (unpack("/ext/good.tar", "/ext/out"), done()),
        (unpack("/ext/none.tar", "/ext/out"), Err(Status::ErrorStorageInvalidParameter)),
        (unpack("/ext/good.tar", "/ext/ção"), Err(Status::ErrorStorageInvalidName)),
        (unpack("/ext/good.tar", "out"), Err(Status::ErrorStorageInvalidName)),
        (unpack("/ext/broken.tar", "/ext/out"), Err(Status::ErrorStorageInternal)),
        (unpack("/ext/other.tar", "/ext/out"), Err(Status::ErrorStorageInvalidName)),
    ] {
        assert_eq!(desk.ask(id, asked.clone()), answer, "{asked:?}");
        assert!(!desk.files.is_unpacking(), "{asked:?}");
    }
    assert_eq!(desk.files.unpacked_into(), Some("/out".into()));
}

#[test]
fn a_card_unpacks_one_archive_at_a_time() {
    let mut desk = Desk::new(empty_card());
    desk.files.save("good.tar", b"folder/\nfolder/file.txt\n");
    let programs = [desk.connect(), desk.connect()];
    let main = Main { command_id: 9, content: Some(unpack("/ext/good.tar", "/ext/out")), ..Default::default() };
    for id in programs {
        desk.link.get_mut().feed(id, &main.encode_length_delimited_to_vec());
    }
    let answers = programs.map(|id| desk.received(id)[0].command_status());
    assert_eq!(answers, [Status::Ok, Status::ErrorStorageAlreadyOpen]);
}
