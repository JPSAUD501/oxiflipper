// SPDX-License-Identifier: GPL-3.0-only

//! A file that is lent to the computer: from the one who lends it, over the cable, to the blocks of the file, and every
//! way in which that ends.

use std::{
    cell::{Cell, RefCell},
    pin::pin,
};

use embassy_futures::select::{Either, select};
use embassy_time::Timer;
use oxiflipper_hid::{DiskIdentity, Name, UsbIdentity};
use oxiflipper_ports::{
    Folder, Permit,
    disk::{End, Image, Lending, Passed, State},
};
use oxiflipper_storage::Error;
use oxiflipper_usb::{By, Device, Disk, DiskState, ENDS_WITHIN, ImageFile, Lender, Loans, Room, Users};

use crate::{
    NAME,
    computer::{Cable, run},
};

const FOLDER: Folder = Folder::new("apps_data/mass_storage");

struct Given;

impl Permit for Given {}

/// The card with the file, and the owner of the cable as `platform/cable.rs` is it.
struct Bench {
    cable: Cable,
    users: Users<()>,
    loans: Loans,
    file: RefCell<Vec<u8>>,
    is_read_only: bool,
    has_card: Cell<bool>,
    /// How long a write of the card takes, in milliseconds.
    takes: Cell<u64>,
}

impl Bench {
    /// Each block has its number.
    fn new(blocks: usize) -> Self {
        let bench = Self {
            cable: Cable::default(),
            users: Users::new(),
            loans: Loans::new(),
            file: RefCell::new((0..blocks * 512).map(|at| (at / 512) as u8).collect()),
            is_read_only: false,
            has_card: Cell::new(true),
            takes: Cell::new(0),
        };
        bench.users.plugged(true);
        bench
    }

    fn block(&self, number: usize) -> [u8; 512] {
        self.file.borrow()[number * 512..][..512].try_into().unwrap()
    }

    /// Runs the cable until the other work is done.
    async fn during(&self, work: impl Future<Output = ()>) {
        assert!(matches!(select(self.plays(), work).await, Either::Second(())));
    }

    async fn plays(&self) {
        loop {
            let part = self.users.next().await;
            let is_disk = part.role.is_some();
            let mut playing =
                pin!(async { if is_disk { self.be_the_disk().await } else { std::future::pending().await } });
            match select(self.users.recalled(), playing.as_mut()).await {
                Either::First(()) if self.users.look().plug.is_some() => {
                    select(playing, Timer::after(ENDS_WITHIN)).await;
                }
                Either::First(()) => {}
                Either::Second(()) => part.is_over(),
            }
        }
    }

    async fn be_the_disk(&self) {
        let Some(loan) = self.loans.take() else { return };
        assert_eq!(loan.path(), "apps_data/mass_storage/sticks/my.disk.img");
        let file = if self.has_card.get() { Ok(self) } else { Err(Error::Gone) };
        let Some(mut file) = loan.opened(file) else { return };
        let (identity, number) = loan.identity(NAME);
        let room = Room::new(&self.cable, DiskState::new(identity, number));
        let (mut device, mut disk, line) = (Device::new(&room), Disk::new(&room), room.line());
        let look = async {
            loop {
                line.here().await;
                self.users.seen(true);
                line.gone().await;
                self.users.seen(false);
            }
        };
        let mut buffer = [0; 2048];
        let (is_there, recalled) = (|| self.has_card.get(), pin!(self.users.recalled()));
        let served = loan.serve(&mut disk, &mut file, &is_there, &mut buffer, recalled);
        select(select(device.run(), look), served).await;
    }

    fn lender(&self) -> Lender<'_, ()> {
        Lender::new(&self.users, (), &self.loans)
    }
}

impl ImageFile for &Bench {
    fn size(&self) -> u64 {
        self.file.borrow().len() as u64
    }

    fn is_read_only(&self) -> bool {
        self.is_read_only
    }

    async fn read(&mut self, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        if !self.has_card.get() {
            return Err(Error::Gone);
        }
        into.copy_from_slice(&self.file.borrow()[at as usize..][..into.len()]);
        Ok(into.len())
    }

