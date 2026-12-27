//! What takes long goes in pieces, and the card is somebody else's in between.

use std::ops::AsyncFnMut;

use oxiflipper_storage::{Error, Fault, Storage};

use crate::{
    Files, REMOTE,
    card::{Image, Ram, run, run_for},
    clean, look, save, text,
};

const KB: u64 = 1024;
const MB: u64 = 1024 * KB;

/// How long a call may keep the card, in the microseconds of the model. To put 8 KB more in a file takes 10 ms of them.
const LONGEST: u64 = 20_000;

/// An empty card of this size, with one file of somebody else.
fn empty(megabytes: u32) -> (Ram, Files) {
    let ram = Ram::new(Image::empty(megabytes * 2048));
    let mut files = Storage::new(ram.clone());
    run(files.format("", 1, &mut |_| {})).unwrap();
    run(save(&mut files, "other.txt", b"")).unwrap();
    (ram, files)
}

/// Calls again until all of it is done, as whoever lends the card does. Somebody else adds a letter to a file and reads it
/// in between. It gives the longest that one call kept the card, and how many there were.
fn in_turns<T>(
    ram: &Ram,
    files: &mut Files,
    mut call: impl AsyncFnMut(&mut Files) -> Result<T, Error>,
) -> (T, u64, u64) {
    let (mut longest, mut calls) = (0, 0);
    files.in_pieces(true);
    loop {
        let (result, micros) = ram.time(|| run(call(files)));
        (longest, calls) = (longest.max(micros), calls + 1);
        match result {
            Err(Error::Unfinished) => add_a_letter(files),
            result => {
                files.in_pieces(false);
                return (result.unwrap(), longest, calls);
            }
        }
    }
}

fn add_a_letter(files: &mut Files) {
    files.in_pieces(true);
    let (mut file, mut letter) = (run(files.open("other.txt")).unwrap(), [0]);
    let size = file.size();
    match run(files.write(&mut file, size, b"x")) {
        // It waits for the same clusters.
        Err(Error::Unfinished) => {}
        count => {
            assert_eq!(count, Ok(1));
            assert_eq!(run(files.read(&mut file, size, &mut letter)), Ok(1));
            assert_eq!(letter, *b"x");
        }
    }
}

/// Files that have clusters in many places, because they grew together.
fn grow_together(files: &mut Files, names: [&str; 2], size: u64) {
    let mut both = names.map(|name| run(files.create(name)).unwrap());
    while both.iter().any(|file| file.size() < size) {
        for file in &mut both {
            run(files.lengthen(file, size)).unwrap();
        }
    }
}

