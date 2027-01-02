// SPDX-License-Identifier: GPL-3.0-only

//! What an area of the device is: its place in the menu, its screens, its words, its settings, its work and what a
//! program can ask of it, in one definition. The keys, a paired agent, a shortcut and a script all go through it, so none
//! of them can be forgotten. How to add one is in docs/architecture/areas.md.

use core::fmt::Write as _;
use oxiflipper_stays::Stays;

use oxiflipper_design::{Canvas, Icon, Label, Line, Name, Status, Text, Touch};
use oxiflipper_ports::mods::is_for;
use oxiflipper_protocol::{
    Detail,
    oxi::{JobFound, Operation, ProblemCode, Reply, Request},
};

use crate::{
    app::{Change, Device, Nature, Wish},
    arrows::AtHome,
    beside::{Beside, Lasted, Lasting, Marks},
    condition::Condition,
    dolphin::Deed,
    door::{Door, Whole},
    favorites::{Favorites, Target},
    guests::{Arrival, Guest, Posed},
    leads::{Lead, PackedCard},
    options::{NoOptions, Options},
    sdcard::{CardTrouble, SdCard},
    settings::Settings,
    shown::{Known, Shown},
    words::{Both, Language, Spoken, Voice, Words},
    work::{NoWork, Told, Work},
};

/// What the rest of the device knows about an area without running it. The program has it as a [`PackedCard`].
#[derive(Clone, Copy)]
pub struct Card {
    /// The same in every language, and never another one: "infrared". The names of its screens begin with it.
    pub name: &'static str,
    pub title: Both,
    pub icon: Icon,
    pub is_in_menu: bool,
    /// What can be done with it without going through its screens: a shortcut, a script and a program open these by name.
    pub entries: &'static [Entry],
    /// The files that it opens, as [`is_for`] has them: ".ir", or "badusb/*.txt" for an end that means something only in
    /// one folder. One area has [`Kinds::ANY`] beside its own: it finds out by itself who opens what no other area does,
    /// or says [`Step::NotOpened`].
    pub files: &'static [&'static str],
    /// What a program can ask of it by name. Two areas may have the same one, each for its own files.
    pub operations: &'static [Operation],
    /// Those of [`Area::GUESTS`] that ask for an [operation](Guest::operation).
    pub guests: &'static [&'static dyn Guest],
}

/// A screen that can be opened from anywhere.
#[derive(Clone, Copy)]
pub struct Entry {
    /// The name of the screen: "learn".
    pub name: &'static str,
    /// What it is for. Nothing shows this yet, so it is not in the program.
    pub words: Both,
}

impl Card {
    /// Whether it opens this file.
    pub fn opens(&self, path: &str) -> bool {
        self.files.iter().any(|files| is_for(files, path))
    }
}

fn ends_with(path: &str, end: &str) -> bool {
    let (path, end) = (path.as_bytes(), end.as_bytes());
    path.len().checked_sub(end.len()).is_some_and(|start| path[start..].eq_ignore_ascii_case(end))
}

/// Where in the device something is, so that anything can lead there, and an area can begin again from there. It is a
/// value, because no area knows another one.
#[derive(Clone, PartialEq, Eq, Debug, Default, Stays)]
pub struct Spot {
    /// An area, "infrared", or one of its entries, "infrared.learn".
    pub screen: Text<32>,
    /// What it is about, such as the path of a folder or the name of a pairing. Empty when the screen says it all.
    pub about: Line,
    /// The row to begin on, in a list, when it is not the one that the screen begins on by itself.
    pub row: Option<usize>,
}

impl Spot {
    pub fn new(screen: &str) -> Self {
        Self { screen: Text::of(screen), about: Line::default(), row: None }
    }

    pub fn about(self, about: Line) -> Self {
        Self { about, ..self }
    }

    pub fn on_row(self, row: usize) -> Self {
        Self { row: Some(row), ..self }
    }
}

/// Where an area is to open, in its own words: a [`Spot`] of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct At<'a> {
    /// The name of one of the [`Entry`]s of its card. Empty for its first screen, as from the menu.
    pub entry: &'a str,
    pub about: &'a str,
    /// The list may be shorter by now.
    pub row: Option<usize>,
}