    async fn write(&mut self, at: u64, bytes: &[u8]) -> Result<(), Error> {
        Timer::after_millis(self.takes.get()).await;
        if !self.has_card.get() {
            return Err(Error::Gone);
        }
        self.file.borrow_mut()[at as usize..][..bytes.len()].copy_from_slice(bytes);
        Ok(())
    }
}

fn image(is_read_only: bool) -> Image<'static> {
    Image { path: FOLDER.path("sticks/my.disk.img").unwrap(), is_read_only, identity: None }
}

async fn until(lending: &mut Lending<'_>, is_so: impl Fn(State) -> bool) -> State {
    let mut known = None;
    loop {
        let state = lending.state(known).await;
        if is_so(state) {
            return state;
        }
        known = Some(state);
    }
}

async fn end(lending: &mut Lending<'_>) -> End {
    match until(lending, |state| matches!(state, State::Over(_))).await {
        State::Over(end) => end,
        state => panic!("{state:?}"),
    }
}

/// What a computer asks of a disk, for so many blocks from the first one on.
fn read(first: u8, blocks: u8) -> [u8; 10] {
    [0x28, 0, 0, 0, 0, first, 0, 0, blocks, 0]
}

fn write(first: u8, blocks: u8) -> [u8; 10] {
    [0x2A, 0, 0, 0, 0, first, 0, 0, blocks, 0]
}

const WENT_WELL: u8 = 0;
const FAILED: u8 = 1;

impl Cable {
    async fn ask_disk(&self, command: &[u8], sends: usize, wants: usize) {
        let mut packet = b"USBC\x01\x02\x03\x04".to_vec();
        packet.extend((sends.max(wants) as u32).to_le_bytes());
        packet.extend([if wants > 0 { 0x80 } else { 0 }, 0, command.len() as u8]);
        packet.extend(command);
        packet.resize(31, 0);
        self.write(0x01, &packet).await;
    }

    async fn went(&self) -> u8 {
        let status = self.read(0x82).await;
        assert_eq!(status[..8], *b"USBS\x01\x02\x03\x04");
        status[12]
    }

    /// One command to the disk, with what it sends or how much it wants, and what came back.
    async fn disk(&self, command: &[u8], data: &[u8], wants: usize) -> Vec<u8> {
        self.ask_disk(command, data.len(), wants).await;
        for part in data.chunks(64) {
            self.write(0x01, part).await;
        }
        let mut answer = Vec::new();
        while answer.len() < wants {
            answer.extend(self.read(0x82).await);
        }
        assert_eq!(self.went().await, WENT_WELL);
        answer
    }
}

#[test]
fn a_disk_is_the_file_until_it_is_ejected() {
    let bench = Bench::new(4);
    let (mut lender, cable) = (bench.lender(), &bench.cable);
    run(bench.during(async {
        let mut lending = Lending::begin(&mut lender, &Given, &image(false), false).unwrap();
        assert_eq!(lending.state(None).await, State::Waits);
        cable.set_up().await;
        assert_eq!(lending.state(Some(State::Waits)).await, State::Out(Passed::default()));
        let mut serial = vec![28, 3];
        serial.extend("my.disk".encode_utf16().flat_map(u16::to_le_bytes));
        serial[0] = serial.len() as u8;
        assert_eq!(cable.describe().await["serial"], serial);
        assert_eq!(cable.disk(&[0x12, 0, 0, 0, 36, 0], &[], 36).await[8..], *b"Flipper Mass Storage    0001");
        assert_eq!(cable.disk(&[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], &[], 8).await, [0, 0, 0, 3, 0, 0, 2, 0]);
        assert_eq!(cable.disk(&read(1, 2), &[], 1024).await, [[1; 512], [2; 512]].concat());
        cable.disk(&write(3, 1), &[9; 512], 0).await;
        assert_eq!(bench.block(3), [9; 512]);
        let passed = Passed { read: 1024, written: 512 };
        assert_eq!(until(&mut lending, |state| state == State::Out(passed)).await, State::Out(passed));

        // It sleeps, and has the same disk when it wakes.
        cable.sleep();
        until(&mut lending, |state| state == State::Waits).await;
        cable.wake();
        assert_eq!(cable.disk(&read(3, 1), &[], 512).await, [9; 512]);

        cable.disk(&[0x1B, 0, 0, 0, 0b10, 0], &[], 0).await;
        assert_eq!(end(&mut lending).await, End::Ejected);
        assert_eq!(bench.users.look().user, None, "the cable is free before the person reads it");
        lending.stop().await;
    }));
}

