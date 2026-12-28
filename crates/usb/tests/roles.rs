// SPDX-License-Identifier: GPL-3.0-only

#![allow(clippy::unwrap_used, reason = "a test that cannot go on has failed")]

use std::{cell::Cell, collections::BTreeMap, fs, future::poll_fn, path::Path, pin::pin};

use embassy_futures::{
    join::join,
    poll_once,
    select::{Either, select},
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_ccid::Atr;
use oxiflipper_hid::{Buttons, DiskIdentity, Key, Keyboard as Keys, Lamps, Mouse, Name, Report, UsbIdentity, usb};
use oxiflipper_usb::{
    CardReader, CardRooms, Cards, Commands, Device, Disk, GAP, Gone, Keyboard, LineCoding, LoginDesk, ParityType,
    READER, Room, SecurityKey, Serial, StopBits, Unsent,
};

mod computer;
mod image;

use computer::{Cable, Driver, Refused, run};

const NAME: Option<&str> = Some("usbmom-1");

/// The device goes on for as long as the rest takes.
async fn with<R>(device: &mut Device<'_, Driver>, work: impl Future<Output = R>) -> R {
    match select(device.run(), work).await {
        Either::First(never) => never,
        Either::Second(result) => result,
    }
}

fn upstream(name: &str) -> BTreeMap<String, Vec<u8>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/upstream").join(name).with_extension("txt");
    let text = fs::read_to_string(path).unwrap();
    let lines = text.lines().map(|line| {
        let (name, hex) = line.split_once(": ").unwrap();
        let (pairs, _) = hex.as_bytes().as_chunks::<2>();
        let byte = |pair: &[u8; 2]| u8::from_str_radix(str::from_utf8(pair).unwrap(), 16).unwrap();
        (name.to_owned(), pairs.iter().map(byte).collect())
    });
    lines.collect()
}

/// The two ways in which the keyboard is on purpose another one: it can wake the computer, and its map has all keys.
fn upstream_keyboard(name: &str) -> BTreeMap<String, Vec<u8>> {
    let mut found = upstream(name);
    let configuration = found.get_mut("configuration").unwrap();
    assert_eq!((configuration[7], configuration[25]), (0xC0, 138));
    (configuration[7], configuration[25]) = (0xE0, 139);
    found.insert("report map".to_owned(), usb::REPORT_MAP.to_vec());
    found
}

#[test]
fn a_computer_reads_what_it_reads_from_momentum() {
    run(async {
        let cable = Cable::default();
        let mut room = Room::default();
        let (mut device, [_port]) = Serial::start(Driver(cable.clone()), &mut room, NAME);
        with(&mut device, cable.set_up()).await;
        assert_eq!(with(&mut device, cable.describe()).await, upstream("serial"));
    });
    run(async {
        let cable = Cable::default();
        let mut room = Room::default();
        let (mut device, [_line, _bridge]) = Serial::start(Driver(cable.clone()), &mut room, NAME);
        with(&mut device, cable.set_up()).await;
        assert_eq!(with(&mut device, cable.describe()).await, upstream("serial-twice"));
    });
    let (manufacturer, name) = (Name::new("Made By"), Name::new("A Keyboard"));
    let named = UsbIdentity { vendor: 0x1234, product: 0x5678, manufacturer, name };
    for (identity, file) in [(UsbIdentity::default(), "keyboard"), (named, "keyboard-named")] {
        run(async {
            let cable = Cable::default();
            let mut room = Room::default();
            let (mut device, _keyboard) = Keyboard::start(Driver(cable.clone()), &mut room, &identity);
            with(&mut device, cable.set_up()).await;
            assert_eq!(with(&mut device, cable.describe()).await, upstream_keyboard(file));
        });
    }
    run(async {
        let cable = Cable::default();
        let mut room = Room::default();
        let (mut device, _key) = SecurityKey::start(Driver(cable.clone()), &mut room);
        with(&mut device, cable.set_up()).await;
        assert_eq!(with(&mut device, cable.describe()).await, upstream("security-key"));
    });
    run(async {
        let cable = Cable::default();
        let mut room = Room::default();
        let mut identity = DiskIdentity::default();
        identity.usb.name = Name::new("usbmom-1");
        let (mut device, _disk) = Disk::start(Driver(cable.clone()), &mut room, &identity, &Name::new("small"));
        with(&mut device, cable.set_up()).await;
        assert_eq!(with(&mut device, cable.describe()).await, upstream("disk"));
    });
    run(async {
        let cable = Cable::default();
        let mut room = Room::default();
        let cards = cards(Commands::Short);
        let (mut device, _reader) = CardReader::start(Driver(cable.clone()), &mut room, &READER, &cards);
        with(&mut device, cable.set_up()).await;
        // On purpose: nobody named it, it has no serial number, it gives 5 V, and it has an endpoint for its news.
        let mut wanted = upstream("card-reader");
        wanted.get_mut("device").unwrap()[14..17].fill(0);
        let configuration = wanted.get_mut("configuration").unwrap();
        assert_eq!((configuration[2], configuration[13], configuration[23]), (86, 2, 0));
        (configuration[2], configuration[13], configuration[23]) = (93, 3, 1);
        configuration.extend([7, 5, 0x83, 3, 8, 0, 16]);
        wanted.insert("languages".to_owned(), vec![4, 3, 9, 4]);
        assert_eq!(with(&mut device, cable.describe()).await, wanted);
    });
}

