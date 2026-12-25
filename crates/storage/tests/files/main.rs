//! What the storage promises, on cards that other systems made: dosfstools, exfatprogs and the FatFs of Momentum.

#![allow(clippy::unwrap_used, reason = "a test that cannot go on has failed")]

mod card;
mod look;

use std::ops::ControlFlow;

use card::{Image, Ram, run, run_for};
use look::{Look, View, look};
use oxiflipper_storage::{Error, Fault, Place, Storage, System};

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
    assert_eq!(look.lost, 0, "{when}: clusters that no file has");
    assert!(look.copies_match, "{when}: the copies of the table differ");
    look
}

/// Where two cards differ, without the bytes.
fn apart(one: &View, other: &View) -> String {
    let length = |view: &View, path: &str| view.get(path).map(|bytes| bytes.as_ref().map(Vec::len));
    let paths: std::collections::BTreeSet<_> = one.keys().chain(other.keys()).collect();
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
                files.write(&mut file, size, &text(20, 9000)).await.map(|count| assert_eq!(count, 9000))
            }
            Self::AppendAfterGap => {
                let mut file = files.open("nothing").await?;
                files.write(&mut file, 5000, &text(21, 600)).await.map(|count| assert_eq!(count, 600))
            }
            Self::Overwrite => {
                let mut file = files.open("keep.txt").await?;
                files.write(&mut file, 1000, &text(22, 600)).await.map(|count| assert_eq!(count, 24))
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
                run_for(polls * 7 % 23, files.rest());
                let result = run(files.stat("keep.txt"));
                assert!(result.is_ok(), "{name} {change:?} after {polls}: {result:?}");
                run(files.rest()).unwrap();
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
                let (ram, mut files) = mounted_after_a_drop(ram.image(), writes * 5 % 31);
                run(files.rest()).unwrap();
                let look = look(&ram.image()).unwrap_or_else(|error| panic!("{name} {change:?} cut {writes}: {error}"));
                let fits = look.view == after || look.view == before;
                assert!(fits, "{name} {change:?} cut {writes}: {}", apart(&look.view, &before));
            }
        }
    }
}

/// Between the cut and the next mount, the card can go through another device. What that one did counts, and a change
/// that no longer fits is not completed.
#[test]
fn a_change_from_before_does_not_undo_what_came_after() {
    let mut waited = 0;
    for (name, image) in cards() {
        for writes in 0.. {
            let (ram, mut files) = mounted(image.clone());
            ram.fail_after(writes, Fault::Gone);
            if run(files.rename("keep.txt", "dir/keep.txt")).is_ok() {
                break;
            }
            let mut cut = ram.image();
            let Some(note) = cut.blocks.iter().find(|(_, block)| block.starts_with(b"OXI1")).map(|(&at, _)| at) else {
                continue;
            };
            waited += 1;
            let plan = cut.blocks.remove(&note).unwrap();
            let (ram, mut files) = mounted(cut);
            run(files.rename("last.txt", "first.txt")).unwrap();
            run(files.make_folder("dir/two")).unwrap();
            run(files.rest()).unwrap();
            let expected = seen(&mut files);
            let mut later = ram.image();
            later.blocks.insert(note, plan);
            let (_, mut files) = mounted(later);
            assert_eq!(apart(&seen(&mut files), &expected), "", "{name}, cut {writes}");
        }
    }
    assert!(waited > 0);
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
                match run(change.make(&mut files)) {
                    Ok(()) => break,
                    Err(error) => assert_eq!(error, Error::Damaged, "{name} {change:?} at {writes}"),
                }
                // What can still be read is read.
                assert_eq!(run(files.stat("dir")).map(|info| info.is_folder), Ok(true), "{name} {change:?}");
                ram.heal();
                run(files.rest()).unwrap();
                let look = clean(&ram, &format!("{name} {change:?} at {writes}"));
                assert!(look.view == after || look.view == before, "{name} {change:?} at {writes}");
            }
        }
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