#[test]
fn a_disk_for_reading_cannot_be_written() {
    for says_so_itself in [false, true] {
        let bench = Bench { is_read_only: says_so_itself, ..Bench::new(4) };
        let (mut lender, cable) = (bench.lender(), &bench.cable);
        run(bench.during(async {
            let _lending = Lending::begin(&mut lender, &Given, &image(!says_so_itself), false).unwrap();
            cable.set_up().await;
            cable.ask_disk(&write(0, 1), 512, 0).await;
            for part in [9; 512].chunks(64) {
                cable.write(0x01, part).await;
            }
            assert_eq!(cable.went().await, FAILED);
            assert_eq!(cable.disk(&read(0, 1), &[], 512).await, [0; 512]);
        }));
    }
}

/// With nothing to move, with something for the computer, and with something from it.
#[test]
fn a_command_that_no_disk_knows_is_refused_and_the_disk_goes_on() {
    const UNKNOWN: [u8; 6] = [0xD8, 0, 0, 0, 0, 0];
    let bench = Bench::new(4);
    let (mut lender, cable) = (bench.lender(), &bench.cable);
    run(bench.during(async {
        let _lending = Lending::begin(&mut lender, &Given, &image(false), false).unwrap();
        cable.set_up().await;
        for (sends, wants) in [(0, 0), (0, 36), (100, 0)] {
            cable.ask_disk(&UNKNOWN, sends, wants).await;
            for part in vec![9; sends].chunks(64) {
                cable.write(0x01, part).await;
            }
            if wants > 0 {
                assert!(cable.read(0x82).await.is_empty());
            }
            assert_eq!(cable.went().await, FAILED);
            // It is an illegal request, because there is no such command.
            let why = cable.disk(&[0x03, 0, 0, 0, 18, 0], &[], 18).await;
            assert_eq!((why[2], why[12], why[13]), (0x05, 0x20, 0));
        }
        assert_eq!(cable.disk(&read(3, 1), &[], 512).await, [3; 512]);
    }));
}

#[test]
fn a_cable_that_is_pulled_out_leaves_what_was_written() {
    let bench = Bench::new(8);
    let (mut lender, cable) = (bench.lender(), &bench.cable);
    run(bench.during(async {
        bench.users.plugged(false);
        let mut lending = Lending::begin(&mut lender, &Given, &image(false), false).unwrap();
        assert_eq!(lending.state(None).await, State::NoCable);
        bench.users.plugged(true);
        cable.set_up().await;
        cable.disk(&write(0, 2), &[9; 1024], 0).await;
        // It is out in the middle of the second of two writes.
        cable.ask_disk(&write(2, 6), 6 * 512, 0).await;
        for part in [8; 1100].chunks(64) {
            cable.write(0x01, part).await;
        }
        bench.users.plugged(false);
        assert_eq!(end(&mut lending).await, End::Unplugged);
        lending.stop().await;
        assert_eq!((bench.block(0), bench.block(1)), ([9; 512], [9; 512]));
        assert_eq!(bench.block(5), [5; 512]);
        // The cable goes in again, maybe at another computer, and that one finds no disk.
        bench.users.plugged(true);
        Timer::after_secs(2).await;
        assert_eq!(bench.users.look().user, None);
    }));

    // Out and in again before anybody looked.
    let mut lender = bench.lender();
    run(bench.during(async {
        let mut lending = Lending::begin(&mut lender, &Given, &image(false), false).unwrap();
        cable.set_up().await;
        until(&mut lending, |state| matches!(state, State::Out(_))).await;
        bench.users.plugged(false);
        bench.users.plugged(true);
        Timer::after_secs(1).await;
        assert_eq!(end(&mut lending).await, End::Unplugged);
    }));
}

