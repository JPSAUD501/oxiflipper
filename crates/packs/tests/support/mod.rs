// SPDX-License-Identifier: GPL-3.0-only

//! Reads pictures and fonts with `oxiflipper-packs`, and has a home screen around it that does what a script says and
//! writes down what it shows. What comes out has the shape of the answers of `packs` in `tools/oracle`, so both can be
//! compared line by line.

use std::collections::BTreeMap;

use oxiflipper_files::{Part, Place, Reader};
use oxiflipper_packs::{
    Animation, AnimationReader, BUILT_IN, Bubble, BubbleReader, Card, Conditions, Dark, Entry, Flaw, Font, Form, Frame,
    Home, ManifestReader, Notices, Pace, Path, PictureReader, Playing, Size, Slides, Span, Spelling, Stay, Tally, Turn,
    slide_length,
};

pub type Files = BTreeMap<String, Vec<u8>>;

/// Momentum waits two steps between a key and the active part. This does too, so that all the rest can be compared.
const STEPS_BEFORE_ACTIVE: u8 = 2;

/// How long one from the firmware stays. The oracle has the same for them.
const SECONDS_OF_THE_FIRMWARE: u32 = 3600;

/// Reads a picture in pieces, and gives its rows as the files have them.
pub fn picture(size: Size, file: &[u8]) -> Result<Vec<u8>, Flaw> {
    let mut room = [0xFF; Size::MOST_BYTES];
    let mut reader = PictureReader::new(size, &mut room)?;
    for piece in pieces(file) {
        if !reader.read(piece) {
            break;
        }
    }
    Ok(reader.finish()?.rows.iter().map(|dots| dots.reverse_bits()).collect())
}

/// The size of a file with several pictures, and the rows of each.
pub fn slides(file: &[u8]) -> Result<(Size, Vec<Vec<u8>>), Flaw> {
    let slides = Slides::read(file)?;
    let mut rest = &file[Slides::BYTES..];
    let mut pictures = Vec::new();
    for _ in 0..slides.pictures {
        let length = usize::from(slide_length(rest)?);
        let file = rest.get(Slides::LENGTH..Slides::LENGTH + length).ok_or(Flaw::CutShort)?;
        pictures.push(picture(slides.size, file)?);
        rest = &rest[Slides::LENGTH + length..];
    }
    Ok((slides.size, pictures))
}

/// The whole display with a text that starts at the dot 20 and stands on row 40.
pub fn write(font: &Font<'_>, text: &str) -> Vec<u8> {
    let mut rows = vec![0; Size::MOST_BYTES];
    let mut start = 20;
    for glyph in text.chars().filter_map(|letter| font.glyph(letter)) {
        let left = start + i32::from(glyph.left);
        let top = 40 - i32::from(glyph.bottom) - i32::from(glyph.height);
        glyph.runs(|column, row, length| {
            for x in i32::from(column)..i32::from(column) + i32::from(length) {
                let (x, y) = (left + x, top + i32::from(row));
                if (0..128).contains(&x) && (0..64).contains(&y) {
                    rows[y as usize * 16 + x as usize / 8] |= 1 << (x % 8);
                }
            }
        });
        start += i32::from(glyph.advance);
    }
    rows
}

/// Does what the script says, which is one that `packs home` takes too. There is a line for each time that something
/// changed.
pub fn play(files: &Files, script: &str) -> Vec<String> {
    let mut words = script.split(' ');
    let mut screen = Screen::new(files);
    while let Some(word) = words.next().filter(|word| *word != "start") {
        assert!(screen.set(word, &mut words), "there is no setting {word}");
    }
    if !screen.tell() {
        screen.choose();
    }
    screen.look();
    while let Some(word) = words.next() {
        if screen.set(word, &mut words) {
            continue;
        }
        match word {
            "wait" => screen.wait(number(&mut words)),
            "key" => screen.press(),
            "right" => {
                screen.press();
                if screen.is_telling && !screen.tell() {
                    screen.choose();
                }
            }
            "check" => {
                if !screen.is_telling && !screen.tell() && !screen.may_stay() {
                    screen.choose();
                }
            }
            "next" => {
                if !screen.is_telling {
                    screen.choose();
                }
            }
            "leave" => screen.playing.iter_mut().for_each(|playing| playing.pause(screen.now)),
            "return" => screen.playing.iter_mut().for_each(|playing| playing.resume(screen.now)),
            _ => panic!("nothing called {word} happens"),
        }
        screen.look();
    }
    screen.shown
}

