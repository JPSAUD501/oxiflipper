// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Drawing, Fact, LONGEST, Line, Signal, Touch, Turn, View};

use crate::{
    About, Battery, Clock, Command, Device, Family, Files, Hardware, Language, Naming, News, Next, Part, Random,
    Rights, Scene, Shipped, Sound, Stroke, Through, Typed, Units, signal::Pulse,
};

/// An external app. Its state is all it has: no heap, and nothing of the device.
///
/// A held Back never gets here: it opens the panel of the firmware. A short one goes to [`App::back`].
pub trait App: Sized {
    const ABOUT: About;
    /// What it asks the person for. An app that only has screens and files of its own asks for nothing.
    const RIGHTS: Rights = Rights::NONE;
    /// What of the hardware it may use and does not. Then nothing of that is in its program, its news neither. An app that
    /// only types with [`Ask::Type`] names [`Part::Usb`] and [`Part::Bluetooth`] here.
    const UNUSED: &'static [Part] = &[];
    /// Its picture in the list of apps, 9 by 9 dots, drawn as docs/design/app-icons.md says. An app of somebody else may
    /// have none, and then it has that of its [`Group`](crate::Group). Each of ours has one, which `crates/apps` checks.
    const ICON: Option<Drawing<'static>> = None;
    /// The files that the person can open with it: `.wav` for all that end so, or `subghz/playlist/*.txt` for those in this
    /// folder of the card and in its folders. Files and the areas offer the app for them, and it gets the one that was
    /// chosen in [`App::open`].
    const OPENS: &'static [&'static str] = &[];
    /// A file of Momentum's app from before it had a folder.
    const OLD_FILE: Option<OldFile> = None;
    /// How many bytes it has in [`With::room`], for what is too large to be a part of its state, such as an archive that is
    /// unpacked. They count as its memory, so an app that is too large for what is free does not open.
    const ROOM: usize = 0;
    /// Every screen it has, and each one again when it is empty, too full or went wrong.
    const SCENES: &'static [Scene];
    /// The files that come with it, which are not in memory while it runs.
    const FILES: &'static [Shipped] = &[];
    /// What a person can type in the terminal for it, with [`Right::Terminal`](crate::Right::Terminal). The line comes as a
    /// [`News::Command`](crate::News::Command), without the word. When the app is not open, the device opens it for that one
    /// line, with no screen, and closes it when it is [`done`](crate::Terminal::done) or the person pressed Ctrl+C. There
    /// nobody presses a key, so nothing begins that takes one.
    const COMMAND: Option<Command> = None;
    /// Whether a program that the person paired can open it and lead it: see [`Leader`](crate::Leader). The device refuses
    /// that for every other app.
    const IS_LED: bool = false;

    /// What it is before it opens, for an app that keeps more than a few kilobytes, together with [`App::begin`].
    ///
    /// Whatever [`App::open`] gives back is on the stack before it is in its place, two or three times over, and that stack
    /// is a part of the app's memory for as long as it is open. This is in its place from the start.
    const CLOSED: Option<Self> = None;

    /// `file` is one that the person chose elsewhere, to open with this app. Its name starts with `/`.
    ///
    /// An app has this one, or [`App::CLOSED`] and [`App::begin`].
    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        const { assert!(is_closed_known::<Self>(), "an app has `open`, or `CLOSED` and `begin`") };
        let Some(mut app) = Self::CLOSED else { unreachable!() };
        app.begin(file, with);
        app
    }

    /// Opens the app that [`App::CLOSED`] is, with the file of [`App::open`]. It is called once, before anything else.
    fn begin(&mut self, _file: Option<&str>, _with: &mut With<'_>) {}

    /// Comes once, right after [`App::open`] and before anything is shown, when the state is in its place. What fills a
    /// large state belongs here: what `open` changes in it before it gives it back is in memory twice.
    fn opened(&mut self, _file: Option<&str>, _with: &mut With<'_>) {}

    /// Gives what is on the screen to `show`, once. It may be asked at any time, so it changes nothing.
    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>));

    /// `is_ok` is whether the touch does what the picture says OK does. On a
    /// [`Content::Drawing`](oxiflipper_design::Content::Drawing) the picture says nothing, so it never is.
    ///
    /// While [`App::is_playing`] the keys come in another way, which it says.
    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change;

    /// Whether the keys belong to a game right now. Everywhere else a short OK is only known as it comes up, and
    /// nothing says that an arrow did. While this is true each key but Back is by itself, OK like the arrows, and
    /// several of them at once: a [`Touch::Press`] as it goes down, a [`Touch::Repeat`] for as long as it stays there,
    /// and a [`Touch::Release`] as it comes up. A key from before the game began or stopped says nothing until it is
    /// pressed again, so whoever keeps in mind that a key is down forgets it as the game goes on.
    fn is_playing(&self) -> bool {
        false
    }

    /// One step back. None is that there is nothing to go back to, and then the app closes.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change>;

    /// What came of a [`Change::Ask`]. The screen that asked is on again.
    fn answered(&mut self, _answer: Answer<'_>, _with: &mut With<'_>) -> Change {
        Change::Returned
    }

    /// When [`App::wake`] is next, by the clock of [`With::now`]. One that is over is now.
    ///
    /// Work that takes longer than a moment is done like this, a piece in each `wake`, with "now" here until it is done.
    /// Between two pieces the keys and the display have their turn, which is 10 ms. So a piece takes about 30 ms, or one
    /// call of [`Files`]: a shorter one waits more than it works, and with a longer one a key feels late.
    /// [`Change::Progress`] shows how far it is, and [`App::back`] stops it.
    fn wakes(&self) -> Option<u32> {
        None
    }

    /// The time that [`App::wakes`] said is there, or it is a little late. With `now` the app knows how much.
    ///
    /// It comes also while something of the firmware covers the screen, a question of the app too, so a timer rings and
    /// long work is done. Under a question of the app [`Change::Says`] gets to the person at once, and so it does behind the
    /// lock. Under the panel they hear it as they close it. The rest is there when they are back, a [`Change::Ask`] too.
    fn wake(&mut self, _with: &mut With<'_>) -> Change {
        Change::Stay
    }

    /// Gives the next samples of the stream that [`Sound::stream`] began, and says how many: as many as `into` has room
    /// for, which is [`SAMPLES`](crate::SAMPLES), or fewer when this is the end. An app that is late is silence for that
    /// long, and not the end. It is asked a little before they are heard, so it changes nothing on the screen.
    fn samples(&mut self, _into: &mut [i16], _with: &mut With<'_>) -> usize {
        0
    }

    /// Gives what is typed for an [`Ask::Type`], from this stroke on, and says how many: as many as `into` has room for,
    /// which is at most [`STROKES`](crate::STROKES), or fewer when this is the end. It is asked while the ones before
    /// are typed, and may be asked for the same again.
    fn strokes(&mut self, _from: u32, _into: &mut [Stroke], _with: &mut With<'_>) -> usize {
        0
    }

    /// What came of the [`Hardware`] that the app uses. As [`App::wake`], it comes also while something of the firmware
    /// covers the screen, and not behind the lock.
    fn news(&mut self, _news: News<'_>, _with: &mut With<'_>) -> Change {
        Change::Stay
    }

    /// Gives the next marks and pauses of the signal that [`SubGhz::send_made`](crate::SubGhz::send_made) or
    /// [`Infrared::send_made`](crate::Infrared::send_made) began on this part, and says how many: up to as many as `into`
    /// has room for, which is at most [`MADE`](crate::MADE). None is the end, and once they are all out it is
    /// [`News::Ended`]. A mark is high, and two of the same level in a row are one that is longer.
    ///
    /// It is asked again and again while the ones before go out, less than 50 ms ahead of them, so what the person does is
    /// in the signal at once. It takes 40 ms at most: a signal cannot wait, so an app that is late ends it, with
    /// [`Refusal::NotPossible`](crate::Refusal::NotPossible). As in [`App::samples`], nothing changes on the screen.
    fn pulses(&mut self, _part: Part, _into: &mut [Pulse], _with: &mut With<'_>) -> usize {
        0
    }

    /// Somebody set the clock, or the person writes the time in another way now: [`With::clock`] is not what it was.
    /// [`With::now`] goes on as before, so an app that waits for a time of the day works out anew when it wakes.
    fn clock_set(&mut self, _with: &mut With<'_>) -> Change {
        Change::Stay
    }

    /// A card was put in or taken out, or the one that is there cannot be read any more. [`With::files`] says which it is.
    /// It comes as [`App::clock_set`] does, so an app that shows what is on the card looks again.
    fn card_changed(&mut self, _with: &mut With<'_>) -> Change {
        Change::Stay
    }

    /// Something of the firmware covers the screen, such as the panel or the lock. A game stops until the person is
    /// back, so it is not [`App::is_playing`] after this. A stopwatch goes on, so it does nothing here. It may come more
    /// than once. A [`Change::Ask`] is no surprise to the app, so it does not come for that. Nothing says that the
    /// person is back: their next key does.
    fn pause(&mut self, _with: &mut With<'_>) {}

    /// The app closes, whatever the way: the last moment to save. It is not called when the power goes away, so what
    /// must not be lost is saved as it happens.
    fn leave(&mut self, _with: &mut With<'_>) {}

    /// The light of the display stays on, for something else that reads it, such as a code.
    fn keeps_light(&self) -> bool {
        false
    }

    /// The kinds of cards of 13.56 MHz that this app can explain, such as the tickets of a city. When one of them was read,
    /// the device asks [`App::explain`] and shows the answer with the card, so the person has it without opening the app.
    const EXPLAINS: &'static [Family] = &[];

    /// What is on the card in this `.nfc` file, in the language of the person and with what matters most first: the
    /// balance, and then the last trip. Whoever does not know the card says nothing, and then others are asked.
    ///
    /// The app is not open for this. It has at most [`MOST_FACTS`] facts, with about 900 bytes of words together, and what
    /// is more is left out. Only the file is there: every use of the [`Hardware`] is refused.
    fn explain(_file: &str, _with: &mut With<'_>, _tell: &mut dyn FnMut(Fact<'_>)) {}
}

