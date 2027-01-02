// SPDX-License-Identifier: GPL-3.0-only

//! What the [`Shell`](crate::Shell) and the screens in it tell each other.

use core::ops::DerefMut;

use oxiflipper_app::Needs;
use oxiflipper_design::{Cue, Pattern, Signal, Touch, system::ASKING};
use oxiflipper_protocol::{
    Detail, KeptDetail, Written,
    oxi::{JobFound, Operation, ProblemCode, Reply, Request},
};

use crate::{
    area::{Backdrop, Spot, Wrong},
    arrows::AtHome,
    beside::{Beside, Goes},
    condition::Condition,
    favorites::Favorites,
    guests::{Arrival, Guest},
    loading::Loading,
    options::{Groups, NoOptions, Words},
    sdcard::SdCard,
    settings::Settings,
    shell::LentPicture,
    shown::Shown,
    work::{Place, Told, Work},
};

/// What there is one of in the device, for all that is done on a screen.
pub struct Device<'a> {
    pub settings: &'a mut Settings,
    pub favorites: &'a mut Favorites,
    pub home: &'a mut AtHome,
    pub condition: Option<&'a Condition>,
    pub card: Option<SdCard>,
    pub now: u32,
    /// What the shell is to do once this touch is over.
    pub(crate) wish: &'a mut Option<Wish>,
    pub(crate) lets: &'a mut Option<bool>,
    /// What somebody turns on or off that lasts.
    pub(crate) turns: &'a mut Option<(Beside, bool)>,
    pub(crate) detail: &'a mut KeptDetail,
    pub(crate) goes: Goes,
    /// What goes on beside the screen uses and does not give to a program.
    pub(crate) taken: Needs,
}

impl Device<'_> {
    pub const fn asks(&mut self, wish: Wish) {
        *self.wish = Some(wish);
    }

    pub(crate) fn explain(&mut self, detail: Detail<'_>) {
        *self.detail = KeptDetail::new(detail);
    }

    pub(crate) fn refuses(&mut self, wrong: Wrong) -> ProblemCode {
        if let Some(detail) = wrong.detail {
            self.explain(detail);
        }
        wrong.code
    }
}

/// What the device does over every screen, for an area that has a key for it. It only counts as the answer to a touch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wish {
    /// With the passcode, if there is one.
    Lock,
    /// Only the keys: nothing asks for the passcode.
    LockKeys,
    LockAndTurnOff,
    /// Where it cannot be done, nothing happens.
    TurnOff,
    /// The quick panel.
    Panel,
}

/// Who has the memory for the code of the screens.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MemoryIs {
    /// The screens, and what is on has its code.
    Here,
    /// A mod: see [`App::gives_memory`].
    Given,
    /// It too, and what somebody wants to open needs it. So the mod closes.
    Wanted,
    /// The mod is gone, and the code of what is on is not there yet.
    OnItsWay,
}

/// What the shell runs: the screens, and what they are about.
///
/// The areas of the device do not write this. They are each an [`Area`](crate::Area), and the registry makes one of these
/// from all of them.
pub trait App {
    type Work: Work;
    /// What a work finds.
    type Found;
    /// The place of a program's picture, which is free again when this is dropped.
    type Picture: DerefMut<Target = LentPicture>;
    /// The place of what the person has at home, which would take a third of the room that the shell has.
    type Home: DerefMut<Target = AtHome>;

    /// It is asked for once, as the shell is made, and is as it comes.
    fn at_home(&mut self) -> Self::Home;

    /// What the screen that is on is like. It is asked again whenever something changes.
    fn nature(&self) -> Nature;

