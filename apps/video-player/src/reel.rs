// SPDX-License-Identifier: GPL-3.0-only

//! A video of Momentum's player, read a part at a time. After 18 bytes that say what it is come the frames, each a
//! picture and then the sound that goes with it. So the sound tells the time, and a picture is there when its first
//! sample is heard.

use oxiflipper_kit::{Files, RATES, SAMPLES, Trouble, With};
use oxiflipper_player::{Ahead, Heard};

const HEAD: usize = 18;
/// As large as the display.
const WIDEST: u8 = 128;
const TALLEST: u8 = 64;
const PICTURE: usize = 128 * 64 / 8;
/// Pictures that wait for their sound.
const WAITING: usize = 4;
/// Samples that can wait in the speaker and in the piece that it asks for. The pictures of all of them have to wait too,
/// and one more is on the display.
const QUEUE: u32 = 5 * SAMPLES as u32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wrong {
    Card(Trouble),
    /// It is no video of this kind, whatever its name is.
    NotVideo,
    /// It is larger than the display.
    TooLarge,
    /// It has no sound or not one whole frame, and the sound is what tells the time.
    Empty,
}

impl From<Trouble> for Wrong {
    fn from(trouble: Trouble) -> Self {
        Self::Card(trouble)
    }
}

/// What the first bytes of a file say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Video {
    pub frames: u32,
    pub width: u8,
    pub height: u8,
    /// Samples of each frame, one byte each, and how many are in a second.
    chunk: u32,
    rate: u32,
    /// How often the speaker gets each sample. With a low rate what waits in the speaker would be a long time, and more
    /// pictures than there is room for.
    times: u32,
    /// Only one picture of this many is shown, when they come faster than anybody sees.
    every: u32,
}

impl Video {
    /// Whether portrait has no room beside its dots.
    pub const fn is_wide(&self) -> bool {
        self.width > 64
    }

    pub fn open(files: &mut dyn Files, name: &str) -> Result<Self, Wrong> {
        let mut head = [0; HEAD];
        let count = files.read(name, 0, &mut head)?;
        if count < HEAD || head[..7] != *b"BND!VID" {
            return Err(Wrong::NotVideo);
        }
        // The byte after the name is a version. There is only one, and Momentum's player does not look at it.
        let [frames, chunk, rate] = [
            u32::from_le_bytes([head[8], head[9], head[10], head[11]]),
            u32::from(u16::from_le_bytes([head[12], head[13]])),
            u32::from(u16::from_le_bytes([head[14], head[15]])),
        ];
        let (height, width) = (head[16], head[17]);
        if width > WIDEST || height > TALLEST {
            return Err(Wrong::TooLarge);
        }
        if chunk == 0 || rate == 0 || width == 0 || height == 0 {
            return Err(Wrong::Empty);
        }
        let waiting = WAITING as u32 - 1;
        let wanted = QUEUE.div_ceil(waiting * chunk).max(RATES.start().div_ceil(rate));
        let times = wanted.min(RATES.end() / rate).max(1);
        let every = QUEUE.div_ceil(waiting * chunk * times);
        let video = Self { frames, width, height, chunk, rate, times, every };
        // A file that was cut short says more than it has.
        let whole = files.size(name)?.saturating_sub(HEAD as u32) / video.frame();
        if whole.min(frames) == 0 { Err(Wrong::Empty) } else { Ok(Self { frames: whole.min(frames), ..video }) }
    }

    /// Bytes of a picture, as Momentum's player counts them.
    const fn picture(&self) -> u32 {
        self.width as u32 * self.height as u32 / 8
    }

    const fn frame(&self) -> u32 {
        self.picture() + self.chunk
    }

    /// Where in the file a frame begins.
    const fn place(&self, frame: u32) -> u32 {
        HEAD as u32 + frame * self.frame()
    }

    /// Samples of a frame, as the speaker gets them.
    const fn step(&self) -> u32 {
        self.chunk * self.times
    }

