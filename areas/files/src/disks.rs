// SPDX-License-Identifier: GPL-3.0-only

//! The disk images that go to the computer: how large a new one is, how it is made, and how one is lent.

use core::cell::RefCell;

use oxiflipper_app::Tell;
use oxiflipper_design::{Action, Content, Line, List, Row, Text, Touch, View, step};
use oxiflipper_hash::Md5;
use oxiflipper_ports::{
    Clock, Path, Stop,
    disk::{Disk, End, Image, State, lend},
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Beside, By, Change, Ending, Permit, Shown, Sight, Step, Told, Wrong, card_code, words::common};

use crate::{
    Files, Naming, Options, Screen, Us,
    lent::{Lent, Over},
    menu::Do,
    names::{image_of, is_image},
    on_card,
    work::{Found, Work},
    worker::{Cut, Done, Worker, ending},
};

/// In megabytes. From what holds a few texts to what a card of today has room for.
const SIZES: [u32; 8] = [1, 8, 32, 128, 512, 2 << 10, 8 << 10, 32 << 10];

/// The row that is selected first. It is the size that Momentum offers.
pub const FIRST: usize = 3;

/// "128 MB". The same in both languages.
fn size_of(megabytes: u32) -> Text<16> {
    match megabytes {
        1024.. => Text::from_format(format_args!("{} GB", megabytes / 1024)),
        _ => Text::from_format(format_args!("{megabytes} MB")),
    }
}

/// Where on the card the disk image is, or is to be, that a program named.
pub fn path_of(path: &str) -> Result<Line, Wrong> {
    // The computer gets a file of the card, and not one in another image.
    on_card("path", path).and_then(|path| if is_image(path.as_str()) { Ok(path) } else { Err(Wrong::value("path")) })
}

pub fn show_sizes(selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
        if let Some(size) = SIZES.get(at) {
            show(Row::new(size_of(*size).as_str(), Action::press(sight.say(common::USE))));
        }
    };
    let rows = List { count: SIZES.len(), selected, row: &row, empty: None };
    to.view("new-disk.size", &View::new(sight.say(Do::NewDisk.words()), Content::List(rows)));
}

impl Files {
    pub(crate) fn touch_sizes(&mut self, touch: Touch, is_ok: bool) -> Step {
        let Screen::Sizes { selected } = &mut self.screen else { return Change::Stay.into() };
        if !is_ok {
            let before = core::mem::replace(selected, step(*selected, SIZES.len(), touch));
            return if before == *selected { Change::Stay } else { Change::Moved }.into();
        }
        let megabytes = SIZES.get(*selected).copied().unwrap_or(SIZES[FIRST]);
        self.type_name(Naming::NewDisk { megabytes }, size_of(megabytes).as_str());
        Change::Opened.into()
    }

    /// The computer gets this image. While it has another one, this shows that one, which is to end first.
    pub(crate) fn lend(&mut self, around: &mut Us<'_, '_>) {
        if !around.is_on(Beside::Disk) {
            around.options.lent = Some(Lent::new(self.path.clone(), false));
            around.turns(Beside::Disk, true);
        }
        self.screen = Screen::Lent;
    }

    pub(crate) fn touch_lent(&mut self, is_ok: bool, is_back: bool, around: &mut Us<'_, '_>) -> Step {
        let (is_on, is_at_work) = (around.is_on(Beside::Disk), around.is_at_work(Beside::Disk));
        match &mut around.options.lent {
            Some(lent) if !is_on && !is_at_work && is_ok && lent.over().is_some_and(Over::can_go_again) => {
                lent.begin();
                around.turns(Beside::Disk, true);
                Change::Opened.into()
            }
            _ if is_ok && is_on => self.back_to_menu(),
            // The file is not everybody's before the job is over, and only then this screen goes.
            _ if is_back && is_at_work => {
                around.turns(Beside::Disk, false);
                if is_on { Change::Opened } else { Change::Stay }.into()
            }
            _ if is_back => {
                around.turns(Beside::Disk, false);
                self.back_to_menu()
            }
            _ => Change::Stay.into(),
        }
    }