/// Whether the app has an [`App::CLOSED`].
pub const fn is_closed_known<A: App>() -> bool {
    let closed = A::CLOSED;
    let is_known = closed.is_some();
    core::mem::forget(closed);
    is_known
}

/// How many facts [`App::explain`] can give.
pub const MOST_FACTS: usize = 24;

/// What an app has to work with, each time that it is called.
pub struct With<'a> {
    /// In milliseconds, from a clock that goes round. Compare two with `wrapping_sub`.
    pub now: u32,
    pub language: Language,
    /// How the person wants to read what is measured.
    pub units: Units,
    /// What the device is called, for others that see several of them.
    pub name: &'a str,
    /// How the person holds the device.
    pub turn: Turn,
    pub clock: Clock,
    pub battery: Battery,
    /// For [`With::new_name`].
    pub naming: Naming,
    pub random: &'a mut Random,
    pub files: &'a mut dyn Files,
    pub sound: &'a mut dyn Sound,
    pub device: &'a mut dyn Device,
    pub hardware: &'a mut dyn Hardware,
    /// [`App::ROOM`] bytes that are the app's alone. They are zeros when it opens, and keep what it puts there.
    pub room: &'a mut [u8],
}

/// One file that an older version of Momentum's app kept somewhere else on the card. When it is there and the app does
/// not have the new one, the platform moves it before the app opens. When both are there, nothing happens to either.
#[derive(Clone, Copy, Debug)]
pub struct OldFile {
    /// From the root of the card: `apps/Games/game15.save`.
    pub from: &'static str,
    /// As the app calls it now, in its own folder.
    pub to: &'static str,
}

