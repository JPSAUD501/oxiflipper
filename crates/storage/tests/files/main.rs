//! What the storage promises, on cards that other systems made: dosfstools, exfatprogs and the FatFs of Momentum.

#![allow(clippy::unwrap_used, reason = "a test that cannot go on has failed")]

mod card;
mod look;
mod pieces;

use std::{collections::BTreeSet, ops::ControlFlow};

use card::{Image, Ram, run, run_for};
use look::{Look, View, look};
use oxiflipper_storage::{Act, Blank, Error, Fault, Place, Storage, System};

type Files = Storage<Ram>;

const CARDS: [(&str, &[u8]); 5] = [
    ("fat12", include_bytes!("cards/fat12.card")),
    ("fat32", include_bytes!("cards/fat32.card")),
    ("exfat", include_bytes!("cards/exfat.card")),
    ("momentum-fat16", include_bytes!("cards/momentum-fat16.card")),
    ("momentum-exfat", include_bytes!("cards/momentum-exfat.card")),
];

const REMOTE: &str = "/a remote with a long name.ir";
const LONG: &str = "/dir/um nome tão comprido que as suas entradas nunca cabem em um bloco só, com acentuação e também \
                    日本語 no meio, para que cada parte dele fique em outro lugar da pasta e nada disso apareça antes.txt";

fn text(seed: u8, length: usize) -> Vec<u8> {
    (0..).flat_map(|line: u32| format!("{seed:03} line {line:06}\n").into_bytes()).take(length).collect()
}

/// What the lab wrote to every one of the cards.
fn written() -> View {
    let files = [
        ("/keep.txt", 1, 5000),
        (REMOTE, 2, 3000),
        ("/dir/keep too.txt", 3, 7000),
        ("/Portão é aqui.sub", 4, 1000),
        ("/ñandú.nfc", 5, 600),
        ("/nothing", 6, 0),
        ("/dir/uma pasta com nome bem longo/fim.txt", 7, 512),
        ("/pieces a.bin", 8, 9000),
        ("/pieces b.bin", 9, 9000),
        ("/last.txt", 10, 100),
    ];
    let folders = ["/dir", "/dir/uma pasta com nome bem longo", "/empty"].map(|path| (path.into(), None));
    files.map(|(path, seed, length)| (path.into(), Some(text(seed, length)))).into_iter().chain(folders).collect()
}

fn cards() -> impl Iterator<Item = (&'static str, Image)> {
    CARDS.into_iter().map(|(name, bytes)| (name, Image::load(bytes)))
}

fn mounted(image: Image) -> (Ram, Files) {
    let ram = Ram::new(image);
    let mut files = Storage::new(ram.clone());
    run(files.mount()).unwrap();
    (ram, files)
}

/// The mount after a power cut is what completes a change, and it can be dropped like any other call.
fn mounted_after_a_drop(image: Image, polls: usize) -> (Ram, Files) {
    let ram = Ram::new(image);
    let mut files = Storage::new(ram.clone());
    run_for(polls, files.mount());
    match run(files.make_folder("empty/later")) {
        Ok(()) => run(files.delete("empty/later")).unwrap(),
        Err(Error::Gone) => _ = run(files.mount()).unwrap(),
        // The folder that it would be in may be gone.
        Err(error) => assert_eq!(error, Error::NotFound),
    }
    (ram, files)
}

fn names(files: &mut Files, path: &str) -> Vec<(String, bool)> {
    let mut names = vec![];
    let end = run(files.list(path, Place::START, &mut |entry| {
        names.push((entry.name.to_string(), entry.info.is_folder));
        ControlFlow::Continue(())
    }));
    assert_eq!(end, Ok(None));
    names
}

async fn read_all(files: &mut Files, path: &str) -> Result<Vec<u8>, Error> {
    let mut file = files.open(path).await?;
    let (mut all, mut some) = (vec![], [0; 700]);
    loop {
        match files.read(&mut file, all.len() as u64, &mut some).await? {
            0 => return Ok(all),
            count => all.extend(&some[..count]),
        }
    }
}

/// All that the crate itself finds on a card.
fn seen(files: &mut Files) -> View {
    let (mut view, mut folders) = (View::new(), vec![String::new()]);
    while let Some(folder) = folders.pop() {
        for (name, is_folder) in names(files, &folder) {
            let path = format!("{folder}/{name}");
            let bytes = (!is_folder).then(|| run(read_all(files, &path)).unwrap());
            if is_folder {
                folders.push(path.clone());
            }
            view.insert(path, bytes);
        }
    }
    view
}

/// What is on a card. Nothing may be left over from a change.
fn clean(ram: &Ram, when: &str) -> Look {
    let look = look(&ram.image()).unwrap_or_else(|error| panic!("{when}: {error}"));
    assert!(look.lost.is_empty(), "{when}: clusters that no file has");
    assert!(look.copies_match, "{when}: the copies of the table differ");
    assert_eq!(look.leftovers, 0, "{when}: parts of names or clusters that no file counts");
    look
}

/// Where two cards differ, without the bytes.
fn apart(one: &View, other: &View) -> String {
    let length = |view: &View, path: &str| view.get(path).map(|bytes| bytes.as_ref().map(Vec::len));
    let paths: BTreeSet<_> = one.keys().chain(other.keys()).collect();
    let differ = paths.into_iter().filter(|&path| one.get(path) != other.get(path));
    differ.map(|path| format!("{path}: {:?} and {:?}; ", length(one, path), length(other, path))).collect()
}

/// One call of each kind, or a few that make one change together.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Change {
    Create,
    CreateLong,
    Append,
    AppendAfterGap,
    Overwrite,
    Shorten,
    Empty,
    SaveNew,
    SaveOver,
    Rename,
    MoveLong,
    MoveFolder,
    Replace,
    Delete,
    DeleteFolder,
    MakeFolder,
    Label,
}

const CHANGES: [Change; 17] = [
    Change::Create,
    Change::CreateLong,
    Change::Append,
    Change::AppendAfterGap,
    Change::Overwrite,
    Change::Shorten,
    Change::Empty,
    Change::SaveNew,
    Change::SaveOver,
    Change::Rename,
    Change::MoveLong,
    Change::MoveFolder,
    Change::Replace,
    Change::Delete,
    Change::DeleteFolder,
    Change::MakeFolder,
    Change::Label,
];

/// Those that are wrong halfway, with a file under two names.
const MOVES: [Change; 4] = [Change::Rename, Change::MoveLong, Change::MoveFolder, Change::Replace];

async fn save(files: &mut Files, path: &str, bytes: &[u8]) -> Result<(), Error> {
    let mut save = files.save(path).await?;
    for part in bytes.chunks(1337) {
        save.write(part).await?;
    }
    save.finish().await
}

impl Change {
    async fn make(self, files: &mut Files) -> Result<(), Error> {
        match self {
            Self::Create => files.create("dir/novo.txt").await.map(|_| ()),
            Self::CreateLong => files.create(LONG).await.map(|_| ()),
            Self::Append => {
                let mut file = files.open("pieces a.bin").await?;
                let size = file.size();
                files.write(&mut file, size, &text(20, 9000)).await.map(|_| ())
            }
            Self::AppendAfterGap => {
                let mut file = files.open("nothing").await?;
                files.write(&mut file, 5000, &text(21, 600)).await.map(|_| ())
            }
            Self::Overwrite => {
                let mut file = files.open("keep.txt").await?;
                files.write(&mut file, 1000, &text(22, 600)).await.map(|_| ())
            }
            Self::Shorten => {
                let mut file = files.open("pieces b.bin").await?;
                files.shorten(&mut file, 4500).await
            }
            Self::Empty => {
                let mut file = files.open("pieces b.bin").await?;
                files.shorten(&mut file, 0).await
            }
            Self::SaveNew => save(files, "empty/another long name for a file.sub", &text(23, 6000)).await,
            Self::SaveOver => save(files, REMOTE, &text(24, 6000)).await,
            Self::Rename => files.rename("keep.txt", "Keep.TXT").await,
            Self::MoveLong => files.rename(REMOTE, LONG).await,
            Self::MoveFolder => files.rename("dir/uma pasta com nome bem longo", "empty/it").await,
            Self::Replace => files.replace("dir/keep too.txt", REMOTE).await,
            Self::Delete => files.delete("pieces a.bin").await,
            Self::DeleteFolder => files.delete("empty").await,
            Self::MakeFolder => files.make_folder("dir/pasta nova").await,
            Self::Label => files.set_label("OUTRO").await,
        }
    }