impl<'a> At<'a> {
    pub const START: Self = Self::entry("");

    pub const fn entry(entry: &'a str) -> Self {
        Self { entry, about: "", row: None }
    }
}

/// What to open an area for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum To<'a> {
    Screen(At<'a>),
    /// A file that its card says it opens.
    File(&'a str),
    /// The same file, to use or to send it at once: the key that opens this said so. The area opens where it does that,
    /// and goes back by itself when it is over. One that cannot does not open.
    Use(&'a str),
    /// Something for another area, which waits for the [`Answer`]. One area does each kind for all of them, and the others
    /// do not open.
    Errand(&'a Errand),
}

/// What one area does for all of them. What comes back is a [`Returned::Answer`], or [`Returned::Left`] when the person
/// left things as they were.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the paths in")]
pub enum Errand {
    /// The person picks a file, which is an [`Answer::Path`], or a folder: [`Answer::Folder`].
    Pick(Pick),
    /// The person picks one of the mods, or a script among them: [`Answer::Picked`].
    PickMod,
    /// Asks before it does it, and then says how it went: [`Answer::Trashed`], [`Answer::Deleted`] or
    /// [`Answer::NotDone`]. So the area that wants it has no question and no result of its own.
    Delete(Thing),
    /// The same for a mod, by the path of its file. Its own files go with it, and only its area knows which they are.
    /// [`Answer::NotDone`] without a question says that nobody knows the mod.
    DeleteMod(Line),
    /// Gives it another name: [`Answer::Path`] is the new one.
    Name(Thing),
    /// Puts it in another folder: [`Answer::Path`] is where it is now.
    Place(Thing),
    /// Shows all that is known about the file. There is no answer.
    Details(Thing),
}

/// Something of the person's on the card.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Thing {
    pub path: Line,
    /// As the person knows it: "TV da sala".
    pub name: Line,
    /// The ends of the names of all its files, when there is more than one: `[".nfc", ".shd"]`. The path has one of
    /// them, and the others are beside it. They go, stay and come back together.
    pub parts: Kinds,
}

/// What an area lets the person pick on the card.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Pick {
    /// What it is for: "Which remote".
    pub title: Title,
    pub files: Kinds,
    /// Whether it can be a folder.
    pub takes_folder: bool,
    /// Where to begin: a folder, which Back leaves, or one of these files. That one is selected in its folder, and Back
    /// goes up to the folder of its area, such as `/ext/infrared`.
    pub folder: Line,
    /// A file that is of one of these kinds and nothing to pick, such as one that the area itself keeps there. Empty for
    /// none.
    pub without: Line,
    /// What the person can do when there is nothing to pick. Without it the list says which files it looks for.
    pub empty: Option<Words>,
}

impl Pick {
    /// One file, and any of these.
    pub fn new(title: Title, files: Kinds, folder: Line) -> Self {
        Self { title, files, takes_folder: false, folder, without: Line::default(), empty: None }
    }
}

/// What a screen is called.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the name in")]
pub enum Title {
    Ours(Words),
    /// From somebody else, such as a script, so that nobody takes it for our words.
    Theirs(Line),
}

impl Title {
    pub fn ours(words: impl Into<Words>) -> Self {
        Self::Ours(words.into())
    }

    pub fn label(&self, language: Language) -> Label<'_> {
        match self {
            Self::Ours(words) => words.of(language).into(),
            Self::Theirs(name) => Name(name.as_str()).into(),
        }
    }
}

/// The ends of the names of files, each with its dot. A script brings its own while it runs.
#[derive(Clone, PartialEq, Eq, Debug, Default, Stays)]
pub struct Kinds(Text<64>);

impl Kinds {
    /// The end of any name.
    pub const ANY: &'static str = "*";

    /// No file at all, for who wants a folder.
    pub fn none() -> Self {
        Self::default()
    }

    /// Those that an area says itself, which fit.
    pub fn of(ends: &[&str]) -> Self {
        let all = Self::new(ends);
        debug_assert!(all.is_some(), "one of {ends:?} is no end of a name, or they are too many");
        all.unwrap_or_default()
    }