    /// What the job says that lends something: that of a program, whose screen this is, or that of the person, which
    /// [`Options`] know by now.
    pub(crate) fn hear_lent(&mut self, told: Told<Found>, around: &mut Us<'_, '_>) -> Step {
        let is_over = matches!(told, Told::Over(_));
        let is_other = matches!(&told, Told::Found(Found::Lent(state)) if !matches!(state, State::Out(passed) if passed.written > 0 || passed.read > 0));
        let is_still_on = around.is_on(Beside::Disk);
        match &mut self.screen {
            Screen::Lend { lent, .. } => lent.hear(told.as_ref(), around.now),
            Screen::Lent => {
                let over = around.options.lent.as_ref().and_then(Lent::over);
                // Somebody turned it off and it is over, or on again and it begins.
                if is_over && over == Some(Over::Stopped) {
                    return if is_still_on { Change::Opened.into() } else { self.back_to_menu() };
                }
            }
            _ => return Change::Stay.into(),
        }
        match (is_over, is_other) {
            (true, _) => Change::Opened,
            // Another picture of the same thing, and the display stays lit for it.
            (false, true) => Change::Progress,
            (false, false) => Change::Stay,
        }
        .into()
    }
}

impl Worker<'_> {
    pub(crate) async fn make_image(&self, path: &str, megabytes: u32) -> Done {
        if !is_image(path) {
            return Err(Cut::Failed(ProblemCode::Unsupported));
        }
        let on = self.outside();
        let (mut files, size) = (on.files(), u64::from(megabytes) << 20);
        on.refuse_taken(&mut files, path, &[]).await?;
        on.check_room(size).await?;
        // A computer tells two disks apart by it.
        let mut sum = Md5::new();
        sum.add(path.as_bytes());
        sum.add(&self.clock.now().to_le_bytes());
        let date = self.clock.date();
        sum.add(&[date.month, date.day, date.hour, date.minute, date.second]);
        let [a, b, c, d, ..] = sum.sum();
        let named = Path::named(path)?;
        let made = self.stop.race(|| files.create_image(named, size, u32::from_le_bytes([a, b, c, d]))).await;
        match made {
            Ok(made) => made?,
            Err(_) => {
                // What is there is no disk yet.
                let _ = files.delete(named).await;
                return Err(Cut::Stopped);
            }
        }
        self.now_in(None, path, false).await;
        Ok(())
    }
}

/// Whoever lends a disk image to the computer, which is all that this area does beside a screen. It can take hours, so it
/// keeps nothing from anybody but the [`Disk`]: no desk of the card, and none of the memory of a [`Worker`].
pub struct Lends<'a> {
    pub clock: &'a dyn Clock,
    pub stop: &'a Stop,
    pub tell: &'a Tell<'a, Found>,
    /// The one of the device, for all who do such a work. It is busy for as long as one of them lends something.
    pub disk: &'a RefCell<dyn Disk + 'a>,
}

impl Lends<'_> {
    /// Ends when the file is everybody's again.
    pub async fn run(&self, work: &Work, permit: Option<&Permit>) -> Ending {
        ending(self.lend(work, permit).await)
    }

    #[allow(clippy::await_holding_refcell_ref, reason = "nobody waits for it: whoever comes in the meantime hears no")]
    async fn lend(&self, work: &Work, permit: Option<&Permit>) -> Done {
        let (Work::Lend { path, is_read_only }, Some(permit)) = (work, permit) else {
            return Err(Cut::Failed(ProblemCode::Refused));
        };
        let path = path.as_str();
        if image_of(path).is_some() {
            return Err(Cut::Failed(ProblemCode::Unsupported));
        }
        let Ok(mut disk) = self.disk.try_borrow_mut() else { return Err(Cut::Failed(ProblemCode::Busy)) };
        let image = Image { path: Path::named(path)?, is_read_only: *is_read_only, identity: None };
        // The key of the person says that the disk is what the cable is for now. A program takes it from nobody.
        let takes_over = permit.by() == By::Person;
        let mut tell = async |state| self.tell.fact(Found::Lent(state)).await;
        match lend(&mut *disk, permit, &image, takes_over, self.stop, self.clock, &mut tell).await {
            Ok(End::Ejected) => Ok(()),
            Ok(End::Stopped) => Err(Cut::Stopped),
            Ok(End::Unplugged) => Err(Cut::Failed(ProblemCode::LinkLost)),
            Ok(End::Taken) => Err(Cut::Failed(ProblemCode::Busy)),
            Ok(End::Empty) => Err(Cut::Failed(ProblemCode::Invalid)),
            Ok(End::File(error)) => Err(Cut::Failed(card_code(error))),
            Err(user) => {
                self.tell.fact(Found::Cable(user)).await;
                Err(Cut::Failed(ProblemCode::Busy))
            }
        }
    }
}