    /// The same on a card that is only a list of files.
    fn apply(self, view: &mut View) {
        let mut put = |path: &str, bytes| view.insert(path.into(), Some(bytes));
        match self {
            Self::Create => _ = put("/dir/novo.txt", vec![]),
            Self::CreateLong => _ = put(LONG, vec![]),
            Self::Append => _ = put("/pieces a.bin", [text(8, 9000), text(20, 9000)].concat()),
            Self::AppendAfterGap => _ = put("/nothing", [vec![0; 5000], text(21, 600)].concat()),
            Self::Overwrite => {
                let mut bytes = text(1, 5000);
                bytes[1000..1024].copy_from_slice(&text(22, 24));
                put("/keep.txt", bytes);
            }
            Self::Shorten => _ = put("/pieces b.bin", text(9, 4500)),
            Self::Empty => _ = put("/pieces b.bin", vec![]),
            Self::SaveNew => _ = put("/empty/another long name for a file.sub", text(23, 6000)),
            Self::SaveOver => _ = put(REMOTE, text(24, 6000)),
            Self::Rename => rename(view, "/keep.txt", "/Keep.TXT"),
            Self::MoveLong => rename(view, REMOTE, LONG),
            Self::MoveFolder => rename(view, "/dir/uma pasta com nome bem longo", "/empty/it"),
            Self::Replace => rename(view, "/dir/keep too.txt", REMOTE),
            Self::Delete => _ = view.remove("/pieces a.bin"),
            Self::DeleteFolder => _ = view.remove("/empty"),
            Self::MakeFolder => _ = view.insert("/dir/pasta nova".into(), None),
            Self::Label => {}
        }
    }
}

fn rename(view: &mut View, from: &str, to: &str) {
    let paths: Vec<String> = view.keys().filter(|path| path.starts_with(from)).cloned().collect();
    for path in paths {
        let Some(rest) = path.strip_prefix(from).filter(|rest| rest.is_empty() || rest.starts_with('/')) else {
            continue;
        };
        let bytes = view.remove(&path).unwrap();
        view.insert(format!("{to}{rest}"), bytes);
    }
}

#[test]
fn reads_what_others_wrote() {
    for (name, image) in cards() {
        let (ram, mut files) = mounted(image.clone());
        assert_eq!(apart(&seen(&mut files), &written()), "", "{name}");
        assert_eq!(run(files.label()).unwrap().to_string(), "FLIPPER SD", "{name}");
        // The names of FAT are the same in any case, and so is the short form that each long one has.
        assert_eq!(run(files.stat("DIR/KEEP TOO.TXT")).unwrap().size, 7000, "{name}");
        assert_eq!(run(files.stat("portÃO É AQUI.sub")).unwrap().size, 1000, "{name}");
        let modified = run(files.stat("keep.txt")).unwrap().modified;
        assert_eq!((modified.year, modified.month, modified.day, modified.hour), (2026, 12, 25, 10), "{name}");
        assert!(ram.image() == image, "{name}: reading wrote something");
    }
}

#[test]
fn a_list_goes_on_where_it_stopped() {
    for (name, image) in cards() {
        let (_, mut files) = mounted(image);
        let all = names(&mut files, "");
        let (mut pages, mut from) = (vec![], Some(Place::START));
        while let Some(place) = from {
            let mut page = vec![];
            from = run(files.list("", place, &mut |entry| {
                if page.len() == 3 {
                    return ControlFlow::Break(());
                }
                page.push((entry.name.to_string(), entry.info.is_folder));
                ControlFlow::Continue(())
            }))
            .unwrap();
            pages.extend(page);
        }
        assert_eq!(pages, all, "{name}");
    }
}

#[test]
fn makes_every_change() {
    for (name, image) in cards() {
        for change in CHANGES {
            let (ram, mut files) = mounted(image.clone());
            run(change.make(&mut files)).unwrap_or_else(|error| panic!("{name} {change:?}: {error:?}"));
            run(files.rest()).unwrap();
            let look = clean(&ram, &format!("{name} {change:?}"));
            let mut expected = written();
            change.apply(&mut expected);
            assert!(look.view == expected, "{name} {change:?}: {}", apart(&look.view, &expected));
            assert_eq!(look.label, if change == Change::Label { "OUTRO" } else { "FLIPPER SD" }, "{name} {change:?}");
            assert_eq!(apart(&seen(&mut files), &expected), "", "{name} {change:?}");
        }
    }
}

/// The promise that everything else in the device counts on. The call that comes next is dropped too, because it is
/// the one that has to complete the first.
#[test]
fn a_dropped_call_was_made_or_was_not() {
    for (name, image) in cards() {
        for change in CHANGES {
            let before = written();
            let mut after = before.clone();
            change.apply(&mut after);
            let (mut polls, mut made) = (1, 0);
            loop {
                let (ram, mut files) = mounted(image.clone());
                if run_for(polls, change.make(&mut files)).is_some() {
                    break;
                }
                // Any call can be the next one, and the last one is the one that lets go of the card.
                match polls % 3 {
                    0 => _ = run_for(polls * 7 % 23, files.rest()),
                    1 => assert!(run(files.stat("keep.txt")).is_ok(), "{name} {change:?} after {polls}"),
                    _ => {}
                }
                let unmounted = run_for(polls * 5 % 17, files.unmount()).unwrap_or_else(|| run(files.unmount()));
                assert_eq!(unmounted, Ok(()), "{name} {change:?} after {polls}");
                assert_eq!(run(files.stat("keep.txt")), Err(Error::Gone));
                let look = clean(&ram, &format!("{name} {change:?} after {polls}"));
                let is_made = look.view == after && (look.label == "OUTRO") == (change == Change::Label);
                let was_not = look.view == before && look.label == "FLIPPER SD";
                assert!(is_made || was_not, "{name} {change:?} after {polls}: {}", apart(&look.view, &before));
                assert!(is_made || made == 0, "{name} {change:?} after {polls}: it was made earlier");
                made += usize::from(is_made);
                polls += 1;
            }
            assert!(polls > 2, "{name} {change:?} never waited");
        }
    }
}

/// Whatever way somebody else takes to it, also with a file that was open before.
#[test]
fn a_file_that_somebody_holds_is_of_nobody_else() {
    for (name, image) in cards() {
        let (ram, mut files) = mounted(image);
        let mut before = run(files.open("keep.txt")).unwrap();
        let mut held = run(files.hold("KEEP.TXT")).unwrap();
        run(async {
            let refused = [
                files.open("keep.txt").await.map(|_| ()),
                files.hold("last.txt").await.map(|_| ()),
                files.read(&mut before, 0, &mut [0; 10]).await.map(|_| ()),
                files.write(&mut before, 0, b"mine").await.map(|_| ()),
                files.shorten(&mut before, 0).await,
                files.lengthen(&mut before, 9000).await.map(|_| ()),
                files.delete("keep.txt").await,
                files.rename("keep.txt", "dir/other.txt").await,
                files.replace("keep.txt", "last.txt").await,
                files.replace("last.txt", "keep.txt").await,
                save(&mut files, "keep.txt", b"mine").await,
                files.format("NEW", 1, &mut |_| {}).await.map(|_| ()),
            ];
            assert_eq!(refused, [Err(Error::InUse); 12], "{name}");
            assert_eq!(files.stat("keep.txt").await.unwrap().size, 5000, "{name}");
            // Whatever else is on the card goes on, and the folder that has it too.
            files.rename("last.txt", "first.txt").await.unwrap();

            let mut expected = text(1, 5000);
            let new = text(30, 2048);
            let count = files.write_over(&mut held, 512, &new).await.unwrap();
            assert!(count > 0 && count % 512 == 0, "{name}: {count}");
            expected[512..512 + count].copy_from_slice(&new[..count]);
            // From the middle of a block to after the end, and the file gets no longer.
            files.ask(Act::Clear(&mut held, 1700, 9000)).await.unwrap();
            expected[1700..].fill(0);
            let mut found = vec![0; 6000];
            assert_eq!(files.read(&mut held, 0, &mut found).await, Ok(5000), "{name}");
            assert!(found[..5000] == expected, "{name}");

            files.let_go();
            assert_eq!(files.write(&mut held, 0, b"mine").await, Err(Error::Changed), "{name}");
            assert_eq!(files.read(&mut before, 0, &mut found).await, Ok(5000), "{name}");
            // Whoever takes it next is another one, and a card that was away has nobody.
            let mut next = files.hold("keep.txt").await.unwrap();
            assert_eq!(files.read(&mut held, 0, &mut found).await, Err(Error::Changed), "{name}");
            files.unmount().await.unwrap();
            files.mount().await.unwrap();
            assert_eq!(files.read(&mut next, 0, &mut found).await, Err(Error::Changed), "{name}");
            files.delete("keep.txt").await.unwrap();
            files.rest().await.unwrap();
        });
        clean(&ram, name);
    }
}

