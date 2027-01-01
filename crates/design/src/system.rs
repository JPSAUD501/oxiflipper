// SPDX-License-Identifier: GPL-3.0-only

//! Screens that belong to the firmware alone. What mods are given must leave this module out. A mod can still draw
//! something alike, but it cannot get anything from it: Back never reaches a mod, the passcode is only asked after
//! Back, and a permission is given by the firmware itself.

use crate::{
    Drawing, Icon, Key,
    action::{Action, Foot, ROW},
    canvas::{Area, Canvas, Motion},
    cover, drawing,
    frame::{Fit, Ink},
    glide::{Part, SLIDES},
    letters::{Align, LINE, Label, Rule, Weight, count_lines, only_letters},
    message::{AIR, Scale, above},
    motion::STEP,
    numerals::{NUMERAL_HEIGHT, Numerals, Size},
    opening,
    signal::{Color, LONG, Light, Pattern, SHORT},
    status::Status,
    tone::{HOME, LOW, Tone},
};

/// What a [`Prompt`] looks and feels like when it comes up. It is not one of the signals a mod can give.
pub const ASKING: Pattern = Pattern {
    color: Color::White,
    light: Light::Steady,
    vibration: &[SHORT, 80, LONG],
    // It goes up and stays there, as a question does.
    tones: &[Tone::new(LOW, 60), Tone::rest(80), Tone::new(LOW, 80).slides(HOME), Tone::new(HOME, 200).fades(20)],
    insists: false,
};

/// A key of a remote gave one command. The finger felt it already, so there is only a light, and it stays on while the
/// key repeats.
pub const COMMAND: Pattern =
    Pattern { color: Color::Purple, light: Light::Once(&[300]), vibration: &[], tones: &[], insists: false };