    /// Nothing when they do not fit, or when one of them is no end of a name.
    pub fn new(ends: &[&str]) -> Option<Self> {
        let mut all = Text::default();
        for end in ends {
            if end.is_empty() || end.contains(char::is_whitespace) {
                return None;
            }
            if !all.as_str().is_empty() {
                all.write_str(" ").ok()?;
            }
            all.write_str(end).ok()?;
        }
        Some(Self(all))
    }

    pub fn all(&self) -> impl Iterator<Item = &str> + Clone {
        self.0.as_str().split_ascii_whitespace()
    }

    /// Whether a file with this name is one of them.
    pub fn have(&self, name: &str) -> bool {
        self.all().any(|end| end == Self::ANY || ends_with(name, end))
    }
}

/// What an area has at hand when something is done in it.
pub struct Around<'a, 'b, O> {
    pub options: &'a mut O,
    device: &'a mut Device<'b>,
    pub now: u32,
    cards: &'static [PackedCard],
}

impl<'a, 'b, O> Around<'a, 'b, O> {
    pub fn new(options: &'a mut O, device: &'a mut Device<'b>, cards: &'static [PackedCard]) -> Self {
        Self { options, now: device.now, device, cards }
    }

    /// Those of the device.
    pub const fn settings(&self) -> &Settings {
        self.device.settings
    }

    /// Only an area about the device itself changes them.
    pub const fn change_device(&mut self) -> &mut Settings {
        self.device.settings
    }

    pub const fn favorites(&mut self) -> &mut Favorites {
        self.device.favorites
    }

    /// The rows of the main menu, the arrows and the dolphin.
    pub const fn home(&mut self) -> &mut AtHome {
        self.device.home
    }

    /// What was at `from` is at `to` now, with all that is in it. Whoever renames something, or puts it in another folder,
    /// says so here, and what led to it leads there: the favorites, the main menu and the arrows. When one of the lists
    /// cannot take it, its row says that the thing is gone.
    pub fn has_moved(&mut self, from: &Line, to: &Line, is_folder: bool) {
        for list in [&mut *self.device.favorites, &mut self.device.home.menu] {
            let _ = list.moved(from, to, is_folder);
        }
        self.device.home.arrows.moved(from.as_str(), to.as_str());
    }

    /// There is none while nobody knows how the device is.
    pub const fn condition(&self) -> Option<&Condition> {
        self.device.condition
    }

    /// There is none while nobody said how it is.
    pub const fn card(&self) -> Option<SdCard> {
        self.device.card
    }

    /// The person did this, or a program for them. Whoever does it says so once it was done, and not when it begins. What
    /// it is worth is for the dolphin to know.
    pub fn did(&mut self, deed: Deed) {
        let clock = self.device.condition.map_or(0, |condition| condition.clock);
        self.device.home.dolphin.did(deed, clock);
        if let Deed::Saved(group) = deed {
            self.device.home.saved = Some(group);
        }
    }

    /// Whether this device has a screen: "infrared.learn". What leads nowhere is not shown.
    pub fn has(&self, screen: &str) -> bool {
        has(self.cards, screen)
    }