#[test]
fn a_card_that_is_pulled_out_ends_the_disk() {
    for is_asked in [true, false] {
        let bench = Bench::new(4);
        let (mut lender, cable) = (bench.lender(), &bench.cable);
        run(bench.during(async {
            let mut lending = Lending::begin(&mut lender, &Given, &image(false), false).unwrap();
            cable.set_up().await;
            cable.disk(&write(0, 1), &[9; 512], 0).await;
            bench.has_card.set(false);
            if is_asked {
                cable.ask_disk(&write(1, 1), 512, 0).await;
                for part in [8; 512].chunks(64) {
                    cable.write(0x01, part).await;
                }
                assert_eq!(cable.went().await, FAILED, "the computer hears it before the disk is gone");
            }
            assert_eq!(end(&mut lending).await, End::File(Error::Gone));
            assert_eq!((bench.block(0), bench.block(1)), ([9; 512], [1; 512]));
        }));
    }
}

/// Back, or somebody with more right to the cable, while the computer is writing.
#[test]
fn what_the_computer_writes_at_the_end_still_arrives() {
    for is_taken in [false, true] {
        let bench = Bench::new(16);
        bench.takes.set(20);
        let (mut lender, cable) = (bench.lender(), &bench.cable);
        run(bench.during(async {
            let mut lending = Lending::begin(&mut lender, &Given, &image(false), false).unwrap();
            cable.set_up().await;
            cable.ask_disk(&write(0, 16), 16 * 512, 0).await;
            let data = [9; 16 * 512];
            let (first, rest) = data.split_at(1024);
            for part in first.chunks(64) {
                cable.write(0x01, part).await;
            }
            let writes = async {
                for part in rest.chunks(64) {
                    cable.write(0x01, part).await;
                }
                assert_eq!(cable.went().await, WENT_WELL);
            };
            if is_taken {
                let _keyboard = bench.users.claim("Keyboard", By::Person, ()).unwrap();
                assert_eq!(end(&mut lending).await, End::Taken);
                embassy_futures::join::join(writes, lending.stop()).await;
            } else {
                embassy_futures::join::join(writes, lending.stop()).await;
            }
            assert_eq!(*bench.file.borrow(), data);
        }));
    }
}

#[test]
fn a_disk_takes_the_cable_only_when_the_person_said_so() {
    let bench = Bench::new(4);
    let mut lender = bench.lender();
    run(bench.during(async {
        let keyboard = bench.users.claim("Keyboard", By::Person, ()).unwrap();
        let refused = Lending::begin(&mut lender, &Given, &image(false), false).err();
        assert_eq!(refused.unwrap().as_str(), "Keyboard");
        drop(keyboard);

        let guest = bench.users.guest();
        guest.is_called("oxi on laptop");
        assert_eq!(Lending::begin(&mut lender, &Given, &image(false), false).err().unwrap().as_str(), "oxi on laptop");
        assert!(Lending::begin(&mut lender, &Given, &image(false), true).is_ok());
    }));
}

#[test]
fn a_file_that_cannot_be_a_disk_says_why() {
    let bench = Bench::new(4);
    bench.file.borrow_mut().truncate(511);
    let mut lender = bench.lender();
    run(bench.during(async {
        let mut lending = Lending::begin(&mut lender, &Given, &image(false), false).unwrap();
        assert_eq!(end(&mut lending).await, End::Empty);
        lending.stop().await;
        bench.has_card.set(false);
        let mut lending = Lending::begin(&mut lender, &Given, &image(false), false).unwrap();
        assert_eq!(end(&mut lending).await, End::File(Error::Gone));
    }));
}

/// An app says who its disk is, and may leave the number to the device.
#[test]
fn a_disk_is_who_the_app_says() {
    let bench = Bench::new(4);
    let (mut lender, cable) = (bench.lender(), &bench.cable);
    let usb = UsbIdentity { vendor: 0x1234, product: 0x5678, manufacturer: Name::EMPTY, name: Name::new("Stick") };
    let identity = DiskIdentity { usb, model: Name::new("A Stick"), ..DiskIdentity::default() };
    run(bench.during(async {
        let mut image = image(false);
        image.identity = Some(&identity);
        let _lending = Lending::begin(&mut lender, &Given, &image, false).unwrap();
        cable.set_up().await;
        let found = cable.describe().await;
        assert_eq!(found["device"][8..12], [0x34, 0x12, 0x78, 0x56]);
        assert!(!found.contains_key("manufacturer"));
        let number: Vec<_> = "flip_usbmom-1".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(found["serial"][2..], number);
        assert_eq!(cable.disk(&[0x12, 0, 0, 0, 36, 0], &[], 36).await[8..], *b"Flipper A Stick         0001");
    }));
}