    /// Shows the screen that is on, once. A program reads the same.
    fn show(&self, to: &mut Shown<'_>, settings: &Settings, favorites: &Favorites);

    /// `is_ok` is whether the touch does what the picture says OK does. A held Back never gets here.
    fn touch(&mut self, touch: Touch, is_ok: bool, device: &mut Device<'_>) -> Change;

    /// The time of this screen is over.
    fn end(&mut self, device: &mut Device<'_>) -> Change;

    /// The person stops the work, or says no to the question. It also comes when the work is over and the screen still
    /// wants it, and when the person stopped the program that asked for the work, also where [`App::nature`] does not say
    /// that anything goes on. What was found so far stays on the screen. When there is nothing to keep, it goes one step
    /// back. After this, [`App::work`] is another one or none.
    fn stop(&mut self, device: &mut Device<'_>) -> Change;

    /// Closes all that is over the first screen, which stays as the person left it. Nothing goes on there.
    fn home(&mut self, device: &mut Device<'_>);

    /// Whether somebody's own program has the screen: a mod, or a script. It goes on behind the quick panel, where the
    /// person can close it.
    fn has_mod(&self) -> bool {
        false
    }

    /// The person closes it there. It has the time to save, and is over soon whatever it does.
    fn close_mod(&mut self, _: &mut Device<'_>) {}

    /// What the screen that is on wants done, for as long as it does. See [`Shell::order`](crate::Shell::order).
    fn work(&self) -> Option<Self::Work>;

    /// Whose work that is.
    fn place(&self) -> Place {
        Place::default()
    }

    /// Somebody keeps what [`App::work`] is now, until it begins or a touch takes it back.
    fn keeps(&mut self) {}

    /// Whether the area of this name has something that nothing but the person may close, because it is saved nowhere.
    fn has_unsaved(&self, _area: &str) -> bool {
        false
    }

    /// See [`Area::begins`](crate::Area::begins).
    fn begins(&mut self, _: &Self::Work) {}

    /// The work that goes on does so as this one, which it [became](Work::becomes).
    fn changes(&mut self, _: &Self::Work) {}

    /// What a work that it asked for says.
    fn heard(&mut self, _: &Self::Work, _: Told<Self::Found>, _: &mut Device<'_>) -> Change {
        Change::Stay
    }

    /// A work that nobody wants any more is over, after it was done this often. See
    /// [`Area::stopped`](crate::Area::stopped).
    fn stopped(&mut self, _: &Self::Work, _done: u32, _: &mut Device<'_>) -> Change {
        Change::Stay
    }

    /// What an open area wants beside its screen, and whose it is. The one that is on comes first.
    fn beside(&self, _: Beside) -> Option<(Self::Work, Place)> {
        None
    }

    /// What is behind the words of the lock, whatever is open. It moves for as long as [`App::beside`] has something for
    /// [`Beside::Lock`]. Without one the lock has our mark beside them.
    fn backdrop(&self) -> Option<&dyn Backdrop> {
        None
    }

    /// What this does while it is on, with the settings as they are now. There is none when no area has it.
    fn lasting(&self, _: Beside) -> Option<Self::Work> {
        None
    }

    /// What one that lasts says, before [`App::heard_beside`]. See [`Area::lasted`](crate::Area::lasted).
    fn lasted(&mut self, _: Beside, _: &Told<Self::Found>, _: &mut Device<'_>) -> Option<Arrival> {
        None
    }

    /// [`App::begins`], for one beside, or [`App::changes`] when it is not new.
    fn begins_beside(&mut self, _: Beside, _: Place, _is_new: bool) {}

    /// [`App::heard`], for one beside. Without a place it is for whichever open area has that kind of work.
    fn heard_beside(
        &mut self,
        _: Beside,
        _: &Self::Work,
        _: Option<Place>,
        _: Told<Self::Found>,
        _: &mut Device<'_>,
    ) -> Change {
        Change::Stay
    }

    /// The card went in or out, or something else is known about it.
    fn sd_card(&mut self, _: SdCard, _: &mut Device<'_>) -> Change {
        Change::Stay
    }

    /// A program changed the favorites, the menu or the arrows. See [`Area::lists_changed`](crate::Area::lists_changed).
    fn lists_changed(&mut self, _: &mut Device<'_>) -> Change {
        Change::Stay
    }

    /// So many bytes more are needed for what the work that goes on saves. It fails after this.
    fn lacks(&mut self, _bytes: u64) {}

    /// The work for an operation that has no screen, or none when it has one: see [`App::ask`].
    fn does(&mut self, _: &Request<'_>, _: &mut Device<'_>) -> Option<Result<Self::Work, ProblemCode>> {
        None
    }

    /// That work is over, or did not begin.
    fn is_done(&mut self) {}

    /// What such a work gave, for the program.
    fn gave<'a>(&self, _: &'a Self::Found) -> Written<JobFound<'a>> {
        Written::default()
    }

    /// Does what a program asks for by the name of the operation, on the screen that shows it. That screen wants the work
    /// for it as soon as it is there. What does nothing yet, or not with this, is a problem, and then nothing changes. While
    /// its code is on its way it is [`ProblemCode::Busy`], and [`App::loading`] says so.
    fn ask(&mut self, _: &Request<'_>, _: &mut Device<'_>) -> Result<Change, ProblemCode> {
        Err(ProblemCode::Unsupported)
    }

    /// For a program that gets the display. None when there is no room for it now.
    fn place_for_picture(&mut self) -> Option<Self::Picture> {
        None
    }

    /// Opens a screen by its name, such as "infrared.learn", or the one for a file.
    fn open(&mut self, _: &str, _: Option<&str>, _: &mut Device<'_>) -> Result<Change, ProblemCode> {
        Err(ProblemCode::Unsupported)
    }

    /// The same for a place with what it is about, such as a folder in the list of files.
    fn open_spot(&mut self, _: &Spot, _: &mut Device<'_>) -> Result<Change, ProblemCode> {
        Err(ProblemCode::Unsupported)
    }

    /// What a program opened last stays there. The next thing that it opens comes over it, and not in its place.
    fn keep(&mut self) {}

    /// Whether this is still open, also under something else.
    fn is_open(&self, place: Place) -> bool {
        place == self.place()
    }

    /// The program that opened this is done with it. It closes with what the program put over it, and stays where the
    /// person has something over it, or would lose something.
    fn close_for_program(&mut self, _: Place, _: &mut Device<'_>) -> Change {
        Change::Stay
    }

    /// Opens a place over what is there, for a key of the person that is not of a screen.
    fn go(&mut self, _: &Spot, _: &mut Device<'_>) -> Result<Change, ProblemCode> {
        Err(ProblemCode::Unsupported)
    }

    /// What waits for code that is on its way from the card, or stands in the place of what did not come. For as long as it
    /// is there [`App::stop`] is Back.
    fn loading(&self) -> Option<&Loading> {
        None
    }

    /// The code is there, or does not come. `is_let` is whether what the key allowed still counts. Without that, what it was
    /// to use only opens, and waits for a key.
    fn arrived(&mut self, _: Result<(), ProblemCode>, _is_let: bool, _: &mut Device<'_>) -> Change {
        Change::Stay
    }

    /// Whether all that closed has given its memory back, so that the next work finds the place where it stays. Until then
    /// it waits.
    fn is_clear(&mut self) -> bool {
        true
    }

    /// A mod that the screen opened needs the memory, so the code of all that is open goes, and the room of what is under
    /// the one that is on. That one stays as it is, and its work goes on, until [`App::gets_memory_back`].
    fn gives_memory(&mut self) {}

    /// The mod is gone. What is on waits for its code like anything else, so [`App::arrived`] comes right after this.
    fn gets_memory_back(&mut self, _now: u32) {}

    fn memory_is(&self) -> MemoryIs {
        MemoryIs::Here
    }

    /// Whether there is an area with this name.
    fn has(&self, _: &str) -> bool {
        false
    }

    /// The question that asks the person for this operation, when it needs one.
    fn question(&self, _: Operation) -> Option<&'static dyn Guest> {
        None
    }

    /// The settings that are of its areas and not of the device.
    fn options(&self) -> &dyn Groups {
        &NoOptions
    }

    /// See [`options::words`](crate::options::words).
    fn words_of(_: &str) -> Option<&'static Words>
    where
        Self: Sized,
    {
        None
    }

    fn options_mut(&mut self) -> Option<&mut dyn Groups> {
        None
    }

    /// Whether anything that is open would be lost with the device. See [`Area::is_unsaved`](crate::Area::is_unsaved).
    fn is_unsaved(&self) -> bool {
        false
    }

    /// Takes what a program brings for the work that it asked for and that goes on. [`App::work`] has it from then on.
    fn takes(&mut self, _: &Request<'_>) -> Option<Result<(), ProblemCode>> {
        None
    }

    /// What the last work gave, for the program that asked for it. Whoever answers it asks as soon as the work is over,
    /// because the screen may be gone after that.
    fn found(&self) -> Written<JobFound<'_>> {
        Written::default()
    }

    /// Answers an operation that only reads what an area that is open knows. It says whether there was anything to say.
    fn answer(&self, _: &Request<'_>, _: u32, _: &mut dyn FnMut(Written<Reply<'_>>)) -> bool {
        false
    }
}

/// What the shell needs to know about a screen.
#[derive(Clone, Copy)]
pub struct Nature {
    pub says: Says,
    /// When it goes on by itself, if it does. Work that goes on when something happens has none.
    pub end: Option<End>,
    /// The person looks at it without a key: work that will be over, however long it takes, or the clock on a table. So
    /// the light of the display stays on. To listen, or to use a badge, has no end.
    pub is_awaited: bool,
    /// What OK, Left and Right do right now is for the person alone, because it would let a program do more than they let
    /// it: the switch of a right, the row that takes away a pairing. A program that presses them is refused, and can still
    /// go to another row, but not to another answer of a question. A question of [`Says::Asking`] is that anyway. Back
    /// is a no, and that is for everyone.
    pub is_only_for_person: bool,
    /// The person leaves this open and does something else, such as to log in at a computer, so the device does not lock
    /// by itself. Unlike work that is awaited, it keeps no light on.
    pub stays_open: bool,
    /// The works that it wants one after the other are of one job, until the last of them is over: a file is opened, and
    /// then the device is what is in it. What the touch or the program let the first one do holds for the others too, so
    /// this is only for a screen that wants nothing but what was asked for.
    pub is_one_job: bool,
    /// It came by itself and may be there for nobody. Without a key for so long, in milliseconds, the device turns off,
    /// also when it locked before that.
    pub off_after: Option<u32>,
    /// The light for what stays on here without being work of this screen: a microphone, a button of a mouse, or the
    /// listening that these options lie over. No key ends it because it is on, so Back, the lock and the panel do what they
    /// always do. What the screen itself says comes first, and what it says once is said over this.
    pub keeps: Option<Signal>,
    /// The screen shows what a notice would say, or has to be seen without a break. Those wait until it is gone.
    pub keeps_notices: bool,
    /// It waits for a computer or a phone, and sends nothing before that is there. So the code that pairs one comes over it,
    /// also while it says that it sends, and it goes on waiting behind that: see [`Guest::pairs`](crate::Guest::pairs).
    pub is_meeting: bool,
    /// What it hears comes when nobody looks, so it goes on behind the lock when the person locks the device from here. It
    /// only listens: what sends, reads a card or saves stops there all the same.
    pub listens_locked: bool,
    /// How it is said, where that is more than the signal is for: somebody was paired, and not only "done".
    pub cue: Option<Cue>,
}

impl Nature {
    /// Nothing goes on, and it stays until the person leaves.
    pub const STILL: Self = Self {
        says: Says::Nothing,
        end: None,
        is_awaited: false,
        is_only_for_person: false,
        stays_open: false,
        is_one_job: false,
        off_after: None,
        keeps: None,
        keeps_notices: false,
        is_meeting: false,
        listens_locked: false,
        cue: None,
    };