    /// In a second, as the speaker gets them.
    const fn heard_rate(&self) -> u32 {
        self.rate * self.times
    }

    pub fn seconds(&self, frame: u32) -> u32 {
        u32::try_from(u64::from(frame) * u64::from(self.chunk) / u64::from(self.rate)).unwrap_or(u32::MAX)
    }

    pub fn is_dark(&self, bits: &[u8], x: i32, y: i32) -> bool {
        let is_inside = (0..i32::from(self.width)).contains(&x) && (0..i32::from(self.height)).contains(&y);
        let row = i32::from(self.width.div_ceil(8));
        is_inside && bits.get((y * row + x / 8) as usize).is_some_and(|byte| byte >> (x % 8) & 1 != 0)
    }
}

#[derive(Clone, Copy)]
struct Picture {
    /// None while there is nothing of use in it.
    frame: Option<u32>,
    bits: [u8; PICTURE],
}

/// A video that is open, and where it is.
pub struct Reel {
    pub video: Video,
    ahead: Ahead<4096>,
    pictures: [Picture; WAITING],
    /// Which of them is on the display.
    shown: usize,
    /// The frame that the speaker gets now, and how many of its samples it has.
    frame: u32,
    given: u32,
    /// The sample that is given again.
    last: u8,
    heard: Option<Heard>,
    /// The speaker has the last of it.
    is_whole: bool,
    trouble: Option<Trouble>,
}

impl Reel {
    /// Before a video is open.
    pub const EMPTY: Self = Self {
        video: Video { frames: 0, width: 0, height: 0, chunk: 1, rate: 1, times: 1, every: 1 },
        ahead: Ahead::new(0, 0),
        pictures: [Picture { frame: None, bits: [0; PICTURE] }; WAITING],
        shown: 0,
        frame: 0,
        given: 0,
        last: 128,
        heard: None,
        is_whole: false,
        trouble: None,
    };

    /// When it is no video, the one that was open is as it was. [`Reel::go_to`] is what comes next.
    pub fn open(&mut self, files: &mut dyn Files, name: &str) -> Result<(), Wrong> {
        let video = Video::open(files, name)?;
        self.video = video;
        self.ahead.open(video.place(0), video.place(video.frames));
        self.pictures.iter_mut().for_each(|picture| picture.bits.fill(0));
        (self.last, self.heard, self.trouble) = (128, None, None);
        Ok(())
    }

    pub fn is_playing(&self) -> bool {
        self.heard.is_some()
    }

    pub fn bits(&self) -> &[u8] {
        &self.pictures[self.shown].bits
    }

    /// The frame on the display.
    pub fn at(&self) -> u32 {
        self.pictures[self.shown].frame.unwrap_or(0)
    }

    /// How long to wait until there may be another picture, in milliseconds.
    pub fn pace(&self) -> u32 {
        (self.video.chunk * 500 / self.video.rate).clamp(5, 50)
    }

    /// Goes to a frame and shows it, whether it plays or not. A trouble of the card is told by [`Reel::is_over`].
    pub fn go_to(&mut self, frame: u32, name: &str, with: &mut With<'_>) {
        let plays = self.is_playing();
        let frame = frame.min(self.video.frames - 1);
        (self.frame, self.given, self.is_whole) = (frame - frame % self.video.every, 0, false);
        self.ahead.go_to(self.video.place(self.frame));
        self.pictures.iter_mut().for_each(|picture| picture.frame = None);
        self.shown = 0;
        self.load(0, name, with);
        if plays {
            self.play(with);
        }
    }

    pub fn play(&mut self, with: &mut With<'_>) {
        let rate = self.video.heard_rate();
        self.heard = with.sound.stream(rate).then(|| Heard::new(rate, with.now));
    }

    /// Stops, and goes back to the picture that is on the display, with its sound.
    pub fn pause(&mut self, name: &str, with: &mut With<'_>) {
        if self.heard.take().is_some() {
            with.sound.stop();
            self.go_to(self.at(), name, with);
        }
    }

