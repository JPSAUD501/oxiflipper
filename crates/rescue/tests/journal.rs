// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_rescue::{Flash, Journal, NotWritten, PAGE, Page, Path, Piece, State, Torn};

/// Only the two pages of the journal. The power can go at any write, and leaves a piece that cannot be read.
#[derive(Clone)]
struct Pages {
    bytes: [[u8; PAGE]; 2],
    torn: Vec<(usize, usize)>,
    left: usize,
    erased: usize,
}

impl Pages {
    fn at(page: Page) -> usize {
        usize::from(page.number() - Page::RESIDENT)
    }

    fn goes(&mut self) -> bool {
        let goes = self.left == 0;
        self.left = self.left.saturating_sub(1);
        goes
    }
}

impl Flash for Pages {
    fn end(&self) -> u8 {
        Page::COUNT
    }

    fn read(&mut self, page: Page, from: usize, into: &mut [u8]) -> Result<(), Torn> {
        let (page, length) = (Self::at(page), into.len());
        if self.torn.iter().any(|(there, piece)| *there == page && (from / 8..(from + length) / 8).contains(piece)) {
            return Err(Torn);
        }
        into.copy_from_slice(&self.bytes[page][from..from + length]);
        Ok(())
    }

    fn erase(&mut self, page: Page) -> Result<(), NotWritten> {
        let page = Self::at(page);
        self.erased += 1;
        if self.goes() {
            self.torn.extend((0..PAGE / 8).map(|piece| (page, piece)));
            return Err(NotWritten);
        }
        self.torn.retain(|(there, _)| *there != page);
        self.bytes[page].fill(0xff);
        Ok(())
    }

    fn write(&mut self, page: Page, piece: usize, bytes: &Piece) -> Result<(), NotWritten> {
        let page = Self::at(page);
        if self.goes() {
            self.torn.push((page, piece));
            return Err(NotWritten);
        }
        assert_eq!(self.bytes[page][piece * 8..][..8], [0xff; 8], "it was not erased");
        self.bytes[page][piece * 8..][..8].copy_from_slice(bytes);
        Ok(())
    }
}

fn state(at: usize) -> State {
    let path = Path::of(&["update/", &"n".repeat(at % 90), "/update.fuf"]).expect("it fits");
    match at % 4 {
        0 => State::Writing(path),
        1 => State::Files(path),
        2 => State::Trying(path),
        _ => State::Settled,
    }
}

#[test]
fn after_a_cut_at_any_write_the_journal_has_the_old_state_or_the_new_one() {
    // What was there before was somebody's program.
    let mut pages = Pages { bytes: [[0x47; PAGE]; 2], torn: Vec::new(), left: usize::MAX, erased: 0 };
    assert_eq!(*Journal::read(&mut pages).state(), State::Settled);
    for at in 0..40 {
        let before = *Journal::read(&mut pages).state();
        for cut in 0..66 {
            let mut other = pages.clone();
            other.left = cut;
            let result = Journal::read(&mut other).note(&mut other, state(at));
            other.left = usize::MAX;
            let mut journal = Journal::read(&mut other);
            let there = *journal.state();
            assert!(there == state(at) || result.is_err() && there == before, "{at}, cut at {cut}: {there:?}");
            // And the next one is written all the same.
            journal.note(&mut other, state(at + 1)).expect("room for it");
            assert_eq!(*Journal::read(&mut other).state(), state(at + 1), "{at}, cut at {cut}");
        }
        Journal::read(&mut pages).note(&mut pages, state(at)).expect("nobody cuts it");
        assert_eq!(*Journal::read(&mut pages).state(), state(at));
    }
    // Eight notes for each erase, because a page does not take them forever.
    assert_eq!(pages.erased, 5);
}
