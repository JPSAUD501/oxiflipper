// SPDX-License-Identifier: GPL-3.0-only

use core::hint::black_box;

use oxiflipper_desfire::{Loading, Memory, NumberOnly, Reading, Saved};
use oxiflipper_nfc::blocks::{Answering, Asking, Ats, CardA};
use oxiflipper_nfc::file::load;
use oxiflipper_nfc::{Frame, Protocol, a};

use super::{be, put, read, session};

pub fn run(text: &[u8], frame: &Frame, number: a::Identity) {
    let talk = black_box(CardA { identity: number, ats: Ats::default() });
    if cfg!(feature = "readers") {
        let mut room = [0; Memory::ROOM_8K];
        let mut reader = session(Asking::new(Reading::new(Memory::new(black_box(&mut room)))));
        read(&mut reader);
        let memory = reader.into_dialog().into_talk().into_memory();
        put(&Saved(&talk, &memory));
        if cfg!(feature = "facts") {
            black_box(memory.version().map(|version| (version.generation(), version.storage(), version.made())));
            black_box((memory.free(), memory.keys().settings(), memory.is_list_locked(), memory.is_whole()));
            memory.gaps().for_each(|gap| {
                black_box(gap);
            });
            for application in memory.applications() {
                black_box((application.keys().versions(), application.is_locked()));
                for file in application.files() {
                    black_box((file.kind(), file.sharing(), file.contents(), file.value()));
                    file.rights().for_each(|rights| {
                        black_box(rights);
                    });
                    file.records().for_each(|record| {
                        black_box(record);
                    });
                }
            }
        }
    }
    if cfg!(feature = "family-files") {
        let mut room = [0; Memory::ROOM_8K];
        let mut loading = Loading::new(Memory::new(black_box(&mut room)));
        if black_box(load(text, Protocol::Desfire, &mut loading)).is_ok()
            && let Some(talk) = loading.talk()
        {
            put(&Saved(&talk, loading.memory()));
        }
    }
    if cfg!(feature = "family-cards") {
        be(a::Chip::new(number, Answering::new(Ats::default(), NumberOnly::default())), frame);
    }
}
