// SPDX-License-Identifier: GPL-3.0-only

use core::{future::poll_fn, mem, ops::ControlFlow, task::Poll};

use oxiflipper_app::Tell;
use oxiflipper_design::Line;
use oxiflipper_files::{Part, Place};
use oxiflipper_packs::{
    AnimationReader, Bubble, BubbleReader, Entry, Frame, Held, Home, ManifestReader, Path, PictureReader, Playing,
    Size, Span, Spelling, Tally, Turn,
};
use oxiflipper_ports::{Clock, Files, Path as OnCard, Random};
use oxiflipper_storage::{Error, File, Place as InFolder};

use crate::{Name, Piece, Play, Reel};

/// How long the dolphin of the firmware stands in for an animation that cannot be read, before another one is tried.
const STANDS: u32 = 60_000;

/// The theme that comes with this firmware. It plays where the card has no animations of its own.
const OURS: &str = "Oxi";

/// The memory that a picture is read with. There is nothing in it for the next work.
pub struct Bench {
    picture: [u8; Size::MOST_BYTES],
    piece: [u8; 256],
}

impl Bench {
    pub const fn new() -> Self {
        Self { picture: [0; Size::MOST_BYTES], piece: [0; 256] }
    }
}

impl Default for Bench {
    fn default() -> Self {
        Self::new()
    }
}

/// What it needs. The card is for one work at a time.
pub struct Tools<'a, 'f> {
    pub files: &'a mut Files<'f>,
    pub clock: &'a dyn Clock,
    pub random: &'a dyn Random,
    pub bench: &'a mut Bench,
}

/// Plays one animation after the other, for as long as somebody wants it. `takes` gives the value that the work goes on
/// with, when there is a new one: see [`Changes::take`](oxiflipper_app::Changes::take).
///
/// It only ends when the card is gone. What is wrong with an animation is no error: the dolphin of the firmware stands in
/// for it, and another one comes after that.
pub async fn play<F: From<Piece>>(
    tools: Tools<'_, '_>,
    first: &Play,
    takes: &dyn Fn() -> Option<Play>,
    tell: &Tell<'_, F>,
) -> Result<(), Error> {
    let mut stage = Stage { tools, takes, tell, play: first.clone(), last: Name::default(), has_list: false };
    let mut paused = stage.play.goes_on.take();
    loop {
        let resumed = paused.take();
        let picked = stage.pick(resumed.as_ref().map(|paused| paused.name.as_str())).await?;
        let plays = match picked {
            Some(picked) => {
                stage.last = picked.name.clone();
                let stood = resumed.filter(|paused| paused.name == picked.name).map(|paused| paused.stood);
                stage.perform(&picked, stood).await?
            }
            None => false,
        };
        if !plays {
            stage.stand_still().await;
        }
    }
}

struct Stage<'a, 'f, 't, F> {
    tools: Tools<'a, 'f>,
    takes: &'a dyn Fn() -> Option<Play>,
    tell: &'a Tell<'t, F>,
    play: Play,
    /// The one that played last, which only plays again when there is no other.
    last: Name,
    has_list: bool,
}

/// An entry of the list that may play now.
struct Picked {
    name: Name,
    butthurt: Span,
    level: Span,
    from: Source,
}

/// Whose list it is from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Theme,
    Original,
    Ours,
}

impl Source {
    fn home(self, theme: &str) -> Home<'_> {
        match self {
            Self::Theme => Home::Pack(theme),
            Self::Original => Home::Original,
            Self::Ours => Home::Pack(OURS),
        }
    }
}

/// Where the animation that plays is on the card. Both have its text in a file that stays open.
enum Roll<'a> {
    Film(Reel),
    Folder {
        home: Home<'a>,
        name: &'a str,
        text: File,
        /// Where the last picture was, because the next one most often comes after it.
        last: InFolder,
        spelling: Spelling,
    },
}

impl Roll<'_> {
    fn text(&mut self) -> &mut File {
        match self {
            Self::Film(reel) => &mut reel.file,
            Self::Folder { text, .. } => text,
        }
    }
}

impl Picked {
    fn new(entry: &Entry<'_>, from: Source) -> Self {
        Self { name: Name::of(entry.name), butthurt: entry.butthurt, level: entry.level, from }
    }