/// Two images are two disks also when only the ends of their names differ.
#[test]
fn a_computer_reads_the_longest_name_whole() {
    let descriptor = |name: &str| {
        let letters = name.encode_utf16().flat_map(u16::to_le_bytes);
        [2 + 2 * name.len() as u8, 3].into_iter().chain(letters).collect::<Vec<_>>()
    };
    let (image, name) = (format!("{:x>126}", 1), format!("{:x>31}", 1));
    run(async {
        let cable = Cable::default();
        let mut room = Room::default();
        let (identity, number) = (DiskIdentity::default(), Name::new(&image));
        let (mut device, _disk) = Disk::start(Driver(cable.clone()), &mut room, &identity, &number);
        with(&mut device, cable.set_up()).await;
        assert_eq!(with(&mut device, cable.describe()).await["serial"], descriptor(&image));
    });
    let identity = UsbIdentity { name: Name::new(&name), ..UsbIdentity::default() };
    run(async {
        let cable = Cable::default();
        let mut room = Room::default();
        let (mut device, _keyboard) = Keyboard::start(Driver(cable.clone()), &mut room, &identity);
        with(&mut device, cable.set_up()).await;
        assert_eq!(with(&mut device, cable.describe()).await["product"], descriptor(&name));
    });
}

#[test]
fn a_port_moves_bytes_both_ways() {
    run(async {
        let cable = Cable::default();
        let mut room = Room::default();
        let (mut device, [mut line, mut bridge]) = Serial::start(Driver(cable.clone()), &mut room, NAME);
        with(&mut device, async {
            let mut buffer = [0; 64];
            assert_eq!(line.reader.read(&mut buffer).await, Err(Gone), "nobody has set it up");
            cable.set_up().await;

            cable.write(0x01, b"").await;
            cable.write(0x01, b"help\r").await;
            cable.write(0x04, b"AT").await;
            assert_eq!(line.reader.read(&mut buffer).await, Ok(5));
            assert_eq!(&buffer[..5], b"help\r");
            assert_eq!(bridge.reader.read(&mut buffer).await, Ok(2));

            // A computer waits for more after a full packet, so an empty one says that this was all.
            let (sent, packets) = join(line.writer.write(&[7; 128]), async {
                [cable.read(0x82).await, cable.read(0x82).await, cable.read(0x82).await].map(|packet| packet.len())
            })
            .await;
            assert_eq!((sent, packets), (Ok(()), [64, 64, 0]));
            assert_eq!(bridge.writer.write(b"O").await, Ok(()));
            assert_eq!(bridge.writer.write(b"K").await, Ok(()));
            {
                let mut settle = pin!(bridge.writer.settle());
                for letter in [b"O", b"K"] {
                    assert!(poll_once(settle.as_mut()).is_pending());
                    assert_eq!(cable.read(0x85).await, letter);
                }
                assert_eq!(settle.await, Ok(()));
            }

            // One that is dropped while it waits takes nothing with it.
            assert!(poll_once(line.reader.read(&mut buffer)).is_pending());
            cable.write(0x01, b"still here").await;
            assert_eq!(line.reader.read(&mut buffer).await, Ok(10));

            // The cable goes out while a job waits to read, and while one waits for a place.
            let (read, ()) = join(line.reader.read(&mut buffer), async { cable.sleep() }).await;
            assert_eq!(read, Err(Gone));
            assert_eq!(line.writer.write(&[7; 1000]).await, Err(Gone));
        })
        .await;
    });
}