/// What a card has for someone who knows nothing of the hidden file. `None` when a change is halfway for them.
fn for_others(cut: &Image) -> Option<View> {
    let mut image = cut.clone();
    image.blocks.retain(|_, block| !block.starts_with(b"OXI2"));
    look(&image).ok().map(|look| look.view)
}

#[test]
fn a_power_cut_leaves_what_was_or_what_is_to_be() {
    for (name, image) in cards() {
        for change in CHANGES {
            let before = written();
            let mut after = before.clone();
            change.apply(&mut after);
            for writes in 0.. {
                let (ram, mut files) = mounted(image.clone());
                ram.fail_after(writes, Fault::Gone);
                if run(change.make(&mut files)).is_ok() {
                    break;
                }
                assert_eq!(run(files.stat("keep.txt")), Err(Error::Gone));
                ram.heal();
                let has_begun = for_others(&ram.image()).is_none_or(|view| view != before);
                let (ram, mut files) = mounted_after_a_drop(ram.image(), writes * 5 % 31);
                run(files.rest()).unwrap();
                let look = look(&ram.image()).unwrap_or_else(|error| panic!("{name} {change:?} cut {writes}: {error}"));
                let fits = has_begun && look.view == after || look.view == before;
                assert!(fits, "{name} {change:?} cut {writes}: {}", apart(&look.view, &before));
            }
        }
    }
}

/// Goes through all that could be an entry, to change it as another system would.
fn change_entries(image: &mut Image, mut change: impl FnMut(&mut [[u8; 32]], usize)) {
    for block in image.blocks.values_mut() {
        let entries = block.as_chunks_mut().0;
        (0..entries.len()).for_each(|n| change(entries, n));
    }
}

/// Gives the entries of a file of exFAT the sum that fits them.
fn sign(set: &mut [[u8; 32]]) {
    let bytes = set.concat().into_iter().enumerate().filter(|(at, _)| !(2..4).contains(at));
    let sum = bytes.fold(0u16, |sum, (_, byte)| sum.rotate_right(1).wrapping_add(byte.into()));
    set[0][2..4].copy_from_slice(&sum.to_le_bytes());
}

/// Whether an entry of exFAT has the letters of this name, which is short enough for one.
fn has_letters(entry: &[u8; 32], name: &str) -> bool {
    let letters = name.encode_utf16().chain(std::iter::repeat(0)).flat_map(u16::to_le_bytes);
    entry[0] == 0xc1 && entry[2..].iter().copied().eq(letters.take(30))
}

/// Cards where something else has the name of the hidden file: a folder, a file with nothing in it, a short one, one
/// of the same length, and a short one that only has zeros, as the hidden file does.
fn cards_with_the_name_taken() -> impl Iterator<Item = (String, Image)> {
    let others = [
        ("empty", b"EMPTY      ", None),
        ("nothing", b"NOTHING    ", None),
        ("last.txt", b"LAST    TXT", None),
        ("last.txt", b"LAST    TXT", Some(512u32)),
        ("last.txt", b"LAST    TXT", Some(100)),
    ];
    cards().flat_map(move |(name, image)| {
        others.map(|(other, short, length)| {
            let (mut image, mut found) = (image.clone(), 0);
            change_entries(&mut image, |entries, n| {
                if entries[n].starts_with(short) {
                    entries[n][..11].copy_from_slice(b"OXIFLIP LOG");
                    if let Some(length) = length {
                        entries[n][28..].copy_from_slice(&length.to_le_bytes());
                    }
                    if n > 0 && entries[n - 1][11] == 0x0f {
                        entries[n - 1][0] = 0xe5;
                    }
                } else if has_letters(&entries[n], other) {
                    let letters: Vec<u8> = "OXIFLIP.LOG".encode_utf16().flat_map(u16::to_le_bytes).collect();
                    let set = &mut entries[n - 2..=n];
                    set[2][2..24].copy_from_slice(&letters);
                    set[1][3] = 11;
                    let sum = letters.iter().fold(0u16, |sum, &byte| sum.rotate_right(1).wrapping_add(byte.into()));
                    set[1][4..6].copy_from_slice(&sum.to_le_bytes());
                    if let Some(length) = length {
                        for at in [8, 24] {
                            set[1][at..at + 8].copy_from_slice(&u64::from(length).to_le_bytes());
                        }
                    }
                    sign(set);
                } else {
                    return;
                }
                found += 1;
            });
            assert_eq!(found, 1, "{name}, {other}");
            if length == Some(100) {
                image.blocks.retain(|_, block| !block.starts_with(&text(10, 100)));
            }
            (format!("{name}, {other} has the name, length {length:?}"), image)
        })
    })
}

/// Cards that were filled elsewhere, so that the hidden file, which comes with the first change, finds no room: no
/// cluster for it, or no entry in the root.
fn full_cards() -> Vec<(String, Image)> {
    let mut full = vec![];
    for (name, image) in cards().filter(|(name, _)| *name != "fat32") {
        let (ram, mut files) = mounted(image.clone());
        let mut number = 0;
        for length in [400_000, 30_000, 512] {
            while run(save(&mut files, &format!("dir/fill {number}"), &text(1, length))).is_ok() {
                number += 1;
            }
        }
        run(files.rest()).unwrap();
        let mut image_without = ram.image();
        change_entries(&mut image_without, |entries, n| {
            // Its cluster stays in use.
            if entries[n].starts_with(b"OXIFLIP LOG") {
                entries[n][0] = 0xe5;
            } else if has_letters(&entries[n], "OXIFLIP.LOG") {
                entries[n - 2..=n].iter_mut().for_each(|entry| entry[0] &= 0x7f);
            }
        });
        full.push((format!("{name}, no cluster"), image_without));
        if name.contains("exfat") {
            continue;
        }
        let (ram, mut files) = mounted(image);
        for number in 0.. {
            if run(files.create(&number.to_string())).is_err() {
                break;
            }
        }
        run(files.rest()).unwrap();
        let mut image = ram.image();
        change_entries(&mut image, |entries, n| {
            if entries[n].starts_with(b"OXIFLIP LOG") {
                entries[n][..11].copy_from_slice(b"SOMEONE LOG");
            }
        });
        full.push((format!("{name}, no entry"), image));
    }
    full
}