/// Who asks. The firmware knows it, and each has its own picture, so that a mod called "github.com" is still a mod.
#[derive(Clone, Copy)]
pub enum Who<'a> {
    /// By its name. The firmware does not take one that is too long for this, or that differs from another only in
    /// capitals or spaces.
    Mod(&'a str),
    /// By its address.
    Site(&'a str),
    /// A computer asked for a site that the firmware has no address for. The words say so, and the number is the same
    /// each time the same site asks.
    Unknown { words: &'a str, number: &'a str },
    /// A program on a computer, by the name that it gave itself, or by the one that the person knows it by. The digits
    /// are there too on the side that asks, so the person sees that it is this one. Empty when there are none.
    Program { name: &'a str, digits: &'a str },
    /// A phone or a computer that asks by Bluetooth, in the same way.
    Device { name: &'a str, digits: &'a str },
    /// Whatever is at the other end of the cable, in our words: it has no name.
    Cable(&'a str),
}

/// Asks for something in the name of a mod or of a computer. Back means no. While the question cannot be read whole
/// there is no yes, neither to see nor to take. The shell sees to it that no key from before it came up answers it.
pub struct Prompt<'a> {
    pub who: Who<'a>,
    /// What they get. The firmware writes it, and says "always" where it is given for good.
    pub what: &'a str,
    pub no: &'a str,
    /// What is given for good takes a held key. What is asked for each time takes a press.
    pub yes: Action<'a>,
}

impl Prompt<'_> {
    /// Apart, for the stack: whoever paints any screen has all of these in one place.
    #[inline(never)]
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        let canvas = &mut canvas.plain();
        const BAND: i32 = 17;
        let mut area = canvas.area();
        let band = if canvas.is_portrait() { area.take_top(BAND) } else { area.take_left(BAND) };
        let (icon, words, who, digits) = match self.who {
            Who::Mod(name) => (Icon::Mod, "", name, ""),
            Who::Site(address) => (Icon::Globe, "", address, ""),
            Who::Unknown { words, number } => (Icon::Warning, words, number, ""),
            Who::Program { name, digits } => (Icon::Program, "", name, digits),
            Who::Device { name, digits } => (Icon::Devices, "", name, digits),
            Who::Cable(words) => (Icon::Usb, words, "", ""),
        };
        let has_name = !matches!(self.who, Who::Cable(_));
        let action = Some(self.yes.commits());
        let foot = Foot {
            action,
            back: Some(self.no),
            more: None,
            left: None,
            right: None,
            held: None,
            state: "",
            has_rule: true,
            keeps_place: false,
        };
        let place = area.take_bottom(foot.height(canvas));

        // A name with nothing in it, or with spaces that nobody sees, could be taken for another.
        let named = if has_name { who } else { words };
        if has_lost_space(named) || has_lost_space(self.what) {
            canvas.worsen(Fit::Broken);
        }
        let portrait = canvas.is_portrait();
        let mut room = area.inset(if portrait { 2 } else { 3 }, 2);
        let (align, weight) =
            (if portrait { Align::Center } else { Align::Left }, if has_name { Weight::Regular } else { Weight::Bold });
        let label = Label { text: who, rule: Rule::Identity };
        let least = if digits.is_empty() { 0 } else { NUMERAL_HEIGHT + 3 };
        let above_name = count_lines(words, room.width, weight);
        let what = count_lines(self.what, room.width, Weight::Regular);
        // Who asks has the lines that what they get leaves.
        let most = ((room.height - least) / LINE - above_name - what).max(1);
        let name_weight = label.weight(room.width, most);
        let name = label.lines_up_to(most, room.width, name_weight);
        if !digits.is_empty() {
            // At arm's length, to be compared with another display.
            let left = room.height - (above_name + name + what) * LINE - 3;
            let number = Numerals::of(digits);
            let size = if portrait { Size::for_room(&number, room.width, left) } else { Size::Plain };
            let (wide, tall) = size.of(&number);
            let place = room.take_bottom(tall + 3).center(wide, tall);
            canvas.write_number(&number, size, canvas.width(), place.y);
            canvas.frame.said.aim(digits);
        }
        // Upright there is room to see from afar who asks.
        let left = room.height - (above_name + name + what) * LINE;
        let large = if portrait { Scale::over(left, Scale::icon) } else { None };
        let edge = (BAND - Icon::SIZE) / 2;
        if let Some((scale, left)) = large {
            canvas.draw(Icon::Shield.drawing(), (band.width - Icon::SIZE) / 2, band.y + edge);
            let top = room.y + above(left);
            scale.draw(canvas, icon.drawing(), (canvas.width() - scale.icon()) / 2, top);
            room.take_top(above(left) + scale.icon() + AIR);
        } else {
            canvas.draw(Icon::Shield.drawing(), band.x + edge, band.y + edge);
            canvas.draw(icon.drawing(), band.right() - edge - Icon::SIZE, band.bottom() - edge - Icon::SIZE);
        }
        canvas.fill(band, Ink::Flip);

        let taken = canvas.write_lines(words, room, align, weight);
        room.take_top(taken * LINE);
        let taken = canvas.write_lines(label, Area { height: most * LINE, ..room }, align, name_weight);
        room.take_top(taken * LINE);
        canvas.write_lines(self.what, room, align, Weight::Regular);
        canvas.frame.said.aim(words);
        canvas.frame.said.aim_at_name(named);
        canvas.frame.said.aim(self.what);
        foot.draw(&mut canvas.part(place));
    }
}

pub use crate::{
    cover::Moon,
    opening::{CLOSING, CROSSING, HELLO, START, cross, say_hello},
};

/// What the display shows while the device starts, for [`START`].
pub fn draw_start(canvas: &mut Canvas<'_>, age: u32) {
    opening::draw_start(canvas, age);
}

/// Closes the picture that is there, as the device goes off. After [`CLOSING`] there is nothing left of it.
pub fn close(canvas: &mut Canvas<'_>, age: u32) {
    opening::close(canvas, age);
}

/// A program acts for the person. Dashes go round the edge of whatever picture is there for as long as the program acts.
/// They are left out where they would touch something of the picture, so no letter and no icon is harder to read.
pub fn draw_acting(canvas: &mut Canvas<'_>, now: u32) {
    let (right, bottom) = (canvas.width() - 1, canvas.height() - 1);
    canvas.moves(STEP - now % STEP);
    for (x, y) in dashes(canvas.width(), canvas.height(), now) {
        let touches = (y - 1..=y + 1)
            .flat_map(|y| (x - 1..=x + 1).map(move |x| (x, y)))
            .any(|(x, y)| (1..right).contains(&x) && (1..bottom).contains(&y) && canvas.is_dark(x, y));
        if !touches {
            canvas.dot(x, y, Ink::Dark);
        }
    }
}