/// What a touch or the time did. It is what the shell knows, without what only the firmware may say.
#[derive(Clone, PartialEq, Eq, Debug)]
#[expect(clippy::large_enum_variant, reason = "there is no heap, and it only goes from the app to the firmware")]
pub enum Change {
    /// Nothing, or nothing that moves on the screen again, such as a page that scrolled.
    Stay,
    /// The same screen went on, as a game does. The display stays lit.
    Progress,
    /// Another thing is selected, or was used, on the same screen.
    Moved,
    /// The same, and the person feels it: a short vibration, with no light and no sound. It is for what they do again
    /// and again without a look at the device.
    Felt,
    /// The keys do something else now, on the same screen. The one that is down has to be pressed again.
    Keys,
    /// The person is told this once, on the same screen.
    Says(Signal),
    /// A new screen.
    Opened,
    /// A screen from before.
    Returned,
    /// The firmware asks the person for this, on a screen of its own, and then calls [`App::answered`]. There is one
    /// question at a time: another one takes the place of the one that is there, and only the last is answered.
    Ask(Ask),
    /// Only from [`App::answered`]: this answer will not do, and here is why, in a sentence of at most two lines: "Only A
    /// to Z and 2 to 7". The question stays on the screen with what the person gave, so they change a letter and do not
    /// begin again. It is for what a question cannot say by itself.
    /// A chosen file is not refused like this, nor what was typed on a computer: after those it is a
    /// [`Change::Returned`].
    Refused(&'static str),
    /// The app closes, as when [`App::back`] has nothing to go back to, and [`App::leave`] is called.
    Leave,
    /// The same, and then the firmware opens this. It has to come from what the person did: from [`App::touch`],
    /// [`App::back`] or [`App::answered`]. From anywhere else it is [`Change::Moved`], and the app stays.
    Open(Next),
}

/// What the firmware asks a person for. It has the keyboard and the list of files, so they are the same everywhere and
/// no app carries them. `title` says what for, in the language of the person.
#[derive(Clone, PartialEq, Eq, Debug)]
#[expect(clippy::large_enum_variant, reason = "there is no heap, and it only goes from the app to the firmware")]
pub enum Ask {
    /// Any text but an empty one, with at most this many letters, which is up to [`Ask::LONGEST`]. `text` is there to
    /// be changed. Spaces at its ends, and more than one between two words, are not a part of it.
    Text { title: &'static str, longest: usize, text: Line },
    /// The same with every space that the person typed, answered with [`Answer::Text`]: for a text that is written into
    /// something else, and not for a name.
    Exact { title: &'static str, longest: usize, text: Line },
    /// A password or a key. Nobody reads it on the display, and the firmware keeps nothing of it: its copy is gone as
    /// soon as [`App::answered`] is over. So the app takes what it needs there.
    Secret { title: &'static str, longest: usize },
    /// A name for a file, without `ends`, which every file of the app has: ".txt". The person is offered another when
    /// it is taken, so a file is never lost to one with the same name. `name` is there to be taken with one key or to be
    /// changed, and a new thing gets one from [`With::new_name`]. `own` is the file
    /// on the card that has it now, as [`Answer::File`] gave it, when there is one. The new name is looked for in the
    /// folder of that file, and not taken by it. For a new file outside of the folder of the app `own` is only the
    /// folder there, with a `/` at its end: `/ext/lfrfid/`. [`file_named`](crate::file_named) puts the file together.
    Name { title: &'static str, ends: &'static str, name: Line, own: Option<Line> },
    /// One of the files that end with this, in the folder of the app or in one of the folders in it. `empty` says how to
    /// get one when there is none.
    File { title: &'static str, ends: &'static str, empty: &'static str },
    /// The same for the files of the whole card. Of `ends` there are at most [`Ask::ENDS`], and none
    /// is for every file. With one of them the person sees the names without it. `top` is the folder that they cannot
    /// leave upwards: `/ext/subghz`, or `/ext` for all of them. `at` is a file from before, and the list opens in its
    /// folder and on it, when both are still there. What the person chooses may be read, whatever the rights of the app
    /// are. A list for certain endings leaves out the folders called `assets`, which have what comes with the firmware.
    Browse {
        title: &'static str,
        ends: &'static [&'static str],
        empty: &'static str,
        top: &'static str,
        at: Option<Line>,
    },
    /// Up to `most` files at once, which is at most [`Ask::FILES`], from the folders under `top`. The rest is as in
    /// [`Ask::Browse`]. The app hears of each with an [`Answer::OneOf`], in the order in which the person chose them.
    Several { title: &'static str, ends: &'static [&'static str], empty: &'static str, top: &'static str, most: usize },
    /// Bytes in hex, from `least` to `most` of them, which is from 1 to [`Bytes::MOST`]. When both are the same it is
    /// that many. `bytes` are there to be changed.
    Hex { title: &'static str, least: usize, most: usize, bytes: Bytes },
    /// A whole number, from `least` to `most`. When `least` is under 0 the number has a sign, which is changed as its
    /// digits are. `number` is there to be changed, and `unit` is what comes after it: "Hz", or nothing.
    Number { title: &'static str, least: i32, most: i32, number: i32, unit: &'static str },
    /// Types on a computer or a phone what [`App::strokes`] gives, which is `count` strokes. The screen says that it
    /// waits for one, and then how far it is. Back stops it, and so does the panel or the lock, and nothing makes it go on
    /// by itself: [`Answer::Typed`] says how far it got. The firmware wipes each stroke once it is typed.
    ///
    /// It takes [`Right::Keyboard`](crate::Right::Keyboard), and the person has to begin it: it is what
    /// [`App::touch`] gives for a key whose [`Action`](oxiflipper_design::Action) `sends` on the picture. From anywhere
    /// else nothing is typed, and the answer is [`End::NotAllowed`](crate::End::NotAllowed).
    Type { title: &'static str, through: Through, count: u32 },
    /// As [`Ask::Text`], for what a person may leave out: the phone of a contact. An empty answer is an
    /// [`Answer::Text`] too, and [`Answer::Nothing`] is still that they went back.
    Optional { title: &'static str, longest: usize, text: Line },
    /// Year, month and day, in the order in which this person writes them. `date` is there to be changed. The answer is
    /// a day that the calendar has, as [`is_day`](crate::is_day) says.
    Date { title: &'static str, date: [u16; 3] },
    /// Hour and minute, as this person writes them. `time` is there to be changed, and goes from 0:00 to 23:59, as the
    /// answer does.
    Time { title: &'static str, time: [u8; 2] },
}

impl Ask {
    /// How many endings a list can be for.
    pub const ENDS: usize = 4;

    /// How many letters a text can have. A letter with an accent takes the place of two.
    pub const LONGEST: usize = 255;

    /// How many files can be chosen at once.
    pub const FILES: usize = 32;
}

/// As many bytes as a person can type at once, or fewer.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Bytes {
    bytes: [u8; Self::MOST],
    count: usize,
}

impl Bytes {
    pub const MOST: usize = LONGEST / 2;
    pub const EMPTY: Self = Self { bytes: [0; Self::MOST], count: 0 };

    /// None is that there are more than [`Bytes::MOST`].
    pub fn new(bytes: &[u8]) -> Option<Self> {
        let mut new = Self { count: bytes.len(), ..Self::EMPTY };
        new.bytes.get_mut(..bytes.len())?.copy_from_slice(bytes);
        Some(new)
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.bytes[..self.count]
    }
}

/// The answer to an [`Ask`] is of its kind, or it is [`Answer::Nothing`]. An app takes those of its own questions, and
/// all others are nothing to it, so there can be more of them later.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Answer<'a> {
    Text(&'a str),
    /// Without its ending.
    Name(&'a str),
    /// With its folders and its ending, as [`Files`] takes it: `shop/Book.txt`, or `/ext/subghz/Gate.sub` from
    /// [`Ask::Browse`]. What acts on the file needs all of it, because a file with the same name may be in another
    /// folder. [`name_of`](crate::name_of) is what to show.
    File(&'a Line),
    /// One of those from [`Ask::Several`], as in [`Answer::File`], and how many come after it. Each may be read while the
    /// app hears of it, and not later. Only the last one, with none left, does to the screen what the app gives back.
    OneOf {
        file: &'a Line,
        left: usize,
    },
    Hex(&'a [u8]),
    Number(i32),
    /// From [`Ask::Secret`].
    Secret(&'a str),
    Typed(Typed),
    /// Year, month and day.
    Date([u16; 3]),
    /// Hour and minute.
    Time([u8; 2]),
    /// The person went back.
    Nothing,
}