/// Every call that could be long, with what it kept the card for in one piece, and in pieces.
#[test]
fn no_call_keeps_the_card_for_long() {
    println!("in microseconds: at once, the longest of the pieces, and how many of them");
    let tell = |name: &str, before: u64, (_, longest, calls): ((), u64, u64)| {
        println!("{name:50} {before:>12} {longest:>8} {calls:>6}");
        assert!(longest <= LONGEST, "{name} keeps the card for {longest} us");
    };
    for (name, megabytes, size) in [("FAT32", 8_000, 64 * MB), ("exFAT", 64_000, 8 * KB * MB)] {
        // The same on a copy of the card, in one piece.
        let at_once = |ram: &Ram, call: &mut dyn FnMut(&mut Files)| {
            let copy = Ram::new(ram.image());
            let mut files = Storage::new(copy.clone());
            run(files.mount()).unwrap();
            copy.time(|| call(&mut files)).1
        };
        let (ram, mut files) = empty(megabytes);
        let bytes = [7; 8 * KB as usize];
        let mut other = run(files.open("other.txt")).unwrap();
        let (_, eight) = ram.time(|| run(files.write(&mut other, 0, &bytes)).unwrap());
        println!("{name}: 8 KB more in a file {eight:>30}");

        let before = at_once(&ram, &mut |files| run(files.make_folder("dir")).unwrap());
        tell("a folder", before, in_turns(&ram, &mut files, async |files| files.make_folder("dir").await));

        // As it was: a new file is saved with as many zeros.
        let before = at_once(&ram, &mut |files| {
            run(async {
                let mut save = files.save("zeros").await.unwrap();
                for _ in 0..16 * MB / KB {
                    save.write(&[0; KB as usize]).await.unwrap();
                }
                save.finish().await.unwrap();
            });
        });
        let mut file = run(files.create("image")).unwrap();
        let (mut longest, mut calls) = (0, 0);
        while file.size() < 16 * MB {
            files.in_pieces(true);
            let (result, micros) = ram.time(|| run(files.lengthen(&mut file, 16 * MB)));
            assert!(matches!(result, Ok(_) | Err(Error::Unfinished)), "{result:?}");
            (longest, calls) = (longest.max(micros), calls + 1);
        }
        files.in_pieces(false);
        tell("a file of 16 MB", before, ((), longest, calls));

        let far = 32 * MB;
        let write = async |files: &mut Files| {
            let mut file = files.open("image").await?;
            files.write(&mut file, far, b"end").await.map(drop)
        };
        let before = at_once(&ram, &mut |files| run(write(files)).unwrap());
        tell("a write 32 MB behind the last one", before, in_turns(&ram, &mut files, write));

        grow_together(&mut files, ["one", "two"], size);
        let read = |files: &mut Files, in_turn: bool| {
            let mut file = run(files.open("one")).unwrap();
            let mut read = async |files: &mut Files| {
                assert_eq!(files.read(&mut file, size - 1, &mut [1]).await?, 1);
                Ok(())
            };
            if in_turn { in_turns(&ram, files, read) } else { (run(read(files)).unwrap(), 0, 0) }
        };
        let before = at_once(&ram, &mut |files| _ = read(files, false));
        tell("the last byte of a large file", before, read(&mut files, true));

        let before = at_once(&ram, &mut |files| run(files.delete("one")).unwrap());
        let free = run(files.space()).unwrap().free;
        let (_, longest, calls) = in_turns(&ram, &mut files, async |files| files.delete("one").await);
        let (_, others, more) = in_turns(&ram, &mut files, async |files| {
            files.tidy().await?;
            if files.has_more() { Err(Error::Unfinished) } else { Ok(()) }
        });
        tell("a large file is deleted", before, ((), longest.max(others), calls + more));
        assert_eq!(run(files.space()).unwrap().free, free + size, "{name}");

        // The power went, so what the card says of its free clusters is not true any more.
        run(files.create("last")).unwrap();
        let ram = Ram::new(ram.image());
        let mut files = Storage::new(ram.clone());
        run(files.mount()).unwrap();
        let before = at_once(&ram, &mut |files| _ = run(files.space()).unwrap());
        let (space, longest, calls) = in_turns(&ram, &mut files, async |files| files.space().await);
        tell("how much is free", before, ((), longest, calls));
        assert_eq!(space, run(files.space()).unwrap());
        assert!(space.free > free + size - MB, "{name}");

        let before = at_once(&ram, &mut |files| _ = run(files.format("", 1, &mut |_| {})).unwrap());
        files.in_pieces(true);
        let mut format = run(files.start_format("", 1)).unwrap();
        let (mut longest, mut calls, mut is_over) = (0, 0, false);
        while !is_over {
            let (result, micros) = ram.time(|| run(files.go_on_formatting(&mut format)).unwrap());
            is_over = result.1.is_some();
            (longest, calls) = (longest.max(micros), calls + 1);
        }
        tell("the card is formatted", before, ((), longest, calls));
        clean(&ram, name);
    }
}

/// On exFAT the clusters of a file in a row are not in the table, until one comes that is elsewhere.
#[test]
fn a_large_file_in_a_row_gets_its_links_in_pieces() {
    let (ram, mut files) = empty(64_000);
    let size = 4 * KB * MB;
    let mut file = run(files.create("one")).unwrap();
    while file.size() < size {
        run(files.lengthen(&mut file, size)).unwrap();
    }
    run(save(&mut files, "wall", b"in the way")).unwrap();
    let free = run(files.space()).unwrap();
    let (now, longest, calls) = in_turns(&ram, &mut files, async |files| files.lengthen(&mut file, size + 1).await);
    assert_eq!(now, size + 1);
    assert!(calls > 10 && longest <= LONGEST, "{longest} us, {calls} calls");
    // One is the byte of the file, and one the letters of the other.
    assert_eq!(run(files.space()).unwrap().free, free.free - 2 * 128 * KB);
    let mut last = [1];
    assert_eq!(run(files.read(&mut file, size, &mut last)), Ok(1));
    assert_eq!(last, [0]);
    run(files.delete("one")).unwrap();
    assert_eq!(run(files.space()).unwrap().free, free.free + size - 128 * KB);
}