#[test]
fn a_port_knows_who_listens_and_what_they_want() {
    run(async {
        let cable = Cable::default();
        let mut room = Room::default();
        let (mut device, [line, bridge]) = Serial::start(Driver(cable.clone()), &mut room, NAME);
        with(&mut device, async {
            cable.set_up().await;
            let signal = async |port: u16, bits| cable.tell(0x21, 0x22, bits, port * 2, &[]).await.unwrap();

            let before = bridge.signals.wanted();
            assert_eq!(before.coding.to_bytes(), [0x00, 0xC2, 0x01, 0x00, 0, 0, 8]);
            let coding = LineCoding::new(9600, StopBits::Two, ParityType::Even, 7);
            cable.tell(0x21, 0x20, 0, 2, &coding.to_bytes()).await.unwrap();
            assert_eq!(cable.ask(0xA1, 0x21, 0, 2, 7).await, Ok(coding.to_bytes().to_vec()));
            assert_eq!(bridge.signals.other_than(before).await.coding, coding);
            assert_eq!(line.signals.wanted(), before, "the other port has its own");
            assert_eq!(cable.tell(0x21, 0x23, 0xFFFF, 0, &[]).await, Err(Refused), "a break");
            assert_eq!(cable.tell(0x21, 0x22, 1, 4, &[]).await, Err(Refused), "there is no third port");

            assert!(!line.signals.is_open());
            signal(0, 3).await;
            let visit = line.signals.opened().await;
            assert!(line.signals.wanted().asks_to_send);
            assert!(!bridge.signals.is_open());
            signal(0, 1).await;
            assert!(poll_once(visit.closed()).is_pending(), "only the other signal changed");

            // One program leaves and another comes before anybody looks.
            signal(0, 0).await;
            signal(0, 1).await;
            visit.closed().await;
            let visit = line.signals.opened().await;

            // The program is still there when the computer wakes up.
            cable.sleep();
            visit.closed().await;
            assert!(!line.signals.is_open());
            cable.wake();
            let visit = line.signals.opened().await;

            cable.reset();
            visit.closed().await;
            cable.set_up().await;
            assert!(!line.signals.is_open(), "the program has to open it again");
        })
        .await;
    });
}