    /// The area of a screen that only its name is known of, such as one from a file.
    pub fn area_of(&self, screen: &str) -> Option<&'static PackedCard> {
        area_of(self.cards, screen)
    }

    /// What the device does over every screen, once this touch is over.
    pub const fn asks(&mut self, wish: Wish) {
        self.device.asks(wish);
    }

    /// What the person says to its own work, which goes on and asked for this: see [`Shell::lets`](crate::Shell::lets). A
    /// yes is only one when the picture said so: it `commits` or `sends`.
    pub const fn lets(&mut self, is_yes: bool) {
        *self.device.lets = Some(is_yes);
    }

    /// Turns one that [lasts](Beside::lasts) on or off. It only counts as the answer to a touch, and what turns one on
    /// `sends` or `commits` on the picture. What a program turned on is the person's when they turn it on, too.
    pub fn turns(&mut self, beside: Beside, is_on: bool) {
        debug_assert!(beside.lasts(), "it goes on for as long as an area wants it");
        *self.device.turns = Some((beside, is_on));
    }

    pub const fn is_on(&self, beside: Beside) -> bool {
        self.device.goes.is_on(beside)
    }

    /// Whether something does it at this moment. One that is on can still wait for what it needs, and one that was turned
    /// off takes a moment to end.
    pub const fn is_at_work(&self, beside: Beside) -> bool {
        self.device.goes.is_at_work(beside)
    }

    /// The work cannot save under a name that something has, and in the same folder nothing has this one. A program that
    /// asked for it gets that with [`ProblemCode::Exists`], where the person has a screen that offers it. It is said by the
    /// end of the work: see [`Shell::take_detail`](crate::Shell::take_detail).
    pub fn is_free(&mut self, name: &str) {
        self.device.explain(Detail::FreeName(name));
    }

    /// The same for [`ProblemCode::Busy`]: who has what the work needs, as the person knows it.
    pub fn is_held_by(&mut self, who: &str) {
        self.device.explain(Detail::HeldBy(who));
    }

    /// Why what a program asked for does not begin, for [`Area::ask`] and [`Area::does`] to give.
    pub fn refuses(&mut self, wrong: Wrong) -> ProblemCode {
        self.device.refuses(wrong)
    }

    /// The areas that the menu shows, in its order.
    pub fn menu(&self) -> impl Iterator<Item = &'static PackedCard> + Clone + use<O> {
        menu(self.cards)
    }
}

/// A picture behind something else to read. It fills the canvas it gets, which upright is the part over the words.
pub trait Backdrop {
    fn draw(&self, canvas: &mut Canvas<'_>);
}

/// What is wrong with what a program asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Wrong {
    pub(crate) code: ProblemCode,
    pub(crate) detail: Option<Detail<'static>>,
}

impl Wrong {
    /// This value makes no sense. It has the name that its field has in the definitions: "frequency_hz".
    pub const fn value(name: &'static str) -> Self {
        Self { code: ProblemCode::Invalid, detail: Some(Detail::WrongValue(name)) }
    }

    /// There is no room for this value.
    pub const fn too_long(name: &'static str) -> Self {
        Self { code: ProblemCode::TooLong, ..Self::value(name) }
    }

    /// The person turned the sound off. Nobody refused the program, and another setting would let it.
    pub const SOUND_OFF: Self = Self { code: ProblemCode::Silent, detail: Some(Detail::SoundOff) };
    pub const VIBRATION_OFF: Self = Self { code: ProblemCode::Silent, detail: Some(Detail::VibrationOff) };
}

impl From<ProblemCode> for Wrong {
    fn from(code: ProblemCode) -> Self {
        Self { code, detail: None }
    }
}

/// What an area has at hand when it is shown.
pub struct Sight<'a, O> {
    pub options: &'a O,
    pub settings: &'a Settings,
    pub favorites: &'a Favorites,
    known: Known<'a>,
    cards: &'static [PackedCard],
}

impl<'a, O> Sight<'a, O> {
    pub const fn new(
        options: &'a O,
        settings: &'a Settings,
        favorites: &'a Favorites,
        known: Known<'a>,
        cards: &'static [PackedCard],
    ) -> Self {
        Self { options, settings, favorites, known, cards }
    }

    /// Whether this goes on now, whoever began it.
    pub const fn is_on(&self, beside: Beside) -> bool {
        self.known.goes.is_on(beside)
    }

    /// See [`Around::is_at_work`].
    pub const fn is_at_work(&self, beside: Beside) -> bool {
        self.known.goes.is_at_work(beside)
    }

