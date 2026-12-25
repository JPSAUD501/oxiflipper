// SPDX-License-Identifier: GPL-3.0-only

//! Whole jobs, with a module and a tag that are made up here after the document of the M100. Only from our reading.

use oxiflipper_uhf::m100::{Changes, Fault, Job, M100, Part, Step};
use oxiflipper_uhf::{Control, Epc, Lock, Passwords, Target, Words};

const ACCESS: u32 = 0x1234_5678;

struct Fake {
    code: Vec<u8>,
    /// By the number of the bank. The one with the code has the sum and the control first.
    banks: [Vec<u8>; 4],
    is_near: bool,
    /// How many of the commands that change something are not heard yet.
    deaf: usize,
}

impl Fake {
    fn new(tid: usize, user: usize) -> Self {
        let code: Vec<u8> = (1..=12).collect();
        let words = |count: usize| (0..count * 2).map(|at| at as u8 ^ 0x7E).collect();
        let passwords = [0_u32.to_be_bytes(), ACCESS.to_be_bytes()].concat();
        let epc = [&[0, 0, 0x34, 0], code.as_slice()].concat();
        Self { code, banks: [passwords, epc, words(tid), words(user)], is_near: true, deaf: 0 }
    }

    fn frame(kind: u8, command: u8, values: &[u8]) -> Vec<u8> {
        let mut frame = vec![0xBB, kind, command, 0, values.len() as u8];
        frame.extend(values);
        frame.push(frame[1..].iter().fold(0, |sum, byte| sum.wrapping_add(*byte)));
        frame.push(0x7E);
        frame
    }

    fn hear(&mut self, packet: &[u8]) -> Vec<u8> {
        let command = packet[2];
        let values = &packet[5..packet.len() - 2];
        let epc = Epc::new(Control(0), Words::of(&self.code).expect("it is a code"));
        let head = [&epc.control().0.to_be_bytes(), epc.code().bytes()].concat();
        let named = [&[head.len() as u8], head.as_slice()].concat();
        let refused = |code: u8| Self::frame(1, 0xFF, &[&[code], named.as_slice()].concat());
        if command == 0x22 {
            let seen = [&[0xC9], head.as_slice(), &epc.crc().to_be_bytes()].concat();
            return if self.is_near { Self::frame(2, 0x22, &seen) } else { Self::frame(1, 0xFF, &[0x15]) };
        }
        if command == 0x0C {
            assert_eq!(values[7..], self.code);
            return Self::frame(1, command, &[0]);
        }
        if command != 0x39 && self.deaf > 0 {
            self.deaf -= 1;
            return Self::frame(1, 0xFF, &[0x10]);
        }
        let password = u32::from_be_bytes([values[0], values[1], values[2], values[3]]);
        let access: [u8; 4] = self.banks[0][4..8].try_into().expect("it is a password");
        if password != u32::from_be_bytes(access) {
            return refused(0x16);
        }
        let done = Self::frame(1, command, &[named.as_slice(), &[0]].concat());
        if command == 0x82 {
            return done;
        }
        let bank = usize::from(values[4]);
        let from = usize::from(values[6]) * 2;
        let count = usize::from(values[8]) * 2;
        assert!(count > 0);
        let Some(place) = self.banks[bank].get_mut(from..from + count) else {
            return refused(command << 4 | 0xA3);
        };
        if command == 0x39 {
            return Self::frame(1, command, &[named.as_slice(), place].concat());
        }
        place.copy_from_slice(&values[9..]);
        if bank == 1 {
            self.code = self.banks[1][4..].to_vec();
        }
        done
    }
}

/// Does a job to its end. Nothing on the line is a wait to its end.
fn run(reader: &mut M100, fake: &mut Fake, job: Job<'_>) -> Result<(), Fault> {
    let mut now = 0;
    let mut heard = Vec::new();
    reader.begin(job);
    for _ in 0..200 {
        match reader.next(now) {
            Step::Send(packet) => heard = fake.hear(packet),
            Step::Listen { until } if heard.is_empty() => now = until,
            Step::Listen { .. } => reader.hear(&std::mem::take(&mut heard)),
            Step::Done => return Ok(()),
            Step::Failed(fault) => return Err(fault),
            step => panic!("{step:?}"),
        }
    }
    panic!("it has no end")
}

#[test]
fn all_of_a_tag_is_read_whatever_its_size() {
    for (tid, user) in [(6, 0), (12, 4), (1, 64), (3, 63), (6, 32)] {
        let mut fake = Fake::new(tid, user);
        let mut reader = M100::new();
        assert_eq!(run(&mut reader, &mut fake, Job::Read { password: ACCESS }), Ok(()));
        let tag = reader.tag().expect("there is one");
        assert_eq!(tag.tid.bytes(), fake.banks[2]);
        assert_eq!(tag.user.bytes(), fake.banks[3]);
        assert_eq!(tag.passwords, Some(Passwords { kill: 0, access: ACCESS }));
    }
}

#[test]
fn a_write_goes_on_with_the_new_password_and_ends_with_the_code() {
    let mut fake = Fake::new(6, 40);
    let mut reader = M100::new();
    let user: Vec<u8> = (0..80).collect();
    let code = Epc::new(Control(0), Words::of(&[9; 12]).expect("it is a code"));
    let changes =
        Changes { user: Words::of(&user), kill: Some(7), access: Some(8), epc: Some(code), ..Changes::default() };
    let write = Job::Write { password: ACCESS, changes: &changes };
    assert_eq!(run(&mut reader, &mut fake, write), Err(Fault::NoTag));
    assert_eq!(run(&mut reader, &mut fake, Job::Find), Ok(()));
    fake.deaf = 3;
    assert_eq!(run(&mut reader, &mut fake, write), Ok(()));
    assert_eq!(fake.banks[0], [0, 0, 0, 7, 0, 0, 0, 8]);
    assert_eq!(fake.banks[3], user);
    assert_eq!(fake.code, [9; 12]);
    // The tag is still the one that it was.
    let lock = Job::Lock { password: 8, target: Target::Epc, lock: Lock::On };
    assert_eq!(run(&mut reader, &mut fake, lock), Ok(()));
}

#[test]
fn a_tag_that_goes_away_ends_a_write() {
    let mut fake = Fake::new(6, 4);
    let mut reader = M100::new();
    assert_eq!(run(&mut reader, &mut fake, Job::Find), Ok(()));
    fake.deaf = usize::MAX;
    let changes = Changes { access: Some(8), ..Changes::default() };
    reader.begin(Job::Write { password: ACCESS, changes: &changes });
    let mut parts = Vec::new();
    for _ in 0..200 {
        parts.extend(reader.part());
        let heard = match reader.next(0) {
            Step::Send(packet) => fake.hear(packet),
            Step::Failed(fault) => {
                assert!(matches!(fault, Fault::Refused(_)));
                assert_eq!(parts.last(), Some(&Part::AccessPassword));
                assert_eq!(reader.part(), Some(Part::AccessPassword));
                return;
            }
            step => panic!("{step:?}"),
        };
        reader.hear(&heard);
    }
    panic!("it has no end")
}