/// The picture of a program that the display was lent to. It stays as it was made, in landscape, however the device is
/// held. The outermost dots are never the program's: they are clear, and the dashes always go round there. So whatever it
/// draws, also a lock or a question of ours, nobody takes it for the device.
pub fn draw_lent(canvas: &mut Canvas<'_>, picture: &Drawing<'_>) {
    canvas.sideways().draw(picture, 0, 0);
    let (width, height) = (canvas.width(), canvas.height());
    for edge in [
        Area::new(0, 0, width, 1),
        Area::new(0, height - 1, width, 1),
        Area::new(0, 0, 1, height),
        Area::new(width - 1, 0, 1, height),
    ] {
        canvas.fill(edge, Ink::Clear);
    }
    let now = canvas.frame.moment.now;
    canvas.moves(STEP - now % STEP);
    for (x, y) in dashes(width, height, now) {
        canvas.dot(x, y, Ink::Dark);
    }
}

/// The dots of the dashes that go round the edge.
fn dashes(width: i32, height: i32, now: u32) -> impl Iterator<Item = (i32, i32)> {
    /// They meet at the corner, because the edge has 380 dots.
    const DASH: i32 = 5;
    let (right, bottom) = (width - 1, height - 1);
    let around = (0..right)
        .map(|x| (x, 0))
        .chain((0..bottom).map(move |y| (right, y)))
        .chain((0..right).map(move |x| (right - x, bottom)))
        .chain((0..bottom).map(move |y| (0, bottom - y)));
    let step = (now / STEP % (2 * DASH) as u32) as i32;
    around.zip(0..).filter(move |(_, at)| (at + 2 * DASH - step) / DASH % 2 == 0).map(|(dot, _)| dot)
}

/// The locked device.
#[derive(Clone, Copy, Default)]
pub struct Lock<'a> {
    /// Empty while the device does not know it, or where the person does not want it.
    pub time: &'a str,
    /// "AM" or "PM", where the person has a clock of 12 hours.
    pub half: &'a str,
    pub date: &'a str,
    /// What the person should know before opening it, without what it is about: anyone can read it. Empty for nothing.
    pub note: &'a str,
    /// What Back does, which is the only key that does something. Empty where nothing opens it from here, and where the
    /// person knows.
    pub hint: &'a str,
    /// Back has to stay down for that.
    pub is_held: bool,
    pub status: Option<Status<'a>>,
    /// What goes on behind the words: over the whole display, and upright over all that is above them. Without
    /// it our dolphin is there, asleep.
    pub behind: Option<&'a dyn Fn(&mut Canvas<'_>)>,
    pub moon: cover::Moon,
    /// For how long Back is down, in milliseconds, when that opens it. The hint fills as it gets to the end.
    pub down_for: u32,
    /// How long ago a key was tried that does nothing here. The hint is dark and
    /// nods, because it says which one does.
    pub tried_for: Option<u32>,
}

/// Beside the mark of Back, for one that has to stay down: the track of a held OK.
const TRACK: Drawing = drawing!("#####" "#...#" "#####");