/// Without the hidden file, a power cut in the middle of a change cannot be completed. So a change that would be
/// wrong halfway is refused, and the others only leave something over that every system skips.
#[test]
fn a_card_without_the_hidden_file_is_as_safe() {
    let (mut refused, mut wrong) = (vec![], vec![]);
    let full = full_cards().into_iter().map(|(name, image)| (name, image, ["pieces a.bin", "last.txt"].as_slice()));
    let taken = cards_with_the_name_taken().map(|(name, image)| (name, image, ["OXIFLIP.LOG"].as_slice()));
    for (name, image, in_the_way) in full.chain(taken) {
        let before = look(&image).unwrap().view;
        for change in CHANGES {
            let mut after = before.clone();
            change.apply(&mut after);
            for writes in 0.. {
                let (ram, mut files) = mounted(image.clone());
                ram.fail_after(writes, Fault::Gone);
                let result = run(change.make(&mut files));
                ram.heal();
                let (ram, mut files) = mounted(ram.image());
                run(files.rest()).unwrap();
                let when = format!("{name}, {change:?}, cut {writes}");
                match look(&ram.image()) {
                    Ok(look) => {
                        let fits = match result {
                            Err(Error::Gone) => look.view == before || look.view == after,
                            Ok(()) => look.view == after,
                            Err(Error::Full | Error::FolderFull) => look.view == before,
                            Err(Error::NoLog) => look.view == before && MOVES.contains(&change),
                            // On some of the cards, what it would change is what has the name.
                            Err(Error::NotFound) => look.view == before && name.contains("has the name"),
                            Err(_) => false,
                        };
                        if !fits {
                            wrong.push(format!("{when}: {result:?}, {}", apart(&look.view, &before)));
                        }
                    }
                    Err(error) => wrong.push(format!("{when}: {error}")),
                }
                if result != Err(Error::Gone) {
                    refused.extend(result.is_err_and(|error| error != Error::NotFound).then_some(change));
                    break;
                }
            }
        }
        // Once that is deleted, there is room again.
        let (ram, mut files) = mounted(image);
        for path in in_the_way {
            run(files.delete(path)).unwrap_or_else(|error| panic!("{name}: {error:?}"));
        }
        run(files.replace("dir/keep too.txt", REMOTE)).unwrap_or_else(|error| panic!("{name}: {error:?}"));
        run(files.rest()).unwrap();
        assert_eq!(look(&ram.image()).unwrap().view[REMOTE], Some(text(3, 7000)), "{name}");
    }
    assert!(wrong.is_empty(), "{} are wrong:\n{}", wrong.len(), wrong.join("\n"));
    for change in [Change::Delete, Change::DeleteFolder] {
        assert!(!refused.contains(&change), "{change:?}");
    }
}