    /// Reads the picture of the frame that comes now, which is the next thing in the file.
    fn load(&mut self, slot: usize, name: &str, with: &mut With<'_>) {
        let picture = &mut self.pictures[slot];
        let bits = &mut picture.bits[..self.video.picture() as usize];
        match self.ahead.take(with.files, name, bits) {
            Ok(_) => picture.frame = Some(self.frame),
            Err(trouble) => self.trouble = Some(trouble),
        }
    }

    /// Gives the next samples, and says how many. The pictures between them are put aside until they are heard.
    pub fn give(&mut self, into: &mut [i16], volume: u8, name: &str, with: &mut With<'_>) -> usize {
        let video = self.video;
        let mut written = 0;
        while written < into.len() && !self.is_whole && self.trouble.is_none() {
            if self.given == video.step() {
                if self.frame + 1 >= video.frames {
                    self.is_whole = true;
                    break;
                }
                self.frame += 1;
                self.given = 0;
                if self.frame.is_multiple_of(video.every) {
                    let free = (0..WAITING).filter(|slot| *slot != self.shown);
                    let Some(oldest) = free.min_by_key(|slot| self.pictures[*slot].frame) else { break };
                    self.load(oldest, name, with);
                } else {
                    self.ahead.skip(video.picture());
                }
            }
            let count = (into.len() - written).min((video.step() - self.given) as usize);
            let mut bytes = [0; SAMPLES];
            let new = (self.given + count as u32).div_ceil(video.times) - self.given.div_ceil(video.times);
            match self.ahead.take(with.files, name, &mut bytes[..(new as usize).min(SAMPLES)]) {
                Ok(count) if count == new as usize => {}
                // The file has become shorter.
                Ok(_) => self.is_whole = true,
                Err(trouble) => self.trouble = Some(trouble),
            }
            let mut bytes = bytes.iter();
            for sample in &mut into[written..written + count] {
                if self.given.is_multiple_of(video.times) {
                    self.last = *bytes.next().unwrap_or(&128);
                }
                *sample = loud(self.last, volume);
                self.given += 1;
            }
            written += count;
        }
        if let Some(heard) = &mut self.heard {
            heard.gave(written, with.now);
        }
        written
    }

    /// Reads ahead while the card has time. A trouble that it has comes again when the samples are needed.
    pub fn read_ahead(&mut self, name: &str, with: &mut With<'_>) {
        if self.ahead.is_hungry() {
            let _ = self.ahead.read(with.files, name);
        }
    }

    /// Puts the picture of what is heard on the display, and says whether that is another one.
    pub fn turn(&mut self, now: u32) -> bool {
        let Some(heard) = self.heard else { return false };
        let given = u64::from(self.frame) * u64::from(self.video.step()) + u64::from(self.given);
        let sample = given.saturating_sub(heard.waiting(now).into());
        let frame = u32::try_from(sample / u64::from(self.video.step())).unwrap_or(u32::MAX);
        let before = self.shown;
        let is_due = |due: u32| (self.at()..=frame).contains(&due);
        let due = (0..WAITING).filter(|slot| self.pictures[*slot].frame.is_some_and(is_due));
        self.shown = due.max_by_key(|slot| self.pictures[*slot].frame).unwrap_or(before);
        self.shown != before
    }

    /// Whether all of it was heard, or what the card had against it.
    pub fn is_over(&self, now: u32) -> Result<bool, Trouble> {
        if let Some(trouble) = self.trouble {
            return Err(trouble);
        }
        Ok(self.is_whole && self.heard.is_some_and(|heard| heard.is_silent(now)))
    }

    pub fn stop(&mut self, with: &mut With<'_>) {
        if self.heard.take().is_some() {
            with.sound.stop();
        }
    }
}

/// How many steps of loudness there are.
pub const LOUDEST: u8 = 25;

fn loud(sample: u8, volume: u8) -> i16 {
    let sample = (i32::from(sample) - 128) * 256 * i32::from(volume) / i32::from(LOUDEST);
    i16::try_from(sample).unwrap_or(0)
}