/// What a script says before it starts, and may change later.
struct Settings<'s> {
    pack: &'s str,
    pace: Pace,
    conditions: Conditions,
    can_go_up: bool,
    chance: u32,
    card: Card,
}

struct Screen<'s> {
    files: &'s Files,
    settings: Settings<'s>,
    notices: Notices,
    is_telling: bool,
    now: u32,
    name: String,
    butthurt: Span,
    level: Span,
    height: u8,
    /// None for one from the firmware, which here is one picture and nothing else.
    playing: Option<Playing>,
    still_ends_at: Option<u32>,
    meta: &'s [u8],
    bubble: Option<Bubble>,
    steps_before_active: u8,
    shown: Vec<String>,
}

impl<'s> Screen<'s> {
    fn new(files: &'s Files) -> Self {
        Self {
            files,
            settings: Settings {
                pack: "",
                pace: Pace { speed: 100, stay: Stay::AsItSays },
                conditions: Conditions {
                    butthurt: 0,
                    level: 1,
                    shows_all: false,
                    is_battery_tired: false,
                    has_card: true,
                },
                can_go_up: false,
                chance: 0,
                card: fine(files),
            },
            notices: Notices::new(),
            is_telling: false,
            now: 0,
            name: String::new(),
            butthurt: BUILT_IN[0].butthurt,
            level: BUILT_IN[0].level,
            height: 0,
            playing: None,
            still_ends_at: None,
            meta: &[],
            bubble: None,
            steps_before_active: 0,
            shown: Vec::new(),
        }
    }

    fn set(&mut self, name: &str, words: &mut impl Iterator<Item = &'s str>) -> bool {
        let Settings { pack, pace, conditions, can_go_up, chance, card } = &mut self.settings;
        match name {
            "pack" => *pack = words.next().expect("a name"),
            "speed" => pace.speed = number(words),
            "stay" => {
                pace.stay = match number::<i32>(words) {
                    0 => Stay::AsItSays,
                    ..0 => Stay::Forever,
                    seconds => Stay::Seconds(seconds.unsigned_abs()),
                }
            }
            "all" => conditions.shows_all = number::<u8>(words) == 1,
            "butthurt" => conditions.butthurt = number(words),
            "level" => conditions.level = number(words),
            "letter" => *can_go_up = number::<u8>(words) == 1,
            "tired" => conditions.is_battery_tired = number::<u8>(words) == 1,
            "chance" => *chance = number(words),
            "card" => {
                *card = match words.next().expect("how it is") {
                    "missing" => Card::Missing,
                    "broken" => Card::Broken,
                    _ => fine(self.files),
                };
                conditions.has_card = *card != Card::Missing;
            }
            _ => return false,
        }
        true
    }