    fn may_stay(&self, play: &Play) -> bool {
        let entry = Entry { name: self.name.as_str(), butthurt: self.butthurt, level: self.level, weight: 0 };
        play.conditions.allow(&entry)
    }
}

impl<F: From<Piece>> Stage<'_, '_, '_, F> {
    /// As [`Playing`] counts it.
    fn now(&self) -> u32 {
        self.tools.clock.now() as u32
    }

    fn chance(&self) -> [u8; 4] {
        let mut bytes = [0; 4];
        self.tools.random.fill(&mut bytes);
        bytes
    }

    async fn says(&self, piece: Piece) {
        self.tell.fact(piece.into()).await;
    }

    /// Waits for this moment, or for another value of the work.
    async fn wait(&self, moment: u32) -> Option<Play> {
        let left = (moment.wrapping_sub(self.now()) as i32).max(0);
        let end = self.tools.clock.now() + left as u64;
        poll_fn(|cx| match (self.takes)() {
            Some(play) => Poll::Ready(Some(play)),
            None => self.tools.clock.poll_until(cx, end).map(|()| None),
        })
        .await
    }

    /// The person sees the dolphin of the firmware, until it is time to try again or something else may play.
    async fn stand_still(&mut self) {
        self.says(Piece::Stands { has_list: self.has_list }).await;
        let end = self.now().wrapping_add(STANDS);
        while let Some(play) = self.wait(end).await {
            let before = mem::replace(&mut self.play, play);
            if before.theme != self.play.theme || before.conditions != self.play.conditions {
                self.last = Name::default();
                return;
            }
            if before.others != self.play.others {
                return;
            }
        }
    }

    async fn open(&mut self, path: Path<'_>) -> Result<Option<File>, Error> {
        open_from(self.tools.files, path, InFolder::START).await
    }

    /// The film with this name when there is one, and else the folder.
    async fn roll<'n>(&mut self, home: Home<'n>, name: &'n str) -> Result<Option<Roll<'n>>, Error> {
        let film = Line::from_format(format_args!("{}", Path::Film { home, name }));
        let opened = match OnCard::named(film.as_str()) {
            Ok(path) => Reel::open(self.tools.files, path).await,
            Err(error) => Err(error),
        };
        match none_or(opened)? {
            Some(reel) => Ok(reel.ok().map(Roll::Film)),
            None => Ok(self.open(Path::Animation { home, name }).await?.map(|text| Roll::Folder {
                home,
                name,
                text,
                last: InFolder::START,
                spelling: Spelling::Short,
            })),
        }
    }

    /// The list of the theme when it has one, and else the original one, and else that of ours. Says which.
    async fn list(&mut self) -> Result<Option<(File, Source)>, Error> {
        let theme = self.play.theme.clone();
        for from in [Source::Theme, Source::Original, Source::Ours] {
            if from == Source::Theme && theme.as_str().is_empty() {
                continue;
            }
            if let Some(file) = self.open(Path::Manifest(from.home(theme.as_str()))).await? {
                return Ok(Some((file, from)));
            }
        }
        Ok(None)
    }

    /// Goes through the list on the card, so that none of it has to be in memory.
    async fn find<T>(
        &mut self,
        file: &mut File,
        mut each: impl FnMut(&Entry<'_>) -> Option<T>,
    ) -> Result<Option<T>, Error> {
        let conditions = self.play.conditions;
        let mut reader = ManifestReader::new();
        let reading = self.tools.files.read_text(file, Place::START, |part| match reader.read(&part) {
            Ok(Some(entry)) if conditions.allow(&entry) => {
                each(&entry).map_or(ControlFlow::Continue(()), ControlFlow::Break)
            }
            // What is wrong hides nothing else, and was said when the theme was prepared.
            _ => ControlFlow::Continue(()),
        });
        Ok(none_or(reading.await)?.and_then(ControlFlow::break_value))
    }

    /// The one with this name when it still may play, or one by chance. The animations that Momentum has inside its firmware
    /// are not in ours, so they are never among them.
    async fn pick(&mut self, wanted: Option<&str>) -> Result<Option<Picked>, Error> {
        let list = self.list().await?;
        self.has_list = list.is_some();
        let Some((mut file, from)) = list else { return Ok(None) };
        if let Some(wanted) = wanted {
            let is_it = |entry: &Entry<'_>| (entry.name == wanted).then(|| Picked::new(entry, from));
            if let Some(picked) = self.find(&mut file, is_it).await? {
                return Ok(Some(picked));
            }
        }
        let last = self.last.clone();
        let mut tally = Tally::default();
        let count = |entry: &Entry<'_>| {
            tally.add(entry.weight, entry.name == last.as_str());
            None::<()>
        };
        self.find(&mut file, count).await?;
        let Some(mut draw) = tally.draw(u32::from_le_bytes(self.chance())) else { return Ok(None) };
        let takes =
            |entry: &Entry<'_>| draw.takes(entry.weight, entry.name == last.as_str()).then(|| Picked::new(entry, from));
        self.find(&mut file, takes).await
    }

    /// Plays one until it is time for another. Says whether all of it could be read.
    async fn perform(&mut self, picked: &Picked, stood: Option<oxiflipper_packs::Stood>) -> Result<bool, Error> {
        let theme = self.play.theme.clone();
        let (home, name) = (picked.from.home(theme.as_str()), picked.name.as_str());
        let Some(mut roll) = self.roll(home, name).await? else { return Ok(false) };
        let mut reader = AnimationReader::new();
        // A bubble that is wrong is left out.
        let mut each = |part: &Part<'_>| _ = reader.read(part);
        let read = match &mut roll {
            Roll::Film(reel) => reel.text(self.tools.files, each).await,
            Roll::Folder { text, .. } => {
                let each = |part: Part<'_>| {
                    each(&part);
                    ControlFlow::<()>::Continue(())
                };
                self.tools.files.read_text(text, Place::START, each).await.map(|_| true)
            }
        };
        if none_or(read)? != Some(true) {
            return Ok(false);
        }
        let Ok(animation) = reader.finish() else { return Ok(false) };
        let size = animation.size;
        let mut playing = Playing::new(animation, self.play.pace, self.chance()[0], self.now());
        if let Some(stood) = stood {
            playing.stand(stood, self.chance()[0], self.now());
        }
        self.says(Piece::Begins(picked.name.clone())).await;
        let mut bubble = self.bubble(roll.text(), playing.bubbles()).await?;
        self.says(Piece::Bubble(bubble)).await;

        // The numbers of the two pictures that the screen has. An animation that goes between two is read once.
        let (mut shown, mut next) = (None, None);
        loop {
            let number = Some(playing.picture());
            let is_other = shown != number;
            if is_other && next != number {
                if !self.picture(&mut roll, playing.picture(), size).await? {
                    return Ok(false);
                }
                next = number;
            }
            let speaks = bubble.is_some_and(|bubble| playing.shows(&bubble));
            self.says(Piece::Shows { is_other, speaks, stood: playing.stood(self.now()) }).await;
            if is_other {
                mem::swap(&mut shown, &mut next);
            }
            let coming = playing.next_picture();
            if ![shown, next].contains(&Some(coming)) {
                if !self.picture(&mut roll, coming, size).await? {
                    return Ok(false);
                }
                next = Some(coming);
            }

            let turn = loop {
                let step = playing.next_at().unwrap_or_else(|| self.now());
                let end = playing.ends_at().filter(|end| (end.wrapping_sub(step) as i32) < 0);
                let turn = match self.wait(end.unwrap_or(step)).await {
                    Some(play) => match self.follow(play, picked, &mut playing) {
                        Some(turn) => turn,
                        None => return Ok(true),
                    },
                    None if playing.has_ended(self.now()) => return Ok(true),
                    None => playing.tick(self.now(), self.chance()[0]),
                };
                if turn != Turn::Nothing {
                    break turn;
                }
            };
            let before = bubble;
            match (turn, bubble) {
                (Turn::Part, _) => bubble = self.bubble(roll.text(), playing.bubbles()).await?,
                (_, Some(old)) if playing.is_over(&old) => {
                    bubble = self.bubble(roll.text(), Some(old.next)).await?.filter(|new| new.slot == old.slot);
                }
                _ => {}
            }
            if bubble != before {
                self.says(Piece::Bubble(bubble)).await;
            }
        }
    }

    /// Goes on with another value. There is no turn when this one may not play any more.
    fn follow(&mut self, play: Play, picked: &Picked, playing: &mut Playing) -> Option<Turn> {
        let before = mem::replace(&mut self.play, play);
        if before.theme != self.play.theme {
            self.last = Name::default();
            return None;
        }
        if before.others != self.play.others || !picked.may_stay(&self.play) {
            return None;
        }
        if before.pace != self.play.pace {
            playing.set_pace(self.play.pace, self.now());
        }
        let is_pressed = before.pressed != self.play.pressed;
        Some(if is_pressed { playing.press(self.now(), self.chance()[0]) } else { Turn::Nothing })
    }

    /// The first bubble from this place on.
    async fn bubble(&mut self, meta: &mut File, place: Option<Place>) -> Result<Option<Bubble>, Error> {
        let Some(place) = place else { return Ok(None) };
        let mut reader = BubbleReader::default();
        let reading = self.tools.files.read_text(meta, place, |part| {
            reader.read(&part).ok().flatten().map_or(ControlFlow::Continue(()), ControlFlow::Break)
        });
        Ok(none_or(reading.await)?.and_then(ControlFlow::break_value))
    }

    /// Reads a picture and gives it to the screen, as the next one. Says whether it is there and whole.
    async fn picture(&mut self, roll: &mut Roll<'_>, number: u8, size: Size) -> Result<bool, Error> {
        let Tools { files, bench: Bench { picture, piece }, .. } = &mut self.tools;
        let is_whole = match roll {
            // Only drawings in landscape are played yet. Upright, the screen shows them at half the size.
            Roll::Film(reel) => {
                let read = reel.picture(files, (Held::Landscape, number, size), picture, piece).await;
                none_or(read)?.is_some_and(|read| read.is_ok())
            }
            Roll::Folder { home, name, last, spelling, .. } => {
                let path = |spelling| Path::AnimationPicture { home: *home, name, frame: Frame { number, spelling } };
                let mut opened = open_from(files, path(*spelling), *last).await?;
                if opened.is_none() {
                    let other = if *spelling == Spelling::Short { Spelling::TwoDigits } else { Spelling::Short };
                    opened = open_from(files, path(other), *last).await?;
                    *spelling = other;
                }
                let Some(mut file) = opened else { return Ok(false) };
                *last = file.place();
                none_or(one_file(files, &mut file, size, picture, piece).await)?.unwrap_or(false)
            }
        };
        if !is_whole {
            return Ok(false);
        }
        self.says(Piece::Size(size)).await;
        for (rows, at) in self.tools.bench.picture[..size.bytes()].chunks(Piece::DOTS).zip(0..) {
            let mut dots = [0; Piece::DOTS];
            // The first dot is the highest bit in the picture, and the lowest where it is drawn.
            dots.iter_mut().zip(rows).for_each(|(to, from)| *to = from.reverse_bits());
            self.says(Piece::Dots { at, dots }).await;
        }
        Ok(true)
    }
}

async fn open_from(files: &mut Files<'_>, path: Path<'_>, from: InFolder) -> Result<Option<File>, Error> {
    let path = Line::from_format(format_args!("{path}"));
    none_or(match OnCard::named(path.as_str()) {
        Ok(path) => files.open_from(path, from).await,
        Err(error) => Err(error),
    })
}

/// Reads a picture that has a file for itself. Says whether it is whole.
async fn one_file(
    files: &mut Files<'_>,
    file: &mut File,
    size: Size,
    picture: &mut [u8],
    piece: &mut [u8],
) -> Result<bool, Error> {
    let Ok(mut reader) = PictureReader::new(size, picture) else { return Ok(false) };
    let mut at = 0;
    loop {
        let count = files.read(file, at, piece).await?;
        if count == 0 || !reader.read(&piece[..count]) {
            return Ok(reader.finish().is_ok());
        }
        at += count as u64;
    }
}

/// Only a card that is gone ends the work. A file that cannot be read is the same as none.
fn none_or<T>(read: Result<T, Error>) -> Result<Option<T>, Error> {
    match read {
        Ok(read) => Ok(Some(read)),
        Err(Error::Gone) => Err(Error::Gone),
        Err(_) => Ok(None),
    }
}