#[test]
fn each_program_that_opens_the_port_has_a_session() {
    run(async {
        let cable = Cable::default();
        let mut room = Room::default();
        let (mut device, [mut port]) = Serial::start(Driver(cable.clone()), &mut room, NAME);
        let sessions = Cell::new(0);
        let count_until_told = async |port: &mut Serial<'_, Driver>| {
            sessions.update(|sessions| sessions + 1);
            assert!(port.reader.read(&mut [0; 64]).await.is_ok());
        };
        let program = async {
            cable.set_up().await;
            let open = async |is_open| {
                cable.tell(0x21, 0x22, u16::from(is_open), 0, &[]).await.unwrap();
                Timer::after_millis(1).await;
                sessions.get()
            };
            assert_eq!(sessions.get(), 0, "nobody opened it yet");
            assert_eq!(open(true).await, 1);
            cable.write(0x01, b"go").await;
            assert_eq!(open(true).await, 1, "its session ended, and it is still the same program");
            assert_eq!((open(false).await, open(true).await), (1, 2));
            assert_eq!((open(false).await, open(true).await), (2, 3), "the session before was in the middle");
        };
        with(&mut device, select(port.serve(count_until_told), program)).await;
    });
}

fn press(key: Key) -> Report {
    let mut keys = Keys::default();
    assert!(keys.keys.press(key));
    Report::Keyboard(keys)
}

#[test]
fn a_keyboard_loses_nothing_with_a_slow_computer() {
    let (a, b) = (Key::A, Key::new(5).unwrap());
    run(async {
        let cable = Cable::default();
        let (mut room, identity) = (Room::default(), UsbIdentity::default());
        let (mut device, mut keyboard) = Keyboard::start(Driver(cable.clone()), &mut room, &identity);
        with(&mut device, async {
            assert_eq!(keyboard.send(press(a)).await, Err(Unsent::Gone));
            cable.set_up().await;

            let reports = [press(a), Report::Keyboard(Keys::default()), press(b), Report::Keyboard(Keys::default())];
            let sends = async {
                for report in reports {
                    keyboard.send(report).await.unwrap();
                }
                keyboard.settle().await.unwrap();
                // Now it could go away, and all four were read.
            };
            let reads = async {
                let mut keys = Vec::new();
                for _ in 0..reports.len() {
                    Timer::after_millis(300).await;
                    keys.push(cable.read(0x81).await[3]);
                }
                keys
            };
            let ((), keys) = join(sends, reads).await;
            assert_eq!(keys, [4, 0, 5, 0]);
        })
        .await;
    });
}

#[test]
fn a_keyboard_answers_a_setup_screen_and_a_system() {
    run(async {
        let cable = Cable::default();
        let (mut room, identity) = (Room::default(), UsbIdentity::default());
        let (mut device, mut keyboard) = Keyboard::start(Driver(cable.clone()), &mut room, &identity);
        with(&mut device, async {
            cable.set_up().await;
            // The setup screen: only keys, and without a number.
            cable.tell(0x21, 0x0B, 0, 0, &[]).await.unwrap();
            cable.tell(0x21, 0x0A, 0, 0, &[]).await.unwrap();
            assert_eq!(cable.ask(0xA1, 0x03, 0, 0, 1).await, Ok(vec![0]));
            assert_eq!(keyboard.send(Report::Mouse(Mouse::default())).await, Err(Unsent::OnlyKeys));
            keyboard.send(press(Key::A)).await.unwrap();
            assert_eq!(cable.read(0x81).await, [0, 0, 4, 0, 0, 0, 0, 0]);
            assert_eq!(cable.ask(0xA1, 0x01, 0x0100, 0, 8).await, Ok(vec![0, 0, 4, 0, 0, 0, 0, 0]));
            // That all of them are off is news too, when it is the first thing that it says.
            cable.tell(0x21, 0x09, 0x0200, 0, &[0]).await.unwrap();
            assert_eq!(keyboard.lamps_other_than(None).await, Lamps::default());
            cable.tell(0x21, 0x09, 0x0200, 0, &[0b001]).await.unwrap();
            assert!(keyboard.lamps().is_some_and(|lamps| lamps.num_lock));

            // The system that starts reads the map, and uses what is in it.
            cable.descriptor(0x22, 0, 0).await.unwrap();
            assert_eq!(cable.ask(0xA1, 0x03, 0, 0, 1).await, Ok(vec![1]));
            let mouse = Mouse { buttons: Buttons::RIGHT, x: 5, ..Mouse::default() };
            keyboard.send(Report::Mouse(mouse)).await.unwrap();
            assert_eq!(cable.read(0x81).await, [2, 2, 5, 0, 0]);
            assert_eq!(cable.ask(0xA1, 0x01, 0x0101, 0, 64).await, Ok(vec![1, 0, 0, 4, 0, 0, 0, 0, 0]));
            assert_eq!(cable.ask(0xA1, 0x01, 0x0102, 0, 64).await, Ok(vec![2, 2, 0, 0, 0]));
            assert_eq!(cable.ask(0xA1, 0x01, 0x0103, 0, 64).await, Ok(vec![3, 0, 0, 0, 0]));
            assert_eq!(cable.ask(0xA1, 0x01, 0x0104, 0, 64).await, Err(Refused));

            let before = keyboard.lamps();
            let caps = async { cable.tell(0x21, 0x09, 0x0201, 0, &[1, 0b010]).await };
            let (lamps, _) = join(keyboard.lamps_other_than(before), caps).await;
            assert_eq!(lamps, Lamps { num_lock: false, caps_lock: true, scroll_lock: false });
        })
        .await;
    });
}

