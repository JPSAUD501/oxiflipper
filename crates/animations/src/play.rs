// SPDX-License-Identifier: GPL-3.0-only

use core::{future::poll_fn, mem, ops::ControlFlow, task::Poll};

use oxiflipper_app::Tell;
use oxiflipper_design::Line;
use oxiflipper_files::Place;
use oxiflipper_packs::{
    AnimationReader, Bubble, BubbleReader, Dark, Entry, Form, Frame, Home, ManifestReader, Path, PictureReader,
    Playing, Size, Span, Spelling, Stood, Tally, Together, Turn,
};
use oxiflipper_ports::{Clock, Files, Path as OnCard, Random};
use oxiflipper_storage::{Error, File};

use crate::{Name, Piece, Play};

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
    let mut stage = Stage { tools, takes, tell, play: first.clone(), last: Name::default() };
    let mut paused = stage.play.goes_on.take();
    loop {
        let resumed = paused.take();
        let picked = stage.pick(resumed.as_ref().map(|paused| paused.name.as_str())).await?;
        let plays = match picked {
            Some(picked) => {
                stage.last = picked.name.clone();
                let stood = resumed.filter(|paused| paused.name == picked.name).map(|paused| paused.stood);
                stage.show(&picked, stood).await?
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
}

/// An entry of the list that may play now.
struct Picked {
    name: Name,
    butthurt: Span,
    level: Span,
    from: Source,
    /// What its theme says of all of its animations.
    dark: Dark,
}

/// Why an animation is not on the stage any more.
enum End {
    /// It is time for another one.
    Over,
    /// Not all of it could be read.
    Unread,
    /// The person holds the display another way, and it was here by then.
    Turned(Stood),
}

/// Where the pictures of an animation are.
enum Pictures {
    /// In a file for each, for the display held across.
    Each,
    Together {
        file: File,
        form: Form,
    },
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

impl Picked {
    fn new(entry: &Entry<'_>, from: Source) -> Self {
        Self { name: Name::of(entry.name), butthurt: entry.butthurt, level: entry.level, from, dark: entry.dark }
    }

    fn may_stay(&self, play: &Play) -> bool {
        let entry =
            Entry { name: self.name.as_str(), butthurt: self.butthurt, level: self.level, weight: 0, dark: self.dark };
        play.conditions.allow(&entry)
    }
}

impl<F: From<Piece>> Stage<'_, '_, '_, F> {
    /// As [`Playing`] counts it.
    fn now(&self) -> u32 {
        self.tools.clock.now() as u32
    }

    /// It is no secret, so the clock does where there are no numbers for a moment.
    fn chance(&self) -> [u8; 4] {
        let mut bytes = [0; 4];
        // Nobody is harmed by one that can be guessed, so the time does when there is no other.
        if self.tools.random.fill(&mut bytes).is_err() { self.now().to_le_bytes() } else { bytes }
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
        self.says(Piece::Stands).await;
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
        let path = Line::from_format(format_args!("{path}"));
        let opened = match OnCard::named(path.as_str()) {
            Ok(path) => self.tools.files.open(path).await,
            Err(error) => Err(error),
        };
        opened.map(Some).or_else(none_of)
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
        match reading.await {
            Ok(flow) => Ok(flow.break_value()),
            Err(error) => none_of(error),
        }
    }

    /// The one with this name when it still may play, or one by chance. The animations that Momentum has inside its firmware
    /// are not in ours, so they are never among them.
    async fn pick(&mut self, wanted: Option<&str>) -> Result<Option<Picked>, Error> {
        let Some((mut file, from)) = self.list().await? else { return Ok(None) };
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

    /// Plays one until it is time for another, with the pictures for how the display is held when it has them. Says whether
    /// all of it could be read.
    async fn show(&mut self, picked: &Picked, mut stood: Option<Stood>) -> Result<bool, Error> {
        'turned: loop {
            let forms = match self.play.form {
                Form::Wide => &[Form::Wide][..],
                Form::Upright => &[Form::Upright, Form::Wide],
            };
            for form in forms {
                match self.perform(picked, *form, stood).await? {
                    End::Over => return Ok(true),
                    End::Unread => {}
                    End::Turned(at) => {
                        // The steps are others there.
                        stood = Some(Stood { step: 0, ..at });
                        continue 'turned;
                    }
                }
            }
            return Ok(false);
        }
    }

    async fn perform(&mut self, picked: &Picked, form: Form, stood: Option<Stood>) -> Result<End, Error> {
        let theme = self.play.theme.clone();
        let (home, name) = (picked.from.home(theme.as_str()), picked.name.as_str());
        let Some(mut meta) = self.open(Path::Animation { home, name, form }).await? else { return Ok(End::Unread) };
        let mut reader = AnimationReader::of(form);
        let reading = self.tools.files.read_text(&mut meta, Place::START, |part| {
            // A bubble that is wrong is left out.
            let _ = reader.read(&part);
            ControlFlow::<()>::Continue(())
        });
        if let Err(error) = reading.await {
            return none_of::<()>(error).map(|_| End::Unread);
        }
        let Ok(animation) = reader.finish() else { return Ok(End::Unread) };
        let size = animation.size;
        let dark = if animation.dark == Dark::Turns { picked.dark } else { animation.dark };
        let mut pictures = match (self.open(Path::Together { home, name, form }).await?, form) {
            (Some(file), _) => Pictures::Together { file, form },
            (None, Form::Wide) => Pictures::Each,
            (None, Form::Upright) => return Ok(End::Unread),
        };
        let mut playing = Playing::new(animation, self.play.pace, self.chance()[0], self.now());
        if let Some(stood) = stood {
            playing.stand(stood, self.chance()[0], self.now());
        }
        self.says(Piece::Begins(picked.name.clone())).await;
        let mut bubble = self.bubble(&mut meta, playing.bubbles()).await?;
        self.says(Piece::Bubble(bubble)).await;

        // The numbers of the two pictures that the screen has. An animation that goes between two is read once.
        let (mut shown, mut next) = (None, None);
        loop {
            let number = Some(playing.picture());
            let is_other = shown != number;
            if is_other && next != number {
                if !self.picture(home, name, playing.picture(), size, dark, &mut pictures).await? {
                    return Ok(End::Unread);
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
                if !self.picture(home, name, coming, size, dark, &mut pictures).await? {
                    return Ok(End::Unread);
                }
                next = Some(coming);
            }

            let turn = loop {
                let step = playing.next_at().unwrap_or_else(|| self.now());
                let end = playing.ends_at().filter(|end| (end.wrapping_sub(step) as i32) < 0);
                let turn = match self.wait(end.unwrap_or(step)).await {
                    Some(play) => match self.follow(play, picked, &mut playing) {
                        ControlFlow::Continue(turn) => turn,
                        ControlFlow::Break(end) => return Ok(end),
                    },
                    None if playing.has_ended(self.now()) => return Ok(End::Over),
                    None => playing.tick(self.now(), self.chance()[0]),
                };
                if turn != Turn::Nothing {
                    break turn;
                }
            };
            let before = bubble;
            match (turn, bubble) {
                (Turn::Part, _) => bubble = self.bubble(&mut meta, playing.bubbles()).await?,
                (_, Some(old)) if playing.is_over(&old) => {
                    bubble = self.bubble(&mut meta, Some(old.next)).await?.filter(|new| new.slot == old.slot);
                }
                _ => {}
            }
            if bubble != before {
                self.says(Piece::Bubble(bubble)).await;
            }
        }
    }

    /// Goes on with another value, or says why this one may not play any more.
    fn follow(&mut self, play: Play, picked: &Picked, playing: &mut Playing) -> ControlFlow<End, Turn> {
        let before = mem::replace(&mut self.play, play);
        if before.theme != self.play.theme {
            self.last = Name::default();
            return ControlFlow::Break(End::Over);
        }
        if before.others != self.play.others || !picked.may_stay(&self.play) {
            return ControlFlow::Break(End::Over);
        }
        if before.form != self.play.form {
            return ControlFlow::Break(End::Turned(playing.stood(self.now())));
        }
        if before.pace != self.play.pace {
            playing.set_pace(self.play.pace, self.now());
        }
        let is_pressed = before.pressed != self.play.pressed;
        let turn = if is_pressed { playing.press(self.now(), self.chance()[0]) } else { Turn::Nothing };
        ControlFlow::Continue(turn)
    }

    /// The first bubble from this place on.
    async fn bubble(&mut self, meta: &mut File, place: Option<Place>) -> Result<Option<Bubble>, Error> {
        let Some(place) = place else { return Ok(None) };
        let mut reader = BubbleReader::default();
        let reading = self.tools.files.read_text(meta, place, |part| {
            reader.read(&part).ok().flatten().map_or(ControlFlow::Continue(()), ControlFlow::Break)
        });
        match reading.await {
            Ok(flow) => Ok(flow.break_value()),
            Err(error) => none_of(error),
        }
    }

    /// Reads a picture and gives it to the screen, as the next one. Says whether it is there and whole.
    async fn picture(
        &mut self,
        home: Home<'_>,
        name: &str,
        number: u8,
        size: Size,
        dark: Dark,
        pictures: &mut Pictures,
    ) -> Result<bool, Error> {
        let mut own;
        let (file, mut at, form) = match pictures {
            Pictures::Each => {
                let path = |spelling| Path::AnimationPicture { home, name, frame: Frame { number, spelling } };
                own = self.open(path(Spelling::Short)).await?;
                if own.is_none() {
                    own = self.open(path(Spelling::TwoDigits)).await?;
                }
                let Some(file) = &mut own else { return Ok(false) };
                (file, 0, Form::Wide)
            }
            Pictures::Together { file, form } => {
                let mut place = [0; Together::PLACE];
                let count = match self.tools.files.read(file, Together::at(number), &mut place).await {
                    Ok(count) => count,
                    Err(error) => return none_of::<()>(error).map(|_| false),
                };
                let Some(at) = Together::place(&place[..count]) else { return Ok(false) };
                (file, at, *form)
            }
        };
        let Bench { picture, piece } = &mut *self.tools.bench;
        let Ok(mut reader) = PictureReader::new(size, picture) else { return Ok(false) };
        loop {
            let count = match self.tools.files.read(file, at, piece).await {
                Ok(count) => count,
                Err(error) => return none_of::<()>(error).map(|_| false),
            };
            if count == 0 || !reader.read(&piece[..count]) {
                break;
            }
            at += count as u64;
        }
        if reader.finish().is_err() {
            return Ok(false);
        }
        let stays = dark.stays(size, &self.tools.bench.picture[..size.bytes()]);
        self.says(Piece::Size { size, form, stays }).await;
        for (rows, at) in self.tools.bench.picture[..size.bytes()].chunks(Piece::DOTS).zip(0..) {
            let mut dots = [0; Piece::DOTS];
            // The first dot is the highest bit in the picture, and the lowest where it is drawn.
            dots.iter_mut().zip(rows).for_each(|(to, from)| *to = from.reverse_bits());
            self.says(Piece::Dots { at, dots }).await;
        }
        Ok(true)
    }
}

/// Only a card that is gone ends the work. A file that cannot be read is the same as none.
fn none_of<T>(error: Error) -> Result<Option<T>, Error> {
    if error == Error::Gone { Err(error) } else { Ok(None) }
}