/// A full card says so, and one that only has room at its other end gives it.
#[test]
fn room_is_found_in_pieces() {
    let (ram, mut files) = empty(8_000);
    run(files.make_folder("dir")).unwrap();
    run(files.rest()).unwrap();
    let mut image = ram.image();
    let boot = image.get(8192);
    let at = |n: usize| u32::from_le_bytes(boot[n..n + 4].try_into().unwrap());
    let (table, length) = (8192 + u32::from(u16::from_le_bytes([boot[14], boot[15]])), at(36));
    let heap = table + 2 * length;
    let last = ((8192 + at(32) - heap) >> 6) + 1;
    let mut fill = |from: u32| {
        for cluster in from..=last {
            for table in [table, table + length] {
                let block = image.blocks.entry(table + cluster / 128).or_insert([0; 512]);
                block[cluster as usize % 128 * 4..][..4].copy_from_slice(&0x0fff_ffffu32.to_le_bytes());
            }
        }
        // It does not know how many are free, nor where.
        image.blocks.get_mut(&8193).unwrap()[488..496].fill(0xff);
        image.clone()
    };
    let full = fill(5);
    let search = |image: Image| {
        let ram = Ram::new(image);
        let mut files = Storage::new(ram.clone());
        run(files.mount()).unwrap();
        files.in_pieces(true);
        let (mut longest, mut calls) = (0, 0);
        loop {
            let (result, micros) = ram.time(|| run(files.make_folder("dir/new")));
            (longest, calls) = (longest.max(micros), calls + 1);
            if result != Err(Error::Unfinished) {
                assert!(calls > 20 && longest <= LONGEST, "{longest} us, {calls} calls");
                return result;
            }
        }
    };
    assert_eq!(search(full.clone()), Err(Error::Full));
    let mut nearly = full;
    for table in [table, table + length] {
        nearly.blocks.get_mut(&(table + (last - 1) / 128)).unwrap()[(last - 1) as usize % 128 * 4..][..4].fill(0);
    }
    assert_eq!(search(nearly), Ok(()));
}

const STEPS: [&str; 5] = ["folder", "lengthen", "far", "delete", "replace"];

async fn step(files: &mut Files, name: &str) -> Result<(), Error> {
    match name {
        "folder" => files.make_folder("new").await,
        "lengthen" => {
            let mut file = files.open("small").await?;
            while file.size() < 300 * KB {
                files.lengthen(&mut file, 300 * KB).await?;
            }
            Ok(())
        }
        "far" => {
            let mut file = files.open("small").await?;
            files.write(&mut file, 200 * KB, b"far").await.map(drop)
        }
        "delete" => files.delete("one").await,
        _ => files.replace("two", "one").await,
    }
}

/// Stops the pieces at any point, once because nobody waits for them any more, and once because the card is pulled out.
#[test]
fn pieces_can_stop_anywhere() {
    for (name, megabytes) in [("FAT32", 8_000), ("exFAT", 64_000)] {
        let (ram, mut files) = empty(megabytes);
        run(save(&mut files, "small", &text(1, 700))).unwrap();
        run(save(&mut files, REMOTE, &text(2, 700))).unwrap();
        grow_together(&mut files, ["one", "two"], 300 * KB);
        let mut two = run(files.open("two")).unwrap();
        run(files.write(&mut two, 0, b"two")).unwrap();
        run(files.rest()).unwrap();
        let (card, before) = (ram.image(), clean(&ram, name).view);
        for step_name in STEPS {
            let mut at = 1;
            loop {
                let ram = Ram::new(card.clone());
                let mut files = Storage::new(ram.clone());
                run(files.mount()).unwrap();
                files.in_pieces(true);
                let mut is_over = false;
                if at % 2 == 0 {
                    ram.fail_after(at, Fault::Gone);
                }
                let whole = run_for(if at % 2 == 0 { usize::MAX } else { at * 2 }, async {
                    loop {
                        match step(&mut files, step_name).await {
                            Err(Error::Unfinished) => {}
                            result => return result,
                        }
                    }
                });
                ram.heal();
                match whole {
                    Some(Ok(())) => is_over = true,
                    Some(Err(error)) => {
                        assert_eq!(error, Error::Gone);
                        run(files.mount()).unwrap();
                    }
                    None => {}
                }
                run(files.unmount()).unwrap();
                let when = format!("{name} {step_name} at {at}");
                let look = look::look(&ram.image()).unwrap_or_else(|error| panic!("{when}: {error}"));
                assert!(at % 2 == 0 || look.copies_match, "{when}");
                assert!(at % 2 == 0 || look.lost.is_empty(), "{when}: clusters that no file has");
                for (path, bytes) in &before {
                    let now = look.view.get(path);
                    match path.as_str() {
                        // It has what it had, and zeros after it.
                        "/small" => {
                            let (now, was) = (now.unwrap().as_ref().unwrap(), bytes.as_ref().unwrap());
                            assert!(now.starts_with(was), "{when}");
                            assert!(now[was.len()..].iter().all(|byte| b"far\0".contains(byte)), "{when}");
                            assert!(
                                !is_over
                                    || step_name == "folder"
                                    || now.len() > was.len()
                                    || STEPS[3..].contains(&step_name)
                            );
                        }
                        "/one" if step_name == "delete" => assert!(now.is_none_or(|now| now == bytes), "{when}"),
                        "/one" | "/two" if step_name == "replace" => {
                            let there = ["/one", "/two"].map(|path| look.view.get(path));
                            let was = ["/one", "/two"].map(|path| before.get(path));
                            assert!(there == was || there == [was[1], None], "{when}");
                        }
                        _ => assert!(now == Some(bytes), "{when}: {path}"),
                    }
                }
                if is_over {
                    break;
                }
                at += 1;
            }
            assert!(at > 2, "{name} {step_name}");
        }
    }
}
