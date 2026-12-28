// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use oxiflipper_design::Text;
use oxiflipper_ports::disk::{self as ports, End, Image, Passed, State, User};
use oxiflipper_storage::{BLOCK, Error, File, Storage};

use crate::{Card, run};

/// The files of the device, as everybody there asks for them.
pub type Files = Rc<RefCell<Storage<Card>>>;

/// The cable, and a computer at it that takes a disk as soon as there is one. What it does with it is up to the test.
///
/// With [`Disk::set_files`] the file is held as on the device: nobody else gets it, and what the computer writes is on the
/// card. Without them no file is opened.
#[derive(Clone)]
pub struct Disk(Rc<RefCell<Inside>>);

struct Inside {
    has_cable: bool,
    /// The computer asks for the disk.
    is_awake: bool,
    has_room: bool,
    /// Whoever else has the cable.
    user: Option<User>,
    files: Option<Files>,
    /// The file, and whether it is only for reading.
    lent: Option<(String, bool)>,
    held: Option<File>,
    passed: Passed,
    end: Option<End>,
    is_writing: bool,
    waker: Option<Waker>,
}

impl Inside {
    /// Holds the file once the cable is there, as the device does.
    fn open(&mut self) {
        let (Some(files), Some((path, _)), None) = (self.files.clone(), &self.lent, &self.held) else { return };
        let mut files = files.borrow_mut();
        match run(files.hold(path)) {
            Ok(file) if file.size() >= BLOCK as u64 => self.held = Some(file),
            Ok(_) => {
                files.let_go();
                self.end = Some(End::Empty);
            }
            Err(error) => self.end = Some(End::File(error)),
        }
    }

    /// Once it is over the file is everybody's again, but not before the computer wrote what it was writing.
    fn give_back(&mut self) {
        let is_over = self.lent.is_none() || self.end.is_some();
        if is_over
            && !self.is_writing
            && self.held.take().is_some()
            && let Some(files) = &self.files
        {
            files.borrow_mut().let_go();
        }
    }

    fn state(&mut self) -> State {
        if self.lent.is_some() && self.end.is_none() && self.has_cable && self.has_room {
            self.open();
        }
        match self.end {
            Some(end) => State::Over(end),
            None if self.lent.is_none() => State::Over(End::Stopped),
            None if !self.has_cable => State::NoCable,
            None if !self.has_room => State::NoRoom,
            None if !self.is_awake => State::Waits,
            None => State::Out(self.passed),
        }
    }
}

impl Disk {
    pub(crate) fn new() -> Self {
        Self(Rc::new(RefCell::new(Inside {
            has_cable: true,
            is_awake: true,
            has_room: true,
            user: None,
            files: None,
            lent: None,
            held: None,
            passed: Passed::default(),
            end: None,
            is_writing: false,
            waker: None,
        })))
    }

    fn change(&self, change: impl FnOnce(&mut Inside)) {
        let mut inside = self.0.borrow_mut();
        change(&mut inside);
        inside.give_back();
        if let Some(waker) = inside.waker.take() {
            waker.wake();
        }
    }

    /// From now on a file that is lent is one of these, and is held there.
    pub fn set_files(&self, files: &Files) {
        self.change(|inside| inside.files = Some(files.clone()));
    }

    /// A disk is over with the cable that comes out, and waits for one that was never there.
    pub fn set_cable(&self, has_cable: bool) {
        self.change(|inside| {
            if inside.has_cable && !has_cable && inside.lent.is_some() {
                inside.end.get_or_insert(End::Unplugged);
            }
            inside.has_cable = has_cable;
        });
    }

    /// Whether the computer asks for a disk, or sleeps.
    pub fn set_awake(&self, is_awake: bool) {
        self.change(|inside| inside.is_awake = is_awake);
    }

    /// Whether the device has memory for a disk.
    pub fn set_room(&self, has_room: bool) {
        self.change(|inside| inside.has_room = has_room);
    }

    /// Something else uses the cable, or nothing does any more. It takes the cable from a disk that is there.
    pub fn set_user(&self, user: Option<&str>) {
        self.change(|inside| {
            if user.is_some() && inside.lent.is_some() {
                inside.end.get_or_insert(End::Taken);
            }
            inside.user = user.map(Text::of);
        });
    }

    /// How much the computer read and wrote until now, for a test without files.
    pub fn set_passed(&self, passed: Passed) {
        self.change(|inside| inside.passed = passed);
    }

    /// The computer is in the middle of a write, and until that is over the file does not come back.
    pub fn set_writing(&self, is_writing: bool) {
        self.change(|inside| inside.is_writing = is_writing);
    }

    /// The computer writes to a place of the disk. A card that is not there any more ends it.
    ///
    /// # Errors
    ///
    /// When the disk is not there, is only for reading, or the card does not do it.
    pub fn write(&self, at: u64, bytes: &[u8]) -> Result<(), Error> {
        let mut result = Err(Error::Gone);
        self.change(|inside| {
            let is_read_only = inside.lent.as_ref().is_some_and(|(_, is_read_only)| *is_read_only);
            let Inside { files: Some(files), held: Some(file), passed, end, .. } = inside else { return };
            if is_read_only || file.is_read_only() {
                result = Err(Error::Protected);
                return;
            }
            let mut files = files.borrow_mut();
            let (mut place, mut left) = (at, bytes);
            result = run(async {
                while !left.is_empty() {
                    let count = files.write_over(file, place, left).await?;
                    (place, left) = (place + count as u64, &left[count..]);
                }
                Ok(())
            });
            match result {
                Ok(()) => passed.written += bytes.len() as u64,
                Err(error @ (Error::Gone | Error::Changed)) => _ = end.get_or_insert(End::File(error)),
                Err(_) => {}
            }
        });
        result
    }

    /// As when the computer ejects it.
    pub fn end(&self, end: End) {
        self.change(|inside| inside.end = Some(end));
    }

    /// The path of the file that the computer has, and whether that is only for reading.
    pub fn lent(&self) -> Option<(String, bool)> {
        self.0.borrow().lent.clone()
    }
}

impl ports::Disk for Disk {
    fn begin(&mut self, image: &Image<'_>, takes_over: bool) -> Result<(), User> {
        self.rest();
        let mut inside = self.0.borrow_mut();
        if takes_over {
            inside.user = None;
        }
        if let Some(user) = &inside.user {
            return Err(user.clone());
        }
        inside.lent = Some((image.path.text().as_str().to_owned(), image.is_read_only));
        (inside.passed, inside.end) = (Passed::default(), None);
        Ok(())
    }

    fn poll_state(&mut self, cx: &mut Context<'_>, known: Option<State>) -> Poll<State> {
        let mut inside = self.0.borrow_mut();
        let state = inside.state();
        if Some(state) != known {
            return Poll::Ready(state);
        }
        inside.waker = Some(cx.waker().clone());
        Poll::Pending
    }

    fn rest(&mut self) {
        self.change(|inside| inside.lent = None);
    }

    fn poll_back(&mut self, cx: &mut Context<'_>) -> Poll<()> {
        let mut inside = self.0.borrow_mut();
        if !inside.is_writing {
            return Poll::Ready(());
        }
        inside.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}