impl Lock<'_> {
    /// Apart, for the stack: whoever paints any screen has all of these in one place.
    #[inline(never)]
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        let portrait = canvas.is_portrait();
        // Between the time and the words. Over a picture there is less, or the line around them leaves no room for the date,
        // and upright, or the dolphin lies on the time.
        let air = if self.behind.is_some() || portrait { 3 } else { 5 };
        let whole = canvas.area();
        let mut area = whole;
        if self.status.is_some() {
            area.take_top(LINE);
        }
        let foot = (!self.hint.is_empty()).then(|| area.take_bottom(1 + ROW));
        // Upright there is no room beside the seconds for the sign of a clock that is only about right.
        let clock = Numerals::of(self.time);
        let is_cut = clock.width() > whole.width - 2 && self.time.starts_with('~');
        let numerals = if is_cut { Numerals::of(self.time.trim_start_matches('~')) } else { clock };
        let (plain, half) = (numerals.width(), Weight::Bold.width(self.half));
        if !portrait {
            // A time with its seconds needs more room than the dolphin does.
            let is_beside = plain + 3 + half <= whole.width - 2 && !self.half.is_empty();
            let time = if is_beside { plain + 3 + half } else { plain };
            area.take_left(56.min(whole.width - time - 2).max(0));
        }
        let words = [(self.date, Weight::Regular), (self.note, Weight::Bold)];
        // Over a picture they have a line around them.
        let edge = if self.behind.is_some() { 4 } else { 0 };
        let [date, note] = words.map(|(words, weight)| count_lines(words, area.width - 2, weight) * LINE);
        // Upright, the time is as large as it can be, because it is what is read from afar. A picture behind it needs
        // that room to be seen.
        let size = if portrait && self.behind.is_none() {
            let under = if self.half.is_empty() { 0 } else { LINE };
            Size::for_room(&numerals, area.width - 2, area.height - air - under - note)
        } else {
            Size::Plain
        };
        let (_, digits) = size.of(&numerals);
        // "AM" is after the time, or under it when there is no room for that.
        let is_beside = size == Size::Plain && plain + 3 + half <= whole.width - 2;
        let time = if is_beside && !self.half.is_empty() { plain + 3 + half } else { plain };
        let under = if is_beside || self.half.is_empty() { 0 } else { LINE };
        let clock = if self.time.is_empty() { 0 } else { digits + under + air };
        // What the person should know comes before the date.
        let date = if clock + date + note > area.height - edge { 0 } else { date };
        let tall = clock + date + note;
        let y = if portrait {
            76.min(area.bottom() - tall - 1 - edge.min(1))
        } else {
            area.y + edge.min(3) + (area.height - edge - tall) / 2
        };
        let mut place = Area { y, height: tall, ..area };
        if let Some(draw) = self.behind {
            let ground = Area { y: place.y - 3, height: tall + edge, ..place };
            // Upright, the words would cover the lower half of it, and over them nothing would be.
            draw(&mut canvas.part(if portrait { Area { height: ground.y, ..whole } } else { whole }));
            canvas.fill(ground, Ink::Clear);
            canvas.outline(ground);
        } else {
            // The line at the top is over it when the display is upright, and beside it when it is not.
            let picture = if portrait {
                Area { height: y, ..whole }
            } else {
                Area { width: area.x, height: area.bottom(), ..whole }
            };
            cover::draw(&mut canvas.part(picture), if portrait { area.y } else { 0 }, self.moon);
        }
        if let Some(status) = &self.status {
            status.draw_over(canvas);
        }
        if size == Size::Plain {
            let left = place.x + (place.width - time) / 2;
            canvas.write_numerals_within(&numerals, left, y, if is_beside { time } else { place.width });
            if !self.time.is_empty() && is_beside {
                canvas.write(self.half, left + time, y + digits - 7, Align::Right, Weight::Bold);
            }
        } else {
            canvas.write_number(&numerals, size, whole.width, y);
        }
        if !self.time.is_empty() && !is_beside {
            canvas.write(self.half, whole.width / 2, y + digits + 3, Align::Center, Weight::Bold);
        }
        place.take_top(clock);
        for ((words, weight), height) in words.into_iter().zip([date, note]).filter(|(_, height)| *height > 0) {
            canvas.write_lines(words, place.take_top(height).inset(1, 0), Align::Center, weight);
        }
        if let Some(foot) = foot {
            self.draw_foot(&mut canvas.part(foot));
        }
    }

    /// How to open it, where every other screen says what its keys do.
    fn draw_foot(&self, canvas: &mut Canvas<'_>) {
        let whole = canvas.area();
        canvas.fill(whole, Ink::Clear);
        canvas.rule(0);
        let track = if self.is_held { 2 + TRACK.width() } else { 0 };
        let marks = Icon::BACK.width() + track + 3;
        let width = marks + Weight::Regular.width(self.hint);
        let x = if canvas.is_portrait() { (whole.width - width) / 2 } else { 2 };
        let nods = shaken(canvas, self.tried_for, [-1, 0, -1, 0]);
        canvas.draw(&Icon::BACK, x, 3 + nods);
        if self.is_held {
            canvas.draw(&TRACK, x + Icon::BACK.width() + 2, 5 + nods);
        }
        canvas.write(self.hint, x + marks, 3 + nods, Align::Left, Weight::Regular);
        // Holding Back again fills the hint, and that is seen.
        if self.tried_for.is_some() && self.down_for == 0 {
            canvas.select(Area::new(0, 1, whole.width, ROW));
        } else {
            let full = canvas.filled(width + 4, self.down_for);
            canvas.fill_to(Area::new(x - 2, 1, width + 4, ROW), full);
        }
    }
}