#[test]
fn a_keyboard_wakes_a_computer_that_lets_it() {
    run(async {
        let cable = Cable::default();
        let (mut room, identity) = (Room::default(), UsbIdentity::default());
        let (mut device, mut keyboard) = Keyboard::start(Driver(cable.clone()), &mut room, &identity);
        with(&mut device, async {
            let nothing = Report::Keyboard(Keys::default());
            cable.set_up().await;
            cable.sleep();
            keyboard.line().gone().await;
            assert_eq!(keyboard.wake().await, Err(Gone), "the computer did not say that it may");
            cable.wake();
            keyboard.line().here().await;

            cable.tell(0x00, 3, 1, 0, &[]).await.unwrap();
            cable.sleep();
            keyboard.line().gone().await;
            assert_eq!(keyboard.send(nothing).await, Err(Unsent::Gone));
            // This time it wakes by itself, just after the key.
            let (woken, ()) = join(keyboard.wake(), async {
                Timer::after_millis(1).await;
                cable.wake();
            })
            .await;
            assert_eq!(woken, Ok(()));
            assert!(matches!(select(cable.asked_to_wake(), Timer::after_millis(20)).await, Either::Second(())));

            cable.sleep();
            keyboard.line().gone().await;
            assert_eq!(keyboard.wake().await, Ok(()));
            cable.asked_to_wake().await;
            cable.wake();
            assert_eq!(keyboard.send(nothing).await, Ok(()));
        })
        .await;
    });
}

#[test]
fn a_security_key_moves_whole_packets() {
    run(async {
        let cable = Cable::default();
        let mut room = Room::default();
        let (mut device, mut key) = SecurityKey::start(Driver(cable.clone()), &mut room);
        with(&mut device, async {
            cable.set_up().await;
            cable.tell(0x21, 0x0A, 0, 0, &[]).await.unwrap();
            let question = [9; 64];
            cable.write(0x01, &question).await;
            assert_eq!(key.read().await, Ok(question));
            key.write(&question).await.unwrap();
            assert_eq!(cable.read(0x81).await, question);
            let (read, ()) = join(key.read(), async { cable.sleep() }).await;
            assert_eq!(read, Err(Gone));
        })
        .await;
    });
}

/// A security key whose answers come from somebody else, for as long as the rest takes.
async fn with_desk<R>(cable: &Cable, desk: &LoginDesk, work: impl Future<Output = R>) -> R {
    let mut room = Room::default();
    let (mut device, key) = SecurityKey::start(Driver(cable.clone()), &mut room);
    let role = async {
        desk.play(key, |endpoint| cable.has_all(endpoint.into())).await;
        unreachable!("it plays until it is dropped")
    };
    match with(&mut device, select(role, work)).await {
        Either::First(never) => never,
        Either::Second(result) => result,
    }
}