    pub(crate) fn pattern(self) -> Option<Pattern> {
        if let Some(cue) = self.cue {
            return Some(cue.pattern());
        }
        match self.says {
            Says::Nothing => self.keeps.map(Signal::pattern),
            Says::Critical => Some(Signal::Working.pattern()),
            Says::Signal(signal) => Some(signal.pattern()),
            Says::SendingWhileHeld => Some(Signal::Sending.pattern()),
            Says::Asking => Some(ASKING),
        }
    }

    pub(crate) const fn is_at_work(&self) -> bool {
        self.says.is_at_work()
    }

    pub(crate) const fn is_sending(&self) -> bool {
        self.says.is_sending()
    }

    pub(crate) const fn goes_on(&self) -> bool {
        self.says.goes_on()
    }
}

/// What a screen says to who is not looking.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Says {
    Nothing,
    /// While it is [`Signal::Working`] or [`Signal::Sending`] the screen is at work, and Back stops it before it
    /// leaves. Sending only begins with an [`Action::sends`](oxiflipper_design::Action::sends) that the person did, and
    /// what sends once and is done with it is a [`Change::Sent`] instead.
    Signal(Signal),
    /// It sends for as long as OK stays down, as a gate does. It ends with [`Touch::Release`] or, when something else
    /// took the key, with [`App::stop`].
    SendingWhileHeld,
    /// Something that breaks when it stops halfway: the firmware is being written. No key does anything until it is
    /// over, neither the panel nor the lock comes over it, and [`Shell::happened`](crate::Shell::happened) takes
    /// nothing. Only [`Shell::went_on`](crate::Shell::went_on) and [`App::end`] get past it. Its screen says not to
    /// turn the device off. It does not begin while [`Shell::is_stopping`](crate::Shell::is_stopping).
    Critical,
    /// It asks for something that only the person can allow. No key from before answers it, and Back is no. A yes opens
    /// a screen that says so, because nothing else tells it from a no, and from a question that was taken back in time.
    Asking,
}