    /// There is none while nobody knows how the device is.
    pub const fn condition(&self) -> Option<&'a Condition> {
        self.known.condition
    }

    /// There is none while nobody said how it is.
    pub const fn card(&self) -> Option<SdCard> {
        self.known.card
    }

    /// The marks of the line at the top, for [`Sight::status`].
    pub fn marks(&self) -> Marks {
        self.known.marks(self.settings)
    }

    /// The line at the top, for a screen that wants more in it than the marks, which are on all of them.
    pub fn status<'m>(&self, marks: &'m Marks) -> Option<Status<'m>>
    where
        'a: 'm,
    {
        self.known.status(self.settings, marks)
    }

    /// The rows of the main menu, the arrows and the dolphin.
    pub const fn home(&self) -> &'a AtHome {
        self.known.home
    }

    /// Whether this device has a screen: "infrared.learn". What leads nowhere is not shown.
    pub fn has(&self, screen: &str) -> bool {
        has(self.cards, screen)
    }

    /// The area of a screen that only its name is known of, such as one from a file.
    pub fn area_of(&self, screen: &str) -> Option<&'static PackedCard> {
        area_of(self.cards, screen)
    }

    /// In the language of the person.
    pub fn say(&self, words: impl Spoken) -> &'a str {
        words.within(self.known.voice)
    }

    pub const fn voice(&self) -> Voice<'a> {
        self.known.voice
    }

    /// For one row of a list: see [`Voice::lend`].
    pub fn lend(&self, mut to: impl FnMut(&Sight<'_, O>)) {
        self.known.voice.lend(|voice| to(&Sight { known: Known { voice, ..self.known }, ..*self }));
    }

    pub const fn language(&self) -> Language {
        self.settings.language
    }

    /// The areas that the menu shows, in its order.
    pub fn menu(&self) -> impl Iterator<Item = &'static PackedCard> + Clone + use<O> {
        menu(self.cards)
    }
}

pub(crate) fn has(cards: &[PackedCard], screen: &str) -> bool {
    let (area, entry) = screen.split_once('.').unwrap_or((screen, ""));
    cards.iter().any(|card| card.name() == area && card.has(entry))
}