async fn changes(desk: &LoginDesk, is_here: bool) {
    poll_fn(|context| desk.poll_change(context, is_here)).await;
}

async fn write(desk: &LoginDesk, packet: [u8; 64]) -> Result<(), Gone> {
    poll_fn(|context| desk.poll_write(context, &packet)).await
}

#[test]
fn an_answer_of_a_security_key_counts_when_the_computer_has_it() {
    run(async {
        let (cable, desk) = (Cable::default(), LoginDesk::new());
        with_desk(&cable, &desk, async {
            cable.set_up().await;
            changes(&desk, false).await;
            for number in 1..3 {
                cable.write(0x01, &[number; 64]).await;
            }
            for number in 1..3 {
                assert_eq!(poll_fn(|context| desk.poll_read(context)).await, [number; 64]);
            }
            let sent = async {
                write(&desk, [7; 64]).await?;
                write(&desk, [8; 64]).await?;
                poll_fn(|context| desk.poll_sent(context)).await
            };
            let mut sent = pin!(sent);
            assert!(
                matches!(select(sent.as_mut(), cable.read(0x81)).await, Either::Second(packet) if packet == [7; 64])
            );
            Timer::after_millis(100).await;
            assert!(poll_once(sent.as_mut()).is_pending(), "the computer does not have the last one");
            assert_eq!(join(sent, cable.read(0x81)).await, (Ok(()), vec![8; 64]));

            // The program that asked is gone, and the next one does not wait for it.
            write(&desk, [9; 64]).await.unwrap();
            assert_eq!(write(&desk, [10; 64]).await, Err(Gone));
            assert_eq!(cable.read(0x81).await, [9; 64]);
            write(&desk, [11; 64]).await.unwrap();
            assert_eq!(cable.read(0x81).await, [11; 64]);
        })
        .await;
    });
}

#[test]
fn a_security_key_never_mixes_two_computers() {
    run(async {
        let (cable, desk) = (Cable::default(), LoginDesk::new());
        with_desk(&cable, &desk, async {
            cable.set_up().await;
            changes(&desk, false).await;
            cable.write(0x01, &[1; 64]).await;
            // One leaves and another one is there before anybody looks.
            Timer::after_millis(10).await;
            cable.sleep();
            Timer::after_millis(10).await;
            cable.set_up().await;
            cable.write(0x01, &[2; 64]).await;
            Timer::after_millis(10).await;

            assert_eq!(write(&desk, [3; 64]).await, Err(Gone), "it would answer the one before");
            assert!(poll_once(pin!(poll_fn(|context| desk.poll_read(context)))).is_pending());
            changes(&desk, true).await;
            changes(&desk, false).await;
            assert_eq!(poll_fn(|context| desk.poll_read(context)).await, [2; 64]);
            assert!(poll_once(pin!(changes(&desk, true))).is_pending());
            write(&desk, [4; 64]).await.unwrap();
            assert_eq!(cable.read(0x81).await, [4; 64]);
        })
        .await;
        // The role is gone, and with it the computer.
        changes(&desk, true).await;
    });
}

fn cards(commands: Commands) -> Cards {
    Cards::new(commands, Box::leak(Box::<CardRooms>::default()))
}

/// Says each command again, and that it went well. One that starts with a 9 takes three seconds and a half.
async fn be_a_parrot(cards: &Cards) {
    loop {
        let mut command = vec![0; 261];
        let length = poll_fn(|cx| cards.poll_command(cx, &mut command)).await;
        command.truncate(length.min(256));
        if command[0] == 9 {
            Timer::after_millis(3500).await;
        }
        cards.answer(&[&command[..], &[0x90, 0]].concat());
    }
}