impl Says {
    pub(crate) const fn is_at_work(self) -> bool {
        self.is_sending() || matches!(self, Self::Signal(Signal::Working | Signal::Waiting) | Self::Critical)
    }

    pub(crate) const fn is_sending(self) -> bool {
        matches!(self, Self::Signal(Signal::Sending) | Self::SendingWhileHeld)
    }

    /// Something ends here when the person says so.
    pub(crate) const fn goes_on(self) -> bool {
        self.is_at_work() || matches!(self, Self::Asking)
    }
}

/// In milliseconds.
#[derive(Clone, Copy)]
pub enum End {
    /// Another picture comes, this long after the screen opened or this last happened on it, whatever the person does
    /// there. It does not come while a key is down, unless the screen is at work.
    Screen(u32),
    /// Only the mark of the last key goes, this long after the last [`Change`], when no key is down. The keys may
    /// change with it: see [`Change::Keys`].
    Mark(u32),
}

/// What a touch, the time or an event did.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Nothing, or something that does not start the [`Moment`](oxiflipper_design::Moment) again, such as a page that
    /// scrolled, or a number that is only news. It is wrong from an event when what OK acts on changed: a hold on its
    /// way would go on to the other thing.
    Stay,
    /// The same work got closer to its end: more of a card was read. Whatever moves on the picture goes on as well, and
    /// the display stays lit. So does a hold, when the picture says that it is for the same: as with [`Change::Stay`],
    /// what OK acts on has to be the same. This also goes for [`Change::Heard`].
    Progress,
    /// Another thing is selected, or was used, on the same screen. What was being sent is over.
    Moved,
    /// The same, and it gave one command, as a key of a remote does: see [`Shell::order`](crate::Shell::order).
    Sent,
    /// The keys do something else now, on the same screen. The one that is down has to be pressed again.
    Keys,
    /// What the person is about to accept is not what they gave, on the same screen: a name got a number because
    /// another thing has it. No key counts until there was time to see it, so the second half of a double tap accepts
    /// nothing.
    Corrected,
    /// Something came while the work goes on, on the same screen: a radio heard a remote. This is said once, over what
    /// the work says, and the [`Moment`](oxiflipper_design::Moment) goes on.
    Heard(Signal),
    /// A new screen. What was being sent on the one before is over.
    Opened,
    /// A screen from before.
    Returned,
}

impl Change {
    /// The person is told of a new screen, and not of one more step on the one they saw.
    pub(crate) const fn is_new(self) -> bool {
        matches!(self, Self::Opened | Self::Returned | Self::Keys)
    }
}