/// How far from its place something is that shakes because of what was done so long ago, one step after the other.
fn shaken(canvas: &mut Canvas<'_>, age: Option<u32>, steps: [i32; 4]) -> i32 {
    let step = age.filter(|_| canvas.frame.moment.motion == Motion::Full).map(|age| (age / STEP) as usize);
    let Some(aside) = step.and_then(|step| steps.get(step)) else { return 0 };
    canvas.moves(STEP);
    *aside
}

/// How many of the steps of the passcode were given. Which ones is not shown, but for `last`.
#[derive(Clone, Copy)]
pub struct Passcode<'a> {
    pub heading: &'a str,
    pub length: usize,
    pub given: usize,
    /// The last step and when it was given, as [`Moment::now`](crate::Moment) counts, where a person makes up a new one
    /// and has to know that the key was the right one. It is there for a second. Never where a passcode is asked for.
    pub last: Option<(Key, u32)>,
    /// How long ago a wrong one was given, in milliseconds. It shakes for a moment.
    pub refused_for: Option<u32>,
    /// For how long none is taken yet, in milliseconds. The hint counts that in seconds.
    pub waits: u32,
    pub hint: &'a str,
}

impl Passcode<'_> {
    /// Apart, for the stack: whoever paints any screen has all of these in one place.
    #[inline(never)]
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        let canvas = &mut canvas.plain();
        let whole = canvas.area();
        canvas.frame.said.feel.typed = Some(self.given);
        let x = whole.width / 2;
        /// From one place to the next, with 2 dots between them.
        const LEAST: i32 = 10;
        const MOST: i32 = 15;
        const GROWN: i32 = 16;
        let length = self.length as i32;
        // A long one takes two rows.
        let in_row = if length * LEAST > whole.width { (length + 1) / 2 } else { length };
        let slot = ((whole.width - 2) / in_row.max(1)).clamp(LEAST, MOST);
        let slots = whole.center(in_row * slot - 2, if in_row < length { 2 * slot - 2 } else { slot - 2 });
        let left = self.last.and_then(|(_, at)| SEEN_FOR.checked_sub(canvas.frame.moment.now.wrapping_sub(at)));
        let left = left.filter(|left| *left > 0);
        if let Some(left) = left {
            canvas.moves(left);
        }
        let last = self.last.filter(|_| left.is_some());
        let aside = shaken(canvas, self.refused_for, [3, -3, 2, -1]);
        if self.waits > 0 {
            canvas.moves((self.waits - 1) % 1000 + 1);
        }
        canvas.draw(Icon::Lock.drawing(), x - Icon::SIZE / 2 + aside, slots.y - 24);
        canvas.write(self.heading, x, slots.y - 11, Align::Center, Weight::Bold);
        // The one that came last grows into its place, and one that is taken back goes the same way.
        let given = canvas.glide(Part::Dots, self.given as i32 * GROWN, SLIDES);
        for at in 0..length {
            let (left, top) = (slots.x + aside + at % in_row * slot, slots.y + at / in_row * slot);
            let place = Area::new(left, top, slot - 2, slot - 2);
            let edge = place.width / 4;
            canvas.outline(place);
            if let Some((key, _)) = last.filter(|_| at + 1 == self.given as i32) {
                let step = step_of(key);
                let middle = place.center(step.width(), step.height());
                canvas.draw(&step, middle.x, middle.y);
                continue;
            }
            let size = (given - at * GROWN).clamp(0, GROWN);
            if size == GROWN {
                canvas.fill(place.inset(edge, edge), Ink::Dark);
            } else if size > 0 {
                // It is larger than it will be right before it gets there.
                let less = if size < GROWN / 2 { edge + 1 } else { edge - 1 };
                canvas.fill(place.inset(less, less), Ink::Dark);
            }
        }
        let mut below = whole.inset(2, 0);
        below.take_top(slots.bottom() + 5);
        canvas.write_lines(self.hint, below, Align::Center, Weight::Regular);
    }
}