/// What a card says about a file can be wrong. That must not cost the other files.
#[test]
fn a_file_with_a_wrong_size_hurts_no_other() {
    let sizes = [200_000_000u64, 4_000_000_000, u64::MAX];
    let mut wrong = vec![];
    for (name, image) in cards().filter(|(name, _)| name.contains("exfat")) {
        for (size, flags) in sizes.into_iter().flat_map(|size| [(size, 3), (size, 1)]) {
            let (mut image, mut found) = (image.clone(), 0);
            change_entries(&mut image, |entries, n| {
                if !has_letters(&entries[n], "keep.txt") {
                    return;
                }
                found += 1;
                let set = &mut entries[n - 2..=n];
                set[1][1] = flags;
                set[1][8..16].copy_from_slice(&size.to_le_bytes());
                set[1][24..32].copy_from_slice(&size.to_le_bytes());
                sign(set);
            });
            assert_eq!(found, 1);
            for turn in 0..5 {
                let (ram, mut files) = mounted(image.clone());
                let result = run(async {
                    match turn {
                        0 => files.delete("keep.txt").await,
                        1 => save(&mut files, "keep.txt", b"new").await,
                        2 => files.replace("last.txt", "keep.txt").await,
                        3 => {
                            let mut file = files.open("keep.txt").await?;
                            files.shorten(&mut file, 100).await
                        }
                        _ => {
                            let mut file = files.open("keep.txt").await?;
                            let size = file.size();
                            files.write(&mut file, size, b"more").await.map(|_| ())
                        }
                    }
                });
                let when = format!("{name}, {size}, flags {flags}, {turn}");
                // It can still go, or be replaced, and then what it said that it had is left alone.
                if result != if turn < 3 { Ok(()) } else { Err(Error::Corrupt) } {
                    wrong.push(format!("{when}: {result:?}"));
                }
                run(files.rest()).unwrap();
                let mut files = Storage::new(Ram::new(ram.image()));
                if let Err(error) = run(files.mount()) {
                    wrong.push(format!("{when}: mount gives {error:?}"));
                    continue;
                }
                for (path, bytes) in written() {
                    let is_other = path != "/keep.txt" && (turn != 2 || path != "/last.txt");
                    if let Some(bytes) = bytes.filter(|_| is_other)
                        && run(read_all(&mut files, &path)) != Ok(bytes)
                    {
                        wrong.push(format!("{when}: {path} is hurt"));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} are wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// A card comes from outside, and anything can be on it. Whatever it is, the answer is a value, and nobody asks for a
/// block that the card does not have.
#[test]
fn a_card_with_nonsense_on_it_gives_an_answer() {
    let mut dice = Dice(0x1234_5678);
    for (_, image) in cards() {
        let blocks: Vec<u32> = image.blocks.keys().copied().collect();
        for round in 0..150 {
            let mut image = image.clone();
            for _ in 0..1 + dice.roll(4) {
                // Half of the time in what comes first, which says where everything else is.
                let block = blocks[dice.roll(if round % 2 == 0 { 8 } else { blocks.len() })];
                let (at, length) = (dice.roll(508), 1 << dice.roll(3));
                let value = [0, 1, 0x7f, 0xff, dice.roll(256) as u8][dice.roll(5)];
                image.blocks.get_mut(&block).unwrap()[at..at + length].fill(value);
            }
            let mut files = Storage::new(Ram::new(image));
            if run(files.mount()).is_err() {
                continue;
            }
            _ = run(files.space());
            for change in CHANGES {
                _ = run(change.make(&mut files));
            }
            for path in written().keys() {
                _ = run(async {
                    let (mut file, mut some) = (files.open(path).await?, [0; 9000]);
                    let last = file.size().saturating_sub(100);
                    files.read(&mut file, last, &mut some).await?;
                    files.read(&mut file, 0, &mut some).await
                });
            }
            _ = run(files.rest());
        }
    }
}

/// The block of the hidden file, while a change waits in it.
fn waiting(image: &Image) -> Option<u32> {
    image.blocks.iter().find(|(_, block)| block.starts_with(b"OXI2")).map(|(&at, _)| at)
}

/// Between the cut and the next mount, the card can go through another device. What that one did counts, and it can
/// have done anything with what the change did not get to use.
#[test]
fn a_mount_does_not_undo_what_another_device_did() {
    let mut waited = 0;
    for (name, image) in cards() {
        for (from, to) in [("dir/keep too.txt", "empty/keep.txt"), ("keep.txt", "dir/keep.txt")] {
            for (writes, act) in (0..).flat_map(|writes| (0..3).map(move |act| (writes, act))) {
                let (ram, mut files) = mounted(image.clone());
                ram.fail_after(writes, Fault::Gone);
                if run(files.rename(from, to)).is_ok() {
                    break;
                }
                let mut cut = ram.image();
                let Some(note) = waiting(&cut) else { continue };
                waited += 1;
                let plan = cut.blocks.remove(&note).unwrap();
                let (ram, mut files) = mounted(cut);
                match act {
                    // If the file is there already, it is not empty.
                    0 => _ = run(files.delete("empty")),
                    1 => run(files.rename("last.txt", "first.txt")).unwrap(),
                    _ => run(files.make_folder("dir/two")).unwrap(),
                }
                run(files.rest()).unwrap();
                let mut expected = seen(&mut files);
                if expected.contains_key(&format!("/{to}")) {
                    // It is under both names, and what is next to them does not matter.
                    rename(&mut expected, &format!("/{from}"), &format!("/{to}"));
                }
                let mut later = ram.image();
                later.blocks.insert(note, plan);
                let (_, mut files) = mounted(later);
                let when = format!("{name}, {to}, cut {writes}, act {act}");
                assert_eq!(apart(&seen(&mut files), &expected), "", "{when}");
            }
        }
    }
    assert!(waited > 0);
}

/// Files of exFAT that have the entries that say where they are in two blocks.
fn cards_with_a_seam() -> Vec<(String, Image, String)> {
    let mut all = vec![];
    for (name, image) in cards().filter(|(name, _)| *name == "fat12" || name.contains("exfat")) {
        let (ram, mut files) = mounted(image);
        // On exFAT each takes three entries, so one of these is at the end of a block of 16.
        for number in 0..16 {
            run(save(&mut files, &format!("empty/n{number}"), &text(1, 3000))).unwrap();
        }
        run(files.unmount()).unwrap();
        if name.contains("exfat") {
            all.push((name.into(), one_that_looks_the_same(&ram.image()), "empty/n5".into()));
        }
        all.extend((0..16).map(|number| (name.into(), ram.image(), format!("empty/n{number}"))));
    }
    all
}

/// The first of the two blocks has a sum of 16 bits and a date. Here both stay the same when `last.txt` takes the place
/// of `empty/n5`, so that block cannot tell whether it was written.
fn one_that_looks_the_same(image: &Image) -> Image {
    let is_first = |at: u32| {
        let next = image.get(at + 1);
        image.get(at)[480] == 0x85 && has_letters(next[32..64].try_into().unwrap(), "n5")
    };
    let block = image.blocks.keys().copied().find(|&at| is_first(at)).unwrap();
    let first = |image: &Image| -> [u8; 32] { image.get(block)[480..].try_into().unwrap() };
    for filler in 0..100 {
        let with = |length| {
            let (ram, mut files) = mounted(image.clone());
            run(save(&mut files, "filler", &text(5, 1 + filler * 4096))).unwrap();
            run(save(&mut files, "last.txt", &text(10, length))).unwrap();
            run(files.unmount()).unwrap();
            ram.image()
        };
        let (ram, mut files) = mounted(with(1000));
        run(files.replace("last.txt", "empty/n5")).unwrap();
        let mut set = vec![first(&ram.image())];
        set.extend(&ram.image().get(block + 1).as_chunks().0[..2]);
        let length = (1000..3000usize).find(|length| {
            for at in [8, 24] {
                set[1][at..at + 8].copy_from_slice(&length.to_le_bytes());
            }
            sign(&mut set);
            set[0] == first(image)
        });
        if let Some(length) = length {
            return with(length);
        }
    }
    panic!("no length gives the same sum");
}

/// What a computer does with clusters that no file has: it makes one of them.
fn recovered(image: &Image) -> Option<Image> {
    let look = look(image).ok()?;
    let first = *look.lost.first()?;
    let size = look.lost.len() * look.cluster;
    let (ram, mut files) = mounted(image.clone());
    run(files.create("found.rec")).unwrap();
    run(files.unmount()).unwrap();
    let mut image = ram.image();
    change_entries(&mut image, |entries, n| {
        if entries[n].starts_with(b"FOUND   REC") {
            entries[n][26..28].copy_from_slice(&(first as u16).to_le_bytes());
            entries[n][28..].copy_from_slice(&(size as u32).to_le_bytes());
        } else if has_letters(&entries[n], "found.rec") {
            let set = &mut entries[n - 2..=n];
            set[1][1] = 3;
            set[1][20..24].copy_from_slice(&first.to_le_bytes());
            for at in [8, 24] {
                set[1][at..at + 8].copy_from_slice(&(size as u64).to_le_bytes());
            }
            sign(set);
        }
    });
    Some(image)
}

#[test]
fn a_change_across_two_blocks_is_whole_after_a_cut() {
    let (mut waited, mut given) = (BTreeSet::new(), 0);
    for (name, image, path) in cards_with_a_seam() {
        for turn in 0..5 {
            let make = |files: &mut Files| {
                run(async {
                    match turn {
                        0 => save(files, &path, &text(2, 6000)).await,
                        1 => files.replace("last.txt", &path).await,
                        2 => {
                            let mut file = files.open(&path).await?;
                            let size = file.size();
                            files.write(&mut file, size, &text(3, 6000)).await.map(|_| ())
                        }
                        3 => {
                            let mut file = files.open(&path).await?;
                            files.shorten(&mut file, 700).await
                        }
                        // The new name can start in the block that has the old one.
                        _ => files.rename(&path, &format!("{path} {}", "x".repeat(200))).await,
                    }
                })
            };
            let before = look(&image).unwrap().view;
            let (ram, mut files) = mounted(image.clone());
            make(&mut files).unwrap();
            run(files.rest()).unwrap();
            let after = clean(&ram, &name).view;
            for writes in 0.. {
                let (ram, mut files) = mounted(image.clone());
                ram.fail_after(writes, Fault::Gone);
                if make(&mut files).is_ok() {
                    break;
                }
                let mut cut = ram.image();
                let when = format!("{name}, {path}, {turn}, cut {writes}");
                let has_begun = for_others(&cut).is_none_or(|view| view != before);
                let (ram, mut files) = mounted(cut.clone());
                run(files.rest()).unwrap();
                let look = look(&ram.image()).unwrap_or_else(|error| panic!("{when}: {error}"));
                let fits = has_begun && look.view == after || look.view == before;
                assert!(fits, "{when}: {}", apart(&look.view, &before));

                let Some(note) = waiting(&cut) else { continue };
                waited.insert(name.clone());
                let plan = cut.blocks.remove(&note).unwrap();
                let Some(mut later) = recovered(&cut) else { continue };
                given += 1;
                let there = seen(&mut mounted(later.clone()).1);
                later.blocks.insert(note, plan);
                assert_eq!(
                    apart(&seen(&mut mounted(later).1), &there),
                    "",
                    "{when}, and someone else has the clusters"
                );
            }
        }
        // An open file knows when its change was given up, because the hidden file did not take it.
        for writes in 0.. {
            let (ram, mut files) = mounted(image.clone());
            let mut file = run(files.open(&path)).unwrap();
            let size = file.size();
            ram.fail_after(writes, Fault::Damaged);
            _ = run(files.write(&mut file, size, &text(3, 6000)));
            let has_failed = ram.has_failed();
            ram.heal();
            let mut some = [0; 6000];
            let count = run(files.read(&mut file, size, &mut some)).unwrap();
            let bytes = run(read_all(&mut files, &path)).unwrap();
            assert_eq!(some[..count], bytes[size as usize..], "{name}, {path}, refused at {writes}");
            if !has_failed {
                break;
            }
        }
    }
    assert!(waited.len() == 3 && given > 0);
}

/// The clusters of `dir/long`, or how the table of FAT12 ends them.
fn clusters_of_long(image: &Image) -> Vec<u32> {
    let entry =
        image.blocks.values().flat_map(|block| block.as_chunks::<32>().0).find(|it| it.starts_with(b"LONG    "));
    let mut all = vec![entry.map_or(0, |entry| u32::from(entry[26]) | u32::from(entry[27]) << 8)];
    while let Some(&last) = all.last().filter(|last| (2..0xff8).contains(*last)) {
        let byte = |at: u32| u32::from(image.get(1 + at / 512)[at as usize % 512]);
        let at = last * 3 / 2;
        all.push((byte(at) | byte(at + 1) << 8) >> (last % 2 * 4) & 0xfff);
    }
    all
}

/// The FAT12 card with a file `dir/long` that ends in a cluster, and how long it is.
fn card_with_a_long_file(until: u32) -> (Ram, Files, usize) {
    let start = |clusters: u32| {
        let length = 512 * clusters as usize;
        let (ram, mut files) = mounted(cards().next().unwrap().1);
        run(files.make_folder("dir/folder")).unwrap();
        run(save(&mut files, "dir/long", &text(1, length))).unwrap();
        (ram, files, length)
    };
    let last = |ram: &Ram| clusters_of_long(&ram.image()).into_iter().nth_back(1);
    // From some point on, its clusters are in a row.
    let some = start(200);
    let (ram, files, length) = start(200 + until - last(&some.0).unwrap());
    assert_eq!(last(&ram), Some(until));
    (ram, files, length)
}

/// The number of a cluster of FAT12 can lie across two blocks of the table, and half of it must not lead anywhere. This
/// looks at the card right after the cut, as any other device would, and never asks our mount.
#[test]
fn a_link_across_two_blocks_leads_nowhere_until_it_is_whole() {
    // The first has four of its bits in the first block, and the other one eight.
    for (split, others) in [341, 682].into_iter().flat_map(|split| (0..17).map(move |others| (split, others))) {
        for turn in 0..4 {
            // The folder is to have the cluster after the file, and one of the files goes on to the next in a row, which
            // makes a link that cannot be cut.
            let (ram, mut files, length) = match turn {
                2 => card_with_a_long_file(split + 6),
                3 => card_with_a_long_file(split - 1),
                _ => card_with_a_long_file(split),
            };
            let length = if turn == 2 { length - 3072 } else { length };
            let append = |files: &mut Files, bytes: usize| {
                let mut file = run(files.open("dir/long"))?;
                run(files.write(&mut file, length as u64, &text(3, bytes))).map(|_| ())
            };
            if turn == 3 {
                (0..30).for_each(|n| _ = run(files.create(&format!("dir/folder/F{n}"))).unwrap());
            }
            run(save(&mut files, "others", &text(5, others * 512))).unwrap();
            if turn == 1 {
                append(&mut files, 3000).unwrap();
            }
            let make = |files: &mut Files| match turn {
                0 => append(files, 3000),
                1 => run(async {
                    let mut file = files.open("dir/long").await?;
                    files.shorten(&mut file, length as u64).await
                }),
                2 => {
                    let mut file = run(files.open("dir/long"))?;
                    run(files.shorten(&mut file, length as u64))?;
                    append(files, 3000)
                }
                _ => run(files.create("dir/folder/one more")).map(|_| ()),
            };
            run(files.unmount()).unwrap();
            let image = ram.image();
            let mut states = vec![look(&image).unwrap().view];
            let mut files = Storage::new(ram.clone());
            run(files.mount()).unwrap();
            make(&mut files).unwrap();
            run(files.unmount()).unwrap();
            states.push(clean(&ram, "whole").view);
            if turn == 2 {
                let mut between = states[0].clone();
                between.insert("/dir/long".into(), Some(text(1, length)));
                states.push(between);
            }
            for writes in 0.. {
                let (ram, mut files) = mounted(image.clone());
                ram.fail_after(writes, Fault::Gone);
                if make(&mut files).is_ok() {
                    break;
                }
                let when = format!("cluster {split}, {others} others, {turn}, cut {writes}");
                assert!(waiting(&ram.image()).is_none(), "{when}: it needs no hidden file");
                let look = look(&ram.image()).unwrap_or_else(|error| panic!("{when}: {error}"));
                assert!(states.contains(&look.view), "{when}: {}", apart(&look.view, &states[0]));
            }
        }
    }
}

/// A link that lies across two blocks passes over most of the free clusters, and they are still there for the next one.
#[test]
fn a_file_that_grows_bit_by_bit_gets_all_the_room() {
    for (name, image) in cards().filter(|(name, _)| *name != "fat32") {
        let (_, mut files) = mounted(image);
        let mut file = run(files.create("long")).unwrap();
        let bytes = text(1, 512);
        let error = loop {
            let end = file.size();
            if let Err(error) = run(files.write(&mut file, end, &bytes)) {
                break error;
            }
        };
        assert_eq!((error, run(files.space()).unwrap().free), (Error::Full, 0), "{name}");
    }
}

/// When none of the clusters that are left can follow the last one, only what needs that is refused.
#[test]
fn a_file_that_cannot_grow_can_still_be_saved_again() {
    let (ram, mut files, length) = card_with_a_long_file(682);
    for (number, bytes) in [400_000, 30_000, 512].into_iter().flat_map(|bytes| (0..60).map(move |n| (n, bytes))) {
        _ = run(save(&mut files, &format!("dir/{bytes} {number}"), &text(5, bytes)));
    }
    assert_eq!(run(files.space()).unwrap().free, 0);
    run(files.delete("keep.txt")).unwrap();
    let mut file = run(files.open("dir/long")).unwrap();
    assert_eq!(run(files.write(&mut file, length as u64, b"more")), Err(Error::Full));
    assert_eq!(run(files.read(&mut file, 0, &mut [0; 9])), Ok(9));
    run(save(&mut files, "dir/new", &text(2, 5000))).unwrap();
    assert_eq!(run(files.write(&mut file, length as u64, b"more")), Err(Error::Full));
    run(files.rest()).unwrap();
    assert_eq!(clean(&ram, "").view["/dir/long"], Some(text(1, length)));
}

#[test]
fn a_block_that_does_not_take_a_write_hurts_nothing_else() {
    for (name, image) in cards() {
        for change in CHANGES {
            let before = written();
            let mut after = before.clone();
            change.apply(&mut after);
            for writes in 0.. {
                let (ram, mut files) = mounted(image.clone());
                ram.fail_after(writes, Fault::Damaged);
                let result = run(change.make(&mut files));
                if !ram.has_failed() {
                    break;
                }
                // The change can be there already when the block of the hidden file is the one that fails.
                assert!(matches!(result, Ok(()) | Err(Error::Damaged)), "{name} {change:?} at {writes}: {result:?}");
                // What can still be read is read.
                assert_eq!(run(files.stat("dir")).map(|info| info.is_folder), Ok(true), "{name} {change:?}");
                ram.heal();
                // If that is what happened, it is now a file like any other.
                if run(files.stat("OXIFLIP.LOG")).is_ok() {
                    run(files.delete("OXIFLIP.LOG")).unwrap();
                }
                run(files.rest()).unwrap();
                let look = clean(&ram, &format!("{name} {change:?} at {writes}"));
                assert!(look.view == after || look.view == before, "{name} {change:?} at {writes}");
            }
        }
    }
}

/// What needs the hidden file is refused once its block breaks, until someone deletes the file.
#[test]
fn a_hidden_file_on_a_broken_block_costs_nothing_else() {
    let names = ["keep.txt", "dir/keep.txt"];
    let mut found = BTreeSet::new();
    for (name, image) in cards() {
        let mut has_begun = false;
        for (polls, is_mounted_again) in (0..).flat_map(|polls| [(polls, true), (polls, false)]) {
            let (ram, mut files) = mounted(image.clone());
            if run_for(polls, files.rename(names[0], names[1])).is_some() {
                break;
            }
            let Some(block) = waiting(&ram.image()) else { continue };
            let when = format!("{name}, dropped after {polls}");
            ram.0.borrow_mut().broken = Some(block);
            if is_mounted_again {
                // Nobody can complete a change that began and then can no longer be read.
                if std::mem::replace(&mut has_begun, true) {
                    continue;
                }
                run(files.mount()).unwrap();
            }
            let result = run(files.rest());
            assert!(matches!(result, Ok(()) | Err(Error::Damaged)), "{when}: {result:?}");
            let is_moved = run(files.stat(names[0])) == Err(Error::NotFound);
            found.insert(is_moved);
            let [from, to] = if is_moved { [names[1], names[0]] } else { names };
            assert_eq!(run(read_all(&mut files, from)), Ok(text(1, 5000)), "{when}");
            run(files.delete("last.txt")).unwrap();
            assert_eq!(run(files.rename(from, to)), Err(Error::NoLog), "{when}");
            run(files.delete("OXIFLIP.LOG")).unwrap();
            // The block is free now, so the next one who takes it can be the one who finds out.
            if run(files.rename(from, to)) != Ok(()) {
                run(files.rename(from, to)).unwrap();
            }
            assert_eq!(run(read_all(&mut files, to)), Ok(text(1, 5000)), "{when}");
        }
    }
    assert_eq!(found.len(), 2);
}

/// FAT32 keeps how many clusters are free. It is on the card only while nobody changes anything.
#[test]
fn a_dropped_rest_leaves_no_count_that_gets_old() {
    let (_, image) = cards().find(|(name, _)| *name == "fat32").unwrap();
    // Another one like it is a copy that nobody keeps up to date.
    let at = *image.blocks.iter().find(|(_, block)| block.starts_with(b"RRaA")).unwrap().0;
    let counted = |ram: &Ram| ram.image().get(at)[488..492] != [0xff; 4];
    for (polls, way) in (0..14).flat_map(|polls| (0..4).map(move |way| (polls, way))) {
        let when = format!("after {polls}, way {way}");
        let (ram, mut files) = mounted(image.clone());
        run(files.space()).unwrap();
        run(save(&mut files, "dir/one", &text(1, 3000))).unwrap();
        assert!(!counted(&ram));
        _ = if way == 0 { run_for(polls, files.unmount()) } else { run_for(polls, files.rest()) };
        if way == 1 {
            run(files.rest()).unwrap();
            assert!(counted(&ram), "{when}: the next one makes up for it");
        }
        if way == 2 || files.system().is_none() {
            run(files.mount()).unwrap();
        }
        run(save(&mut files, "dir/two", &text(2, 20_000))).unwrap();
        look(&ram.image()).unwrap_or_else(|error| panic!("{when}: {error}"));
    }
}

struct Dice(u32);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as usize % sides
    }
}

/// Hundreds of changes in no order, some of them dropped, next to the same on a list of files.
#[test]
fn many_changes_in_a_row_stay_right() {
    const FOLDERS: [&str; 3] = ["", "/dir", "/empty"];
    for (name, image) in cards() {
        for seed in 1..=4 {
            let (ram, mut files) = mounted(image.clone());
            let (mut model, mut dice) = (written(), Dice(0x9e37_79b9 >> seed));
            for turn in 0..400 {
                let mut path = || {
                    let number = dice.roll(12);
                    let folder = FOLDERS[dice.roll(3)];
                    if number % 2 == 0 {
                        format!("{folder}/F{number}.TXT")
                    } else {
                        format!("{folder}/ação {number} com nome longo.txt")
                    }
                };
                let (one, two) = (path(), path());
                let bytes = text(dice.roll(200) as u8, dice.roll(9000));
                let polls = if dice.roll(3) == 0 { dice.roll(120) } else { usize::MAX };
                let mut after = model.clone();
                let had = model.get(&one).cloned().flatten();
                let is_ok;
                let done = match dice.roll(6) {
                    0 | 1 => {
                        is_ok = true;
                        after.insert(one.clone(), Some(bytes.clone()));
                        run_for(polls, save(&mut files, &one, &bytes))
                    }
                    2 => {
                        is_ok = had.is_some();
                        after.remove(&one);
                        run_for(polls, files.delete(&one))
                    }
                    3 => {
                        is_ok = had.is_some() && one != two && !model.contains_key(&two);
                        if is_ok {
                            rename(&mut after, &one, &two);
                        }
                        if one == two { Some(Err(Error::Exists)) } else { run_for(polls, files.rename(&one, &two)) }
                    }
                    4 => {
                        is_ok = had.is_some() && one != two;
                        if is_ok {
                            rename(&mut after, &one, &two);
                        }
                        if one == two { Some(Err(Error::Exists)) } else { run_for(polls, files.replace(&one, &two)) }
                    }
                    _ => {
                        is_ok = had.is_some();
                        if let Some(had) = had {
                            after.insert(one.clone(), Some([had, bytes.clone()].concat()));
                        }
                        run_for(polls, async {
                            let mut file = files.open(&one).await?;
                            let size = file.size();
                            files.write(&mut file, size, &bytes).await.map(|_| ())
                        })
                    }
                };
                if let Some(result) = done {
                    let is_full = matches!(result, Err(Error::Full | Error::FolderFull));
                    assert!(is_full || result.is_ok() == is_ok, "{name} {seed}/{turn}: {result:?}");
                    if result.is_ok() {
                        model = after.clone();
                    }
                }
                if done.is_none() || turn % 20 == 0 {
                    run(files.rest()).unwrap();
                    let look = clean(&ram, &format!("{name} {seed}/{turn}"));
                    if done.is_none() && look.view == after {
                        model = after;
                    }
                    assert!(look.view == model, "{name} {seed}/{turn}: {}", apart(&look.view, &model));
                }
            }
            assert_eq!(apart(&seen(&mut files), &model), "", "{name} {seed}");
        }
    }
}

#[test]
fn an_open_file_knows_when_it_is_no_longer_there() {
    for (name, image) in cards() {
        let (_, mut files) = mounted(image);
        let mut keep = run(files.open("keep.txt")).unwrap();
        let mut last = run(files.open("last.txt")).unwrap();
        run(files.write(&mut keep, 5000, b"mais")).unwrap();
        run(files.rename("last.txt", "first.txt")).unwrap();
        let mut some = [0; 8];
        assert_eq!(run(files.read(&mut keep, 5000, &mut some)), Ok(4), "{name}");
        assert_eq!(some[..4], *b"mais", "{name}");
        assert_eq!(run(files.read(&mut last, 0, &mut some)), Err(Error::Changed), "{name}");
        let mut other = run(files.open("keep.txt")).unwrap();
        run(files.shorten(&mut keep, 2)).unwrap();
        assert_eq!(run(files.read(&mut other, 0, &mut some)), Ok(2), "{name}");
        run(save(&mut files, "keep.txt", b"new")).unwrap();
        assert_eq!(run(files.read(&mut other, 0, &mut some)), Ok(3), "{name}");
        assert_eq!(some[..3], *b"new", "{name}");
    }
}

/// What comes after a file that went can get its entries, its short name and its date.
#[test]
fn an_open_file_never_becomes_another() {
    for (name, image) in cards() {
        for way in 0..3 {
            let (_, mut files) = mounted(image.clone());
            run(save(&mut files, "dir/remote one.ir", b"one")).unwrap();
            let mut one = run(files.open("dir/remote one.ir")).unwrap();
            run(async {
                if way == 0 {
                    return files.rename("dir/remote one.ir", "one.ir").await;
                }
                files.delete("dir/remote one.ir").await?;
                if way == 1 { files.make_folder("dir/remote one.ir").await } else { Ok(()) }
            })
            .unwrap();
            run(save(&mut files, "dir/remote two.ir", b"two two")).unwrap();
            assert_eq!(run(files.read(&mut one, 0, &mut [0; 8])), Err(Error::Changed), "{name}");
            assert_eq!(run(files.write(&mut one, 0, b"XXX")), Err(Error::Changed), "{name}");
            assert_eq!(run(files.shorten(&mut one, 1)), Err(Error::Changed), "{name}");
            assert_eq!(run(read_all(&mut files, "dir/remote two.ir")).unwrap(), b"two two", "{name}");
        }
    }
}

/// The power goes after each block of a long save that keeps what it has.
#[test]
fn a_power_cut_takes_no_more_of_a_long_save_than_what_was_not_kept() {
    for (name, image) in cards() {
        let cluster = look(&image).unwrap().cluster;
        let whole = text(23, 5 * cluster + 700);
        for writes in 0.. {
            let (ram, mut files) = mounted(image.clone());
            ram.fail_after(writes, Fault::Gone);
            let saved = run(async {
                let mut save = files.save("dir/long").await?;
                for part in whole.chunks(cluster) {
                    save.write(part).await?;
                    save = save.keep().await?;
                }
                save.finish().await
            });
            ram.heal();
            if saved.is_ok() {
                run(files.unmount()).unwrap();
                assert_eq!(clean(&ram, name).view["/dir/long"].as_ref(), Some(&whole));
                break;
            }
            let (ram, mut files) = mounted(ram.image());
            run(files.unmount()).unwrap();
            let look = look(&ram.image()).unwrap_or_else(|error| panic!("{name} cut {writes}: {error}"));
            assert!(look.lost.len() <= 1, "{name} cut {writes}: {} clusters that no file has", look.lost.len());
            let Some(Some(kept)) = look.view.get("/dir/long") else { continue };
            assert!(whole.starts_with(kept) && kept.len().is_multiple_of(cluster), "{name} cut {writes}");
        }
    }
}

#[test]
fn a_save_can_read_the_file_that_it_replaces() {
    let (ram, mut files) = mounted(cards().next().unwrap().1);
    let mut old = run(files.open("keep.txt")).unwrap();
    run(async {
        let mut save = files.save("keep.txt").await.unwrap();
        save.write(b"new line\n").await.unwrap();
        let (mut at, mut some) = (0, [0; 600]);
        loop {
            let count = save.read(&mut old, at, &mut some).await.unwrap();
            if count == 0 {
                break;
            }
            // Each write is given up a few times first, which adds nothing.
            for polls in 0..4 {
                if run_for(polls, save.write(&some[..count])).is_some() {
                    at += count as u64;
                    break;
                }
                if polls == 3 {
                    save.write(&some[..count]).await.unwrap();
                    at += count as u64;
                }
            }
        }
        save.finish().await.unwrap();
    });
    run(files.rest()).unwrap();
    let look = clean(&ram, "");
    assert_eq!(look.view["/keep.txt"], Some([b"new line\n".to_vec(), text(1, 5000)].concat()));
}

#[test]
fn says_why_it_cannot() {
    for (name, image) in cards() {
        let (ram, mut files) = mounted(image);
        run(files.make_folder("dir/two")).unwrap();
        run(files.rest()).unwrap();
        let before = clean(&ram, "").view;
        assert_eq!(run(files.delete("dir")), Err(Error::NotEmpty), "{name}");
        assert_eq!(run(files.rename("dir", "dir/two/three")), Err(Error::Inside), "{name}");
        assert_eq!(run(files.rename("empty", "empty/it")), Err(Error::Inside), "{name}");
        assert_eq!(run(files.rename("keep.txt", "DIR")), Err(Error::Exists), "{name}");
        assert_eq!(run(files.replace("keep.txt", "dir")), Err(Error::IsAFolder), "{name}");
        assert_eq!(run(files.make_folder("keep.txt/a")), Err(Error::NotAFolder), "{name}");
        assert_eq!(run(files.make_folder("Empty")), Err(Error::Exists), "{name}");
        assert_eq!(run(files.create("nowhere/a")).err(), Some(Error::NotFound), "{name}");
        for bad in ["a:b", "..", "a ", "oxiflip.log", &"a".repeat(256)] {
            assert_eq!(run(files.create(bad)).err(), Some(Error::BadName), "{name} {bad}");
        }
        assert_eq!(run(files.stat("oxiflip.log")), Err(Error::NotFound), "{name}");
        run(files.rest()).unwrap();
        let look = clean(&ram, "");
        assert!(look.view == before, "{name}");
    }
}

#[test]
fn a_full_card_loses_nothing() {
    for (name, image) in cards().filter(|(name, _)| *name != "fat32") {
        let (ram, mut files) = mounted(image);
        let free = run(files.space()).unwrap().free;
        let mut kept = 0u8;
        let bytes = text(30, 400_000);
        let error = loop {
            match run(save(&mut files, &format!("fill {kept}"), &bytes)) {
                Ok(()) => kept += 1,
                Err(error) => break error,
            }
        };
        assert_eq!(error, Error::Full, "{name}");
        assert!(free / 400_000 >= kept.into() && u64::from(kept) + 1 >= free / 400_000, "{name}: {kept} in {free}");
        run(files.rest()).unwrap();
        let look = clean(&ram, "");
        assert_eq!(look.view.len(), written().len() + usize::from(kept), "{name}");
        run(files.delete("fill 0")).unwrap();
        run(save(&mut files, "fill again", &bytes)).unwrap();
    }
}

#[test]
fn a_folder_takes_as_many_files_as_it_can() {
    for (name, image) in cards() {
        let (ram, mut files) = mounted(image);
        // Their short names only differ by the number, and there are more than the first few.
        for number in 0..150 {
            run(files.create(&format!("empty/a remote for the living room {number}.ir"))).unwrap();
        }
        run(files.rest()).unwrap();
        let look = clean(&ram, "");
        assert_eq!(look.view.keys().filter(|path| path.starts_with("/empty/")).count(), 150, "{name}");
    }
}

#[test]
fn formats_a_card_of_any_size() {
    for (megabytes, system) in [
        (4, System::Fat12),
        (64, System::Fat16),
        (1024, System::Fat16),
        (4096, System::Fat32),
        (30_000, System::Fat32),
        (64_000, System::ExFat),
        (1_000_000, System::ExFat),
    ] {
        let ram = Ram::new(Image::empty(megabytes * 2048));
        let mut files = Storage::new(ram.clone());
        assert_eq!(run(files.mount()), Err(Error::Unknown));
        let mut done = 0;
        let mut progress = |percent| {
            assert!(percent >= done);
            done = percent;
        };
        assert_eq!(run(files.format("Flipper", 0x1234_5678, &mut progress)), Ok(system), "{megabytes} MB");
        assert_eq!(done, 100);
        let label = if system == System::ExFat { "Flipper" } else { "FLIPPER" };
        assert_eq!(run(files.label()).unwrap().to_string(), label);
        let space = run(files.space()).unwrap();
        assert!(space.free > u64::from(megabytes) * 950_000, "{megabytes} MB: {space:?}");
        run(files.make_folder("dir")).unwrap();
        run(save(&mut files, "dir/日本語.txt", &text(1, 300_000))).unwrap();
        run(files.rest()).unwrap();
        let look = clean(&ram, "");
        assert_eq!(look.view["/dir/日本語.txt"], Some(text(1, 300_000)), "{megabytes} MB");
        assert_eq!(look.label, label, "{megabytes} MB");
    }
}

#[test]
fn an_empty_disk_needs_no_more_than_its_blocks() {
    for (count, system) in [
        (Blank::LEAST, System::Fat12),
        (2880, System::Fat12),
        (64 * 2048, System::Fat16),
        (2048 * 2048, System::Fat16),
        (4095 * 2048, System::Fat32),
    ] {
        let blank = Blank::new(count, "Flipper", 0x1234_5678).unwrap();
        let ram = Ram::new(Image::empty(count));
        let mut files = Storage::new(ram.clone());
        for (block, bytes) in blank.blocks() {
            assert_eq!(run(files.mount()), Err(Error::Unknown), "{count}: it counts before block {block}");
            ram.0.borrow_mut().image.blocks.insert(block, bytes);
        }
        assert_eq!(run(files.mount()), Ok(system), "{count}");
        assert_eq!(run(files.label()).unwrap().to_string(), "FLIPPER");
        clean(&ram, "new");
        let kept = text(1, 20_000);
        run(files.make_folder("dir")).unwrap();
        run(save(&mut files, "dir/日本語.txt", &kept)).unwrap();
        run(files.rest()).unwrap();
        assert_eq!(clean(&ram, "used").view["/dir/日本語.txt"], Some(kept), "{count}");
    }
    assert_eq!(Blank::new(Blank::LEAST - 1, "", 1), Err(Error::Unknown));
    assert_eq!(Blank::new(64_000 * 2048, "", 1), Err(Error::Unknown));
}

#[test]
fn a_format_does_not_go_on_with_another_card() {
    let ram = Ram::new(Image::load(CARDS[1].1));
    let mut files = Storage::new(ram.clone());
    let mut format = run(files.start_format("", 1)).unwrap();
    run(files.go_on_formatting(&mut format)).unwrap();
    let another = Image::load(CARDS[1].1);
    ram.0.borrow_mut().image = another.clone();
    run(files.mount()).unwrap();
    assert_eq!(run(files.go_on_formatting(&mut format)), Err(Error::Changed));
    assert!(ram.image() == another);
}

#[test]
fn a_format_goes_on_whoever_looks_at_the_card_meanwhile() {
    for (name, card) in CARDS {
        let ram = Ram::new(Image::load(card));
        let mut files = Storage::new(ram.clone());
        let mut format = run(files.start_format("", 1)).unwrap();
        let mut pieces = 0;
        loop {
            assert_eq!(run(files.stat("")), Err(Error::InUse));
            assert_eq!(run(files.space()), Err(Error::InUse));
            assert_eq!(run(files.make_folder("dir")), Err(Error::InUse));
            assert_eq!(run(files.delete("keep.txt")), Err(Error::InUse));
            assert_eq!(run(files.rest()), Err(Error::InUse));
            pieces += 1;
            if run(files.go_on_formatting(&mut format)).unwrap().1.is_some() {
                break;
            }
        }
        assert!(pieces > 1, "{name}");
        assert_eq!(run(files.make_folder("dir")), Ok(()));
        run(files.rest()).unwrap();
        clean(&ram, "");
    }
}

#[test]
fn a_format_that_stops_leaves_no_half() {
    for megabytes in [4, 40_000] {
        let mut image = Image::load(CARDS[1].1);
        image.count = megabytes * 2048;
        // Nearly all of it is zeros. What counts is the start and the end.
        let ram = Ram::new(image.clone());
        ram.fail_after(usize::MAX, Fault::Gone);
        run(Storage::new(ram.clone()).format("", 1, &mut |_| {})).unwrap();
        let all = ram.written();
        for writes in (0..5).chain(all - 60..=all) {
            let ram = Ram::new(image.clone());
            ram.fail_after(writes, Fault::Gone);
            _ = run(Storage::new(ram.clone()).format("", 1, &mut |_| {}));
            ram.heal();
            let after = run(Storage::new(ram.clone()).mount());
            // Before the first write it is what it was, and after the last one it is ready.
            assert_eq!(after.is_ok(), writes == 0 || writes == all, "{megabytes} MB, cut {writes}: {after:?}");
        }
    }
}