/// The messages are as in the specification of USB for smart cards, version 1.10, sections 6.1 and 6.2.
#[test]
fn a_card_reader_answers_whatever_it_is_asked() {
    run(async {
        let cable = Cable::default();
        let mut room = Room::default();
        let cards = cards(Commands::Short);
        let (mut device, mut reader) = CardReader::start(Driver(cable.clone()), &mut room, &READER, &cards);
        let tell = async |kind: u8, slot: u8, own: u8, data: &[u8]| {
            let mut message = vec![kind];
            message.extend((data.len() as u32).to_le_bytes());
            message.extend([slot, 7, own, 0, 0]);
            message.extend(data);
            for part in message.chunks(64) {
                cable.write(0x01, part).await;
            }
        };
        let hear = async || {
            let mut answer = cable.read(0x82).await;
            while answer.len().is_multiple_of(64) {
                answer.extend(cable.read(0x82).await);
            }
            assert_eq!((answer[1..5].to_vec(), answer[6]), (((answer.len() - 10) as u32).to_le_bytes().to_vec(), 7));
            (answer[0], answer[7], answer[8], answer[10..].to_vec())
        };
        let ask = async |kind: u8, slot: u8, own: u8, data: &[u8]| {
            tell(kind, slot, own, data).await;
            hear().await
        };
        let computer = async {
            cable.set_up().await;
            assert_eq!(cable.ask(0xA1, 0x02, 0, 0, 4).await, Ok(16_000_u32.to_le_bytes().to_vec()));
            assert_eq!(cable.ask(0xA1, 0x03, 0, 0, 4).await, Ok(307_200_u32.to_le_bytes().to_vec()));
            assert_eq!(ask(0x65, 0, 0, &[]).await, (0x81, 2, 0, vec![]), "nothing is there");
            assert_eq!(ask(0x62, 0, 0, &[]).await, (0x80, 0x42, 0xFE, vec![]));

            cards.insert(Atr::read(&[0x3B, 0x02, 0x14, 0x50]).unwrap());
            assert_eq!(cable.read(0x83).await, [0x50, 3]);
            assert_eq!(ask(0x65, 0, 0, &[]).await, (0x81, 0, 0, vec![]));
            assert_eq!(ask(0x62, 0, 0, &[]).await, (0x80, 0, 0, vec![0x3B, 0x02, 0x14, 0x50]));
            assert_eq!(ask(0x61, 0, 0, &[0x11, 0, 0, 10, 0]).await, (0x82, 0, 0, vec![0x11, 0, 0, 10, 0]));
            // The longest command, whose answer has no room for all of it, and one that ends with its packet.
            for length in [261, 54] {
                let mut command: Vec<_> = (0..length).map(|at| at as u8).collect();
                (command[4], command[length - 1]) = ((length - 6) as u8, 0);
                let (kind, has, why, answer) = ask(0x6F, 0, 0, &command).await;
                assert_eq!((kind, has, why), (0x80, 0, 0));
                assert_eq!(answer, [&command[..length.min(256)], &[0x90, 0]].concat());
            }

            assert_eq!(ask(0x61, 0, 1, &[0; 7]).await, (0x82, 0x40, 7, vec![]), "T=1");
            assert_eq!(ask(0x6F, 0, 0, &[0; 3000]).await, (0x80, 0x40, 1, vec![]), "too long");
            assert_eq!(ask(0x6F, 1, 0, &[0; 4]).await, (0x80, 0x42, 5, vec![]), "another slot");
            assert_eq!(ask(0x6B, 0, 0, &[1, 2]).await, (0x83, 0x40, 0, vec![]), "an unknown message");

            assert_eq!(ask(0x63, 0, 0, &[]).await, (0x81, 1, 0, vec![]));
            assert_eq!(ask(0x6F, 0, 0, &[0; 4]).await, (0x80, 0x41, 0xFE, vec![]), "it is off");
            cards.remove();
            assert_eq!(cable.read(0x83).await, [0x50, 2]);
            assert_eq!(ask(0x65, 0, 0, &[]).await, (0x81, 2, 0, vec![]));
        };
        with(&mut device, select(join(reader.serve(), be_a_parrot(&cards)), computer)).await;
    });
}