/// For how long the last step of a new passcode is there to be read, in milliseconds.
const SEEN_FOR: u32 = 1000;

/// A key as a step of a passcode.
const fn step_of(key: Key) -> Drawing<'static> {
    match key {
        Key::Up => drawing!("..#.." ".###." "#####" "..#.." "..#.."),
        Key::Down => drawing!("..#.." "..#.." "#####" ".###." "..#.."),
        Key::Left => drawing!("..#.." ".##.." "#####" ".##.." "..#.."),
        Key::Right => drawing!("..#.." "..##." "#####" "..##." "..#.."),
        Key::Ok | Key::Back => drawing!(".###." "#...#" "#.#.#" "#...#" ".###."),
    }
}

/// Whether there is nothing in it, or a space at one of its ends or beside another one.
fn has_lost_space(text: &str) -> bool {
    let mut was_space = true;
    let is_lost = |letter: char| core::mem::replace(&mut was_space, letter.is_whitespace()) && letter.is_whitespace();
    only_letters(text).any(is_lost) || was_space
}

#[cfg(test)]
mod tests {
    use super::{Who::*, *};
    use crate::{Frame, Moment, Touch, Turn};

    #[test]
    fn a_question_that_cannot_be_read_whole_has_no_yes() {
        let long = "wants to read, change and delete every file on the SD card, and to send what it finds to a computer \
                    over the cable or by radio, now and every time it starts, without asking again";
        let hidden =
            "github.com.with-a-very-long-beginning-that-would-push-the-end-out-of-sight.so-nobody-sees.example";
        let prompts = [
            (Mod("Weather"), "wants to listen to the radio", true),
            (Mod("Weather"), long, false),
            (Site("login.company.example.net"), "wants you to log in", true),
            (Site(hidden), "wants you to log in and stay", false),
            (Site(""), "wants you to log in", false),
            (Mod("Weather"), "", false),
            (Mod("Weather"), "\n", false),
            (Mod("Weather\n"), "wants to listen to the radio", false),
            (Mod("Weather…"), "wants to listen to the radio", false),
            (Mod("Weather  forecast"), "wants to listen to the radio", false),
            (Unknown { words: "Unknown site", number: "3F2A 91C0" }, "wants you to log in", true),
            (Unknown { words: "Unknown site", number: "" }, "wants you to log in", false),
        ];
        for turn in Turn::ALL {
            for (at, (who, what, can_be_allowed)) in prompts.into_iter().enumerate() {
                for (yes, touch) in [
                    (Action::hold("Allow"), Touch::Hold(Key::Ok)),
                    (Action::press("Log in"), Touch::Press(Key::Ok)),
                    (Action::press("Log in").sends(), Touch::Press(Key::Ok)),
                ] {
                    let mut frame = Frame::new();
                    let prompt = Prompt { who, what, no: "No", yes };
                    prompt.draw(&mut Canvas::new(&mut frame, turn, Moment::default()));
                    assert_eq!(frame.offers(touch), can_be_allowed, "{turn:?}: {at}, {what}");
                    assert!(!yes.is_held() || !frame.offers(Touch::Press(Key::Ok)));
                }
            }
            for yes in ["", " ", "Ж"] {
                let mut frame = Frame::new();
                let prompt = Prompt { who: Mod("Weather"), what: "wants to listen", no: "No", yes: Action::hold(yes) };
                prompt.draw(&mut Canvas::new(&mut frame, turn, Moment::default()));
                assert!(!frame.offers(Touch::Hold(Key::Ok)), "{turn:?}: nobody can read {yes:?}");
            }
            let mut frame = Frame::new();
            let yes = "Allow access";
            Prompt { who: Mod("Weather"), what: "wants to listen", no: "No", yes: Action::hold(yes) }
                .draw(&mut Canvas::new(&mut frame, turn, Moment::default()));
            let is_whole = turn != Turn::Portrait;
            assert_eq!(frame.offers(Touch::Hold(Key::Ok)), is_whole, "{turn:?}: the answer is part of the question");
        }
    }
}