    fn file(&self, path: Path<'_>) -> Option<&'s [u8]> {
        let can_read = matches!(self.settings.card, Card::Fine { .. });
        self.files.get(&path.to_string()).filter(|_| can_read).map(Vec::as_slice)
    }

    /// Whether there is something to tell.
    fn tell(&mut self) -> bool {
        let notice = self.notices.next(self.settings.card, self.settings.can_go_up);
        self.is_telling = notice.is_some();
        if let Some(notice) = notice {
            self.stand_still(notice.animation());
        }
        self.is_telling
    }

    fn stand_still(&mut self, name: &str) {
        let (_, height) = name.rsplit_once('x').expect("its size is in its name");
        name.clone_into(&mut self.name);
        self.height = height.parse().expect("a number");
        (self.butthurt, self.level) = (BUILT_IN[0].butthurt, BUILT_IN[0].level);
        (self.playing, self.bubble, self.steps_before_active) = (None, None, 0);
        let seconds = match self.settings.pace.stay {
            _ if self.is_telling => None,
            Stay::AsItSays => Some(SECONDS_OF_THE_FIRMWARE),
            Stay::Seconds(seconds) => Some(seconds),
            Stay::Forever => None,
        };
        self.still_ends_at = seconds.map(|seconds| self.now + seconds * 1000);
    }

    fn may_stay(&self) -> bool {
        let entry =
            Entry { name: &self.name, butthurt: self.butthurt, level: self.level, weight: 0, dark: Dark::Turns };
        self.name == Entry::BROKEN || self.settings.conditions.allow(&entry)
    }

    fn choose(&mut self) {
        self.is_telling = false;
        let pack = Home::Pack(self.settings.pack);
        let has_its_own = !self.settings.pack.is_empty() && self.file(Path::Manifest(pack)).is_some();
        let home = if has_its_own { pack } else { Home::Original };
        let manifest = self.file(Path::Manifest(home)).unwrap_or_default();

        let conditions = self.settings.conditions;
        let mut tally = Tally::default();
        for_each_entry(manifest, |entry| {
            if conditions.allow(entry) {
                tally.add(entry.weight, entry.name == self.name);
            }
        });
        let mut found = None;
        if let Some(mut draw) = tally.draw(self.settings.chance) {
            for_each_entry(manifest, |entry| {
                if conditions.allow(entry) && draw.takes(entry.weight, entry.name == self.name) {
                    found = Some((entry.name.to_owned(), entry.butthurt, entry.level));
                }
            });
        }
        let Some((name, butthurt, level)) = found else { return self.stand_still(Entry::BROKEN) };
        if BUILT_IN.iter().any(|entry| entry.name == name) {
            return self.stand_still(&name);
        }
        let Some((meta, animation)) = self.open(home, &name) else { return self.stand_still(Entry::BROKEN) };
        self.meta = meta;
        self.height = animation.size.height();
        (self.name, self.butthurt, self.level) = (name, butthurt, level);
        self.playing = Some(Playing::new(animation, self.settings.pace, self.chance(), self.now));
        self.still_ends_at = None;
        self.first_bubble();
    }

    /// Only one that has all of its pictures, as in Momentum.
    fn open(&self, home: Home<'_>, name: &str) -> Option<(&'s [u8], Animation)> {
        let meta = self.file(Path::Animation { home, name, form: Form::Wide })?;
        let animation = animation(meta).ok()?;
        let steps = usize::from(animation.passive()) + usize::from(animation.active());
        let has_all = (0..steps).all(|step| {
            let frame = Frame { number: animation.picture(step), spelling: Spelling::Short };
            self.file(Path::AnimationPicture { home, name, frame }).is_some()
        });
        has_all.then_some((meta, animation))
    }

    /// Momentum takes a 3 for each 0.
    fn chance(&self) -> u8 {
        match self.settings.chance as u8 {
            0 => 3,
            chance => chance,
        }
    }

    fn first_bubble(&mut self) {
        let place = self.playing.as_ref().and_then(Playing::bubbles);
        self.bubble = place.and_then(|place| bubble(self.meta, place));
    }

    fn wait(&mut self, time: u32) {
        let until = self.now + time;
        loop {
            let end = self.playing.as_ref().map_or(self.still_ends_at, Playing::ends_at).filter(|end| *end <= until);
            let step = self.playing.as_ref().and_then(Playing::next_at).filter(|step| *step <= until);
            match (step, end) {
                (Some(step), _) if end.is_none_or(|end| step <= end) => {
                    self.now = step;
                    self.step();
                }
                (_, Some(end)) => {
                    self.now = end;
                    self.choose();
                }
                _ => break,
            }
            self.look();
        }
        self.now = until;
    }

    fn step(&mut self) {
        let (now, chance) = (self.now, self.chance());
        let playing = self.playing.as_mut().expect("only this has steps");
        let was_waiting = self.steps_before_active > 0;
        self.steps_before_active = self.steps_before_active.saturating_sub(1);
        let mut turn = Turn::Nothing;
        if was_waiting && self.steps_before_active == 0 {
            turn = playing.press(now, chance);
        }
        if turn == Turn::Nothing {
            turn = playing.tick(now, chance);
        }
        match turn {
            Turn::Nothing => {}
            Turn::Part => self.first_bubble(),
            Turn::Step => {
                if let Some(old) = self.bubble.filter(|bubble| playing.is_over(bubble)) {
                    self.bubble = bubble(self.meta, old.next).filter(|new| new.slot == old.slot);
                }
            }
        }
    }

    fn press(&mut self) {
        // Only to see if it would play.
        let turn = self.playing.clone().map(|mut playing| playing.press(self.now, 0));
        if turn == Some(Turn::Part) && self.steps_before_active == 0 {
            self.steps_before_active = STEPS_BEFORE_ACTIVE;
        }
    }

    fn look(&mut self) {
        let number = self.playing.as_ref().map_or(0, Playing::picture);
        let mut line = format!("{} {} {number}", self.name, 64 - self.height);
        let shows = |bubble: &Bubble| self.playing.as_ref().is_some_and(|playing| playing.shows(bubble));
        if let Some(bubble) = self.bubble.filter(shows) {
            line += &format!(" {} {} {:?} {:?}", bubble.x, bubble.y, bubble.tail, bubble.text.as_str());
        }
        let is_new = self.shown.last().is_none_or(|last| last.split_once(' ').is_none_or(|(_, last)| last != line));
        if is_new {
            self.shown.push(format!("{} {line}", self.now));
        }
    }
}

fn fine(files: &Files) -> Card {
    Card::Fine { has_our_files: files.contains_key("/ext/Manifest") }
}

pub fn animation(meta: &[u8]) -> Result<Animation, oxiflipper_files::Error> {
    let mut reader = AnimationReader::new();
    read_from(meta, Place::START, |part| {
        let _ = reader.read(part);
        true
    });
    reader.finish()
}

/// The first one from this place on.
fn bubble(meta: &[u8], place: Place) -> Option<Bubble> {
    let mut found = None;
    let mut reader = BubbleReader::default();
    read_from(meta, place, |part| {
        // What is wrong before it is about another one.
        found = reader.read(part).ok().flatten();
        found.is_none()
    });
    found
}

/// The list of the card, and what the firmware has. Momentum goes through them from the last to the first, so this does too:
/// the same chance takes the same one.
fn for_each_entry(manifest: &[u8], mut each: impl FnMut(&Entry<'_>)) {
    let mut entries = Vec::new();
    let mut reader = ManifestReader::new();
    read_from(manifest, Place::START, |part| {
        if let Ok(Some(Entry { name, butthurt, level, weight, .. })) = reader.read(part) {
            entries.push((name.to_owned(), butthurt, level, weight));
        }
        true
    });
    BUILT_IN.iter().rev().for_each(&mut each);
    for (name, butthurt, level, weight) in entries.iter().rev() {
        each(&Entry { name, butthurt: *butthurt, level: *level, weight: *weight, dark: Dark::Turns });
    }
}

/// Reads a text in pieces, until `each` had enough.
fn read_from(text: &[u8], place: Place, mut each: impl FnMut(&Part<'_>) -> bool) {
    let mut reader = Reader::<256>::at(place);
    for mut piece in pieces(text.get(place.offset as usize..).unwrap_or_default()) {
        while let Some(part) = reader.next(&mut piece) {
            if !each(&part) {
                return;
            }
        }
    }
    if let Some(part) = reader.finish() {
        each(&part);
    }
}

/// Pieces of many sizes, as nobody knows how a card gives them.
fn pieces(mut bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut sizes = [1, 7, 2, 64, 3, 512, 31].into_iter().cycle();
    std::iter::from_fn(move || {
        let size = sizes.next()?.min(bytes.len());
        let (piece, rest) = bytes.split_at(size);
        bytes = rest;
        (size > 0).then_some(piece)
    })
}

fn number<'w, N: std::str::FromStr>(words: &mut impl Iterator<Item = &'w str>) -> N {
    let word = words.next().expect("a number");
    word.parse().unwrap_or_else(|_| panic!("{word} is not a number for this"))
}