#[test]
fn a_card_that_is_slow_keeps_the_computer_waiting_until_it_is_stopped() {
    run(async {
        let cable = Cable::default();
        let mut room = Room::default();
        let cards = cards(Commands::Short);
        let (mut device, mut reader) = CardReader::start(Driver(cable.clone()), &mut room, &READER, &cards);
        let ask = async |kind: u8, data: &[u8]| {
            cable.write(0x01, &[&[kind, data.len() as u8, 0, 0, 0, 0, 7, 0, 0, 0], data].concat()).await;
        };
        const SLOW: [u8; 5] = [9, 1, 2, 3, 0];
        let computer = async {
            // It was put in before the cable was.
            cards.insert(Atr::SHORTEST);
            cable.set_up().await;
            assert_eq!(cable.read(0x83).await, [0x50, 3]);
            ask(0x6F, &SLOW).await;
            for _ in 0..3 {
                assert_eq!(cable.read(0x82).await, [0x80, 0, 0, 0, 0, 0, 7, 0x80, 1, 0], "it asks for more time");
            }
            assert_eq!(cable.read(0x82).await[10..], [9, 1, 2, 3, 0, 0x90, 0]);

            // Stopped by the request and the message, in either order.
            for is_told_first in [true, false] {
                ask(0x6F, &SLOW).await;
                Timer::after_millis(10).await;
                if is_told_first {
                    ask(0x72, &[]).await;
                    Timer::after_millis(10).await;
                }
                cable.tell(0x21, 0x01, 0x0700, 0, &[]).await.unwrap();
                if !is_told_first {
                    ask(0x72, &[]).await;
                }
                assert_eq!(cable.read(0x82).await, [0x81, 0, 0, 0, 0, 0, 7, 0, 0, 0]);
                // What the card says to the old command does not become the answer to the next one.
                ask(0x6F, &[1, 1, 1, 1, 0]).await;
                let mut answer = cable.read(0x82).await;
                while answer[7] == 0x80 {
                    answer = cable.read(0x82).await;
                }
                assert_eq!(answer[10..], [1, 1, 1, 1, 0, 0x90, 0]);
            }

            // The computer sleeps in the middle of a command, and starts from the beginning when it wakes.
            ask(0x6F, &SLOW).await;
            Timer::after_millis(10).await;
            cable.sleep();
            Timer::after_secs(5).await;
            cable.wake();
            assert_eq!(cable.read(0x83).await, [0x50, 3]);
            ask(0x65, &[]).await;
            assert_eq!(cable.read(0x82).await, [0x81, 0, 0, 0, 0, 0, 7, 0, 0, 0]);
            assert_eq!(cable.tell(0x21, 0x01, 0x0701, 0, &[]).await, Err(Refused), "there is no such slot");
        };
        with(&mut device, select(join(reader.serve(), be_a_parrot(&cards)), computer)).await;
    });
}

#[test]
fn a_computer_that_forgets_the_device_gets_it_again() {
    run(async {
        let cable = Cable::default();
        let mut room = Room::default();
        let (mut device, [_port]) = Serial::start(Driver(cable.clone()), &mut room, NAME);
        with(&mut device, async {
            cable.attached(true).await;
            let begin = Instant::now();
            cable.reset();
            cable.attached(false).await;
            let gone = Instant::now();
            assert!((Duration::from_secs(2)..Duration::from_secs(3)).contains(&(gone - begin)));
            cable.attached(true).await;
            assert!(gone.elapsed() >= GAP);

            // One that asks, and one that sleeps instead, are left alone.
            cable.set_up().await;
            assert!(matches!(select(cable.attached(false), Timer::after_secs(5)).await, Either::Second(())));
            cable.reset();
            cable.sleep();
            assert!(matches!(select(cable.attached(false), Timer::after_secs(5)).await, Either::Second(())));
        })
        .await;
    });
}