fn area_of(cards: &'static [PackedCard], screen: &str) -> Option<&'static PackedCard> {
    let (area, _) = screen.split_once('.').unwrap_or((screen, ""));
    cards.iter().find(|card| card.name() == area && !area.is_empty())
}

fn menu(cards: &'static [PackedCard]) -> impl Iterator<Item = &'static PackedCard> + Clone {
    cards.iter().filter(|card| card.is_in_menu())
}

/// What came of a touch, the time or a work.
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the paths in")]
pub enum Step {
    Here(Change),
    /// Back from its first screen, to whoever opened it.
    Leave,
    /// The same, with what came of the [`Errand`] that it was opened for.
    Give(Answer),
    /// It cannot be what it was opened for after all, and whoever opened it hears [`Returned::NotOpened`].
    NotOpened(ProblemCode),
    /// Another area comes over this one, which hears with [`Area::returned`] what came of it. Nothing may go on here.
    /// It only comes of a touch or of an [`Answer`], because nothing opens over what the person sees by itself.
    Go(Route),
    /// The same for what comes by itself, and only from an area that gave its display away, once whoever had it says where
    /// the person goes from there. It is their key that ends a mod with another screen after it. The first screen does it
    /// too, once at each start and before anything was done there: with what an update left to tell.
    Led(Route),
    /// This area is done, and another one takes its place: after a save, the list that the thing is in now. It may come by
    /// itself, because the person sees where it leads. Whoever came here from another area goes back to that one when the
    /// way is to the first screen.
    Instead(Route),
    /// The card is in the way of what goes on here. A screen that is the same for all areas says so, over this one, until
    /// the card is there again or the person leaves. See [`CardTrouble::of`].
    Card(CardTrouble),
}

impl From<Change> for Step {
    fn from(change: Change) -> Self {
        Self::Here(change)
    }
}

/// The way to another area. No area knows another one, so it only says what it wants.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the paths in")]
pub enum Route {
    Spot(Spot),
    /// To the area that opens this file.
    File(Line),
    /// The same, and it is used or sent at once. The picture has to say that this key sends, and what: the yes of the
    /// person goes along with it.
    Use(Line),
    Errand(Errand),
}

impl Route {
    /// To an area, or to one of its entries: "infrared.learn".
    pub fn to(screen: &str) -> Self {
        Self::Spot(Spot::new(screen))
    }
}

/// What came of an [`Errand`]. The person saw it already.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the path in")]
pub enum Answer {
    Yes,
    /// Of the file that they picked, or where the thing is now.
    Path(Line),
    /// The folder that they picked.
    Folder(Line),
    /// What a favorite, a row of the menu or an arrow leads to.
    Picked(Target),
    /// It is in the trash, under this number, and can come back.
    Trashed(u32),
    Deleted,
    /// They wanted it, and it did not work.
    NotDone(ProblemCode),
}

/// What came of a [`Step::Go`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Returned<'a> {
    /// The person came back, and nothing is another than before. This is also what comes after something that a program
    /// opened over the area, which it did not ask for.
    Left,
    Answer(&'a Answer),
    /// It did not open. [`ProblemCode::NotFound`] is for what this device does not have, and
    /// [`ProblemCode::TooManyOpen`] for when there is no room for it, with all
    /// that can make room gone already: [`common::TOO_MANY`](crate::words::common::TOO_MANY) says so. When its code does
    /// not come from the card, a screen of the shell says that, and this is [`Returned::Left`].
    NotOpened(ProblemCode),
}

/// One area, and where the person is in it. The value is the whole of it: it is made when the area opens and is gone
/// when the person leaves.
///
/// Everything here is asked by the shell, which has the rules that no screen can forget. What each method is for is what
/// it is for in an [`App`](crate::App).
/// Its [`Default`] is what it is before anything opened in it: whatever it shows then is never seen.
pub trait Area: Default + Stays + Sized {
    const CARD: Card;

    /// Its screens that come by themselves.
    const GUESTS: &'static [&'static dyn Posed] = &[];

    /// How many parts its code is in: see [`Area::code`].
    const PARTS: u8 = 1;
    /// The part that stays in the program where the others come from the card. It is for the screens that are on while what
    /// they are about has the memory that their code would go to.
    const RESIDENT: Option<u8> = None;
    /// What leads to it that its card does not say, and to which part. What nobody names leads to the first one.
    const LEADS: &'static [(Lead, u8)] = &[];
    /// The operations that can end in another part than the one that they lead to. Every part has what writes what they
    /// found.
    const ENDS_ELSEWHERE: &'static [Operation] = &[];
    /// The operations that [`Area::is_meant`] looks at. Every part has what reads them.
    const IN_HAND: &'static [Operation] = &[];
    /// The operations that [`Area::answer`] has an answer for. Every part has what writes it.
    const ANSWERS: &'static [Operation] = &[];
    /// The operations that [`Area::does`] has a work for. What reads them is always in the program.
    const DOES: &'static [Operation] = &[];
    type Options: Options + Default + Stays;
    /// What its screens want done. [`NoWork`] when there is nothing.
    type Work: Work + Stays;
    /// What its work finds, as values: a screen never waits for a pin.
    type Found: Stays;
    /// What its works keep for the next one and is too large for a screen: the timings of a signal that was heard, until
    /// it is sent or saved. Only what is whole counts in there, because a work can be over at any time. Whoever does the
    /// work borrows it, and each area that opens gets an empty one of its own size. See
    /// [`System::lend`](crate::System::lend). It is `()` when there is nothing.
    type Held: Default + Stays;

    /// The part of the code that has the screen that is on. Any part of the area can be asked, so it only looks at
    /// which screen that is. To go to a scene of another part is to put that scene in the area, and the code comes by itself.
    fn part(&self) -> u8 {
        0
    }

    /// Back, while the code of the screen that is on is on its way or does not come: puts the screen back that led to it,
    /// and says whether there is one. So the person is where they were, and nothing in here is lost. The part that led there
    /// is asked, and it is only for an area that is in parts. When it says no, Back waits for the code, and leaves the area
    /// when that does not come and nothing in here [is unsaved](Area::is_unsaved).
    fn retreat(&mut self, _: &mut Around<'_, '_, Self::Options>) -> bool {
        false
    }

    /// The code of a part, where all of it is in the program. An area that is not cut has only one, and says nothing here.
    fn code(_part: u8) -> &'static dyn Door<Self> {
        &Whole
    }

    /// The code of all parts as one, for a program that has it in flash. What more than one part needs is there once then,
    /// and with [`Area::code`] of each it is in there as often as there are parts. An area with none is taken by its parts.
    fn whole_code() -> Option<&'static dyn Door<Self>> {
        None
    }

    /// Opens in its own room, or gives nothing when it does not have this, as when a file is not what its name says. It is
    /// as its [`Default`] then, so this only sets what is another than there. The room is gone when it gives nothing. Only
    /// the first screen of the device is as the person left it: it begins anew, or stays as it was when it gives nothing.
    fn open(&mut self, to: To<'_>, around: &mut Around<'_, '_, Self::Options>) -> Option<()>;

    fn nature(&self) -> Nature {
        Nature::STILL
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Self::Options>);

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Self::Options>) -> Step;

    fn end(&mut self, _: &mut Around<'_, '_, Self::Options>) -> Step {
        Change::Stay.into()
    }

    fn stop(&mut self, _: &mut Around<'_, '_, Self::Options>) -> Step {
        Change::Stay.into()
    }

    fn work(&self) -> Option<Self::Work> {
        None
    }

    /// This work begins now. It may have begun before: when something came over the screen it was over there, and it
    /// begins from its start when the screen is on again. So whatever the work gives again goes away here, such as the
    /// first files of a folder. What it gives only once stays, such as a key that was learned.
    fn begins(&mut self, _: &Self::Work) {}

    fn heard(&mut self, _: &Self::Work, _: Told<Self::Found>, _: &mut Around<'_, '_, Self::Options>) -> Step {
        Change::Stay.into()
    }

    /// A work of this screen that nobody wants any more is over: Back stopped it, or `job.stop`. `done` is what it said last
    /// of how far it was, and it counts what still went out after [`Area::stop`]. It only comes while the area is on.
    fn stopped(&mut self, _: &Self::Work, _done: u32, _: &mut Around<'_, '_, Self::Options>) -> Step {
        Change::Stay.into()
    }

    /// What goes on beside the screen for as long as this wants it, also under its own options and under another area: a
    /// radio that listens, a GPS. It at most listens. Behind the panel and the lock it pauses. What it finds comes to
    /// [`Area::heard`], and an area that is under another one only changes its own state then.
    fn beside(&self, _: Beside) -> Option<Self::Work> {
        None
    }

    /// What is behind the words of the lock, when the person wants something there. Only the first screen is asked, because
    /// it is always open. What makes it move is its work for [`Beside::Lock`].
    fn backdrop(&self) -> Option<&dyn Backdrop> {
        None
    }

    /// What a [`Beside`] that [lasts](Beside::lasts) does while it is on, whether the area is open or not. Another setting
    /// gives another value. One area has each of them, and says with the next three what it is among its own.
    fn lasting(_: Beside, _: &Self::Options) -> Option<Lasting> {
        None
    }

    /// It as a work of this area. There is none for what another one has.
    fn work_of(_: &Lasting) -> Option<Self::Work> {
        None
    }

    fn found_of(_: Lasted) -> Option<Self::Found> {
        None
    }

    /// And the other way. There is none for what only another work finds.
    fn lasted_of(_: &Self::Found) -> Option<Lasted> {
        None
    }

    /// What one that lasts says, whether this area is open or not, and also after somebody turned it off. Its options keep
    /// what is to be known of it. An area that is open hears the same with [`Area::heard`] after this. Where no screen of it
    /// changed with that, what this gives comes to the person by itself.
    fn lasted(_: &Lasting, _: Told<&Self::Found>, _: &mut Self::Options, _now: u32) -> Option<Arrival> {
        None
    }

    /// The card went in or out, on every area that is open. The screens for that come by themselves with [`Step::Card`], so
    /// this is for what the area keeps, such as how much room there was. Under another area only its own state may change.
    fn sd_card(&mut self, _: SdCard, _: &mut Around<'_, '_, Self::Options>) -> Step {
        Change::Stay.into()
    }

    /// A program changed the favorites, the menu or the arrows, on every area that is open. Under another area only its own
    /// state may change.
    fn lists_changed(&mut self, _: &mut Around<'_, '_, Self::Options>) -> Step {
        Change::Stay.into()
    }

    /// The person wants once more what the card did not let this do. The work that writes begins with this key.
    fn again(&mut self, _: &mut Around<'_, '_, Self::Options>) -> Step {
        Change::Returned.into()
    }

    /// The area is on again, after another one was over it. One that goes to a file or lets the person pick has to have an
    /// answer for each [`Returned`]: whether something opens is not for it to know.
    fn returned(&mut self, with: Returned<'_>, _: &mut Around<'_, '_, Self::Options>) -> Step {
        debug_assert!(!matches!(with, Returned::NotOpened(_)), "nothing says so to the person");
        Change::Returned.into()
    }

    /// Whether something in here would be lost with it, and does not come again when somebody asks for it: a remote that
    /// was learned, a card that was read, a text that was typed. No program closes the area then, and neither does Back
    /// where the code does not come. A part is asked for it also about a scene of another one that it led to.
    fn is_unsaved(&self) -> bool;

    /// Where to begin this again so that the person finds it as it is now, or nothing when there is no such place. There is
    /// room for only a few areas. When one more opens, the lowest one makes room, and opens again on the way back. One that
    /// has nothing to say here, or [is unsaved](Area::is_unsaved), is on the card as it was until then.
    fn fold(&self) -> Option<Spot> {
        None
    }

    /// One of the operations of its card. The area opens where its screen shows that, with the same work as if the person
    /// had gone there, and in the same way as with [`Area::open`]. [`Around::refuses`] tells the program which value is
    /// wrong.
    fn ask(&mut self, _: &Request<'_>, _: &mut Around<'_, '_, Self::Options>) -> Result<(), ProblemCode> {
        Err(ProblemCode::Unsupported)
    }

    /// Whether this request, which names no card, key or file, means the one that is in hand here: the last one that was read.
    /// The part that does the operation is asked for it then with [`Area::ask`], in the room as it is, and goes on with that
    /// one. When no part of the area is there, that one comes first and is asked this too.
    fn is_meant(&self, _: &Request<'_>) -> bool {
        false
    }

    /// The work for an operation of its card that has no screen: whatever is open stays open. Without one the operation
    /// opens this area with [`Area::ask`]. It never sends, and nothing [critical](oxiflipper_protocol::oxi::Effect::Critical)
    /// goes on where nobody sees it.
    fn does(_: &Request<'_>, _: &mut Around<'_, '_, Self::Options>) -> Option<Result<Self::Work, ProblemCode>> {
        None
    }

    /// The last thing that such a work found, for the program.
    fn gave(_: &Self::Found) -> Option<JobFound<'_>> {
        None
    }

    /// Takes what a program brings for the work that it asked for and that goes on, such as bytes for the port that is
    /// open. [`Area::work`] has it from then on. There is no answer when this work has no use for the request.
    fn takes(&mut self, _: &Request<'_>) -> Option<Result<(), ProblemCode>> {
        None
    }

    /// What the last work gave, for the program that asked for it. Whoever answers it asks as soon as the work is over,
    /// because the screen may be gone after that.
    fn found(&self) -> JobFound<'_> {
        JobFound::Unknown
    }

    /// Answers an operation that only reads what this area knows while it is open, on whatever screen. The
    /// number is the time now. It says whether there was anything to say.
    fn answer(&self, _: &Request<'_>, _: u32, _: &mut dyn FnMut(Reply<'_>)) -> bool {
        false
    }

    /// Gives each of its screens with made-up things in it, for the pictures of the documentation and the checks that go
    /// over all of them. The words say what is special about it, such as "empty", or are empty.
    fn scenes(give: &mut dyn FnMut(&'static str, Self));

    /// The same for a screen that looks different when the person chose something else in the settings of the area.
    fn scenes_with(_: &mut dyn FnMut(&'static str, Self, Self::Options)) {}
}

/// An area that is not begun. The device shows nothing of it.
#[derive(Default, Stays)]
pub struct Planned;

impl Area for Planned {
    const CARD: Card = Card {
        name: "",
        title: Both("", ""),
        icon: Icon::Warning,
        is_in_menu: false,
        entries: &[],
        files: &[],
        operations: &[],
        guests: &[],
    };
    type Options = NoOptions;
    type Work = NoWork;
    type Found = NoWork;
    type Held = ();

    fn open(&mut self, _: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<()> {
        None
    }

    fn show(&self, _: &mut Shown<'_>, _: &Sight<'_, NoOptions>) {}

    fn touch(&mut self, _: Touch, _: bool, _: &mut Around<'_, '_, NoOptions>) -> Step {
        Step::Leave
    }

    fn is_unsaved(&self) -> bool {
        false
    }

    fn scenes(_: &mut dyn FnMut(&'static str, Self)) {}
}
