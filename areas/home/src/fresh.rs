// SPDX-License-Identifier: GPL-3.0-only

//! What comes by itself, once, after an update: what is new, in the words of the package, and the pictures that it
//! brought, in Momentum's format. The first screen is there while the card is looked at, so a start that has nothing to
//! say is as any other.

use core::{ops::ControlFlow, str};

use oxiflipper_design::{
    Action, Canvas, Content, Icon, Ink, Key, Line, Message, Name, Page as Reading, Picture, Scroll, Signal, Text,
    Touch, Turn, View, brand::MARK,
};
use oxiflipper_files::Place;
use oxiflipper_packages::{news_in, short};
use oxiflipper_packs::{Picture as Dots, PictureReader, Size, Slides, slide_length};
use oxiflipper_ports::{Files, Folder};
use oxiflipper_storage::{Error, File};
use oxiflipper_ui::{Around, Change, End, Ending, Language, Nature, NoOptions, Says, Shown, Sight, Stays};
use oxiflipper_update::{LAST, PICTURES, Step, UNTOLD};

use crate::{
    HOUR,
    words::*,
    work::{Found, Work},
};

/// Where the last update is told whole, with what to do about it.
const DONE_PAGE: &str = "update.done";

/// For a picture of the whole display, or for the longest text of a package.
const ROOM: usize = Size::MOST_BYTES;
/// How much of that comes at once.
pub const PART: usize = 256;

/// With as many pictures as Momentum's introduction, those of the middle go by themselves.
const INTRO: u8 = 7;
const GO_BY: core::ops::Range<u8> = 2..5;
const EACH: u32 = 2_000;

/// How an update ended, as the updater writes it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Outcome {
    Done,
    WithoutFiles,
    /// The new version is there, and cannot read some of what the one of before kept.
    WithoutSettings,
    Failed,
}

impl Outcome {
    fn named(name: &str) -> Option<Self> {
        match name {
            "done" => Some(Self::Done),
            "without files" => Some(Self::WithoutFiles),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }
}

#[derive(Stays)]
enum Page {
    /// There is nothing to show yet, and maybe never.
    Looks,
    News(Scroll),
    /// What there is to say when the package has no words.
    Ended(Outcome),
    Slide {
        at: u8,
        slides: Slides,
    },
}

#[derive(Stays)]
pub struct Fresh {
    page: Page,
    language: Language,
    /// It comes right after the first start, which says enough about an update that went well.
    is_first: bool,
    /// The picture that is on its way. The page stays until it is there.
    wanted: Option<u8>,
    /// Something was found on the card, which is not to come again.
    has_some: bool,
    name: Text<40>,
}

/// What it reads: the words of a package, or the dots of a picture. It is in the [place](crate::shared::Shared) that the
/// screens have together.
#[derive(Stays)]
pub struct Read {
    length: usize,
    room: [u8; ROOM],
}

impl Default for Read {
    fn default() -> Self {
        Self { length: 0, room: [0; ROOM] }
    }
}

impl Read {
    fn text(&self) -> &str {
        let bytes = &self.room[..self.length];
        match str::from_utf8(bytes) {
            Ok(text) => text,
            Err(error) => str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or_default(),
        }
    }
}

pub enum Next {
    Stays(Change),
    /// To the page of another area.
    Goes(&'static str),
    /// `sweeps` is whether the card has something that was shown.
    IsOver {
        sweeps: bool,
    },
}

impl Fresh {
    pub fn new(language: Language, is_first: bool) -> Self {
        Self { page: Page::Looks, language, is_first, wanted: None, has_some: false, name: Text::default() }
    }

    /// The first screen is what the person sees.
    pub const fn is_quiet(&self) -> bool {
        matches!(self.page, Page::Looks)
    }

    pub const fn work(&self) -> Option<Work> {
        match (self.wanted, &self.page) {
            (Some(at), _) => Some(Work::Slide(at)),
            (None, Page::Looks) => Some(Work::Fresh(self.language)),
            (None, _) => None,
        }
    }

    const fn goes_by(&self) -> bool {
        matches!(&self.page, Page::Slide { at, slides }
            if slides.pictures == INTRO && *at >= GO_BY.start && *at < GO_BY.end)
    }

    pub const fn nature(&self) -> Nature {
        let says = match self.page {
            Page::Ended(Outcome::Failed | Outcome::WithoutFiles | Outcome::WithoutSettings) => {
                Says::Signal(Signal::Failed)
            }
            _ => Says::Nothing,
        };
        let end = if self.goes_by() { Some(End::Screen(EACH)) } else { None };
        // What is on the card is there the next time.
        let off_after = if self.is_quiet() { None } else { Some(HOUR) };
        Nature { says, end, off_after, ..Nature::STILL }
    }

    /// The time of the page is over.
    pub fn end(&mut self) {
        if let Page::Slide { at, .. } = self.page
            && self.goes_by()
        {
            self.wanted = self.wanted.or(Some(at + 1));
        }
    }

    pub fn touch(&mut self, touch: Touch, is_ok: bool, around: &Around<'_, '_, NoOptions>) -> Next {
        if touch == Touch::Press(Key::Back) {
            return Next::IsOver { sweeps: true };
        }
        match &mut self.page {
            Page::Ended(Outcome::Failed | Outcome::WithoutFiles | Outcome::WithoutSettings)
                if is_ok && around.has(DONE_PAGE) =>
            {
                (self.page, self.wanted) = (Page::Looks, Some(0));
                return Next::Goes(DONE_PAGE);
            }
            Page::News(_) | Page::Ended(_) if is_ok => self.wanted = Some(0),
            Page::News(scroll) => scroll.touch(touch),
            Page::Slide { at, slides } => {
                let Touch::Press(key) = touch else { return Next::Stays(Change::Stay) };
                // The picture is as on a device that lies on its side, and so are the arrows.
                let turn = around.settings().turn;
                let key = if turn == Turn::Portrait { turn.pressed(key) } else { key };
                let from = self.wanted.unwrap_or(*at);
                match key {
                    Key::Left => self.wanted = from.checked_sub(1).or(self.wanted),
                    _ if from + 1 < slides.pictures => self.wanted = Some(from + 1),
                    _ => return Next::IsOver { sweeps: true },
                }
            }
            Page::Looks | Page::Ended(_) => {}
        }
        Next::Stays(Change::Stay)
    }

    pub fn finds(&mut self, found: &Found, read: &mut Read) -> Change {
        match found {
            Found::Part { at, bytes } => {
                if let Some(room) = read.room.as_chunks_mut::<PART>().0.get_mut(*at) {
                    *room = *bytes;
                }
                return Change::Stay;
            }
            Found::Update { outcome, name, length } => {
                (self.has_some, self.name, read.length) = (true, name.clone(), (*length).min(ROOM));
                self.page = match outcome {
                    Outcome::Done if self.is_first => return Change::Stay,
                    Outcome::Done if !read.text().trim().is_empty() => Page::News(Scroll::default()),
                    outcome => Page::Ended(*outcome),
                };
            }
            Found::Slide { at, slides } if self.wanted == Some(*at) => {
                (self.has_some, self.wanted) = (true, None);
                self.page = Page::Slide { at: *at, slides: *slides };
            }
            // One that cannot be shown would be looked at again at every start.
            Found::BrokenSlide => {
                self.has_some = true;
                return Change::Stay;
            }
            _ => return Change::Stay,
        }
        Change::Opened
    }

    /// The work is over, and may have found nothing.
    pub fn is_over(&mut self, work: &Work, ending: Ending) -> Next {
        match work {
            Work::Fresh(_) if ending == Ending::Done => {
                if self.is_quiet() {
                    self.wanted = Some(0);
                }
                Next::Stays(Change::Stay)
            }
            Work::Slide(at) if self.wanted == Some(*at) => Next::IsOver { sweeps: self.has_some },
            Work::Fresh(_) => Next::IsOver { sweeps: false },
            _ => Next::Stays(Change::Stay),
        }
    }

    pub fn show(&self, read: Option<&Read>, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let press = |words| Some(Action::press(sight.say(words)));
        let title = Name(self.name.as_str());
        let updated = Text::<64>::from_format(format_args!("{} {}", sight.say(UPDATED_TO), short(self.name.as_str())));
        let updated = Name(updated.as_str());
        match &self.page {
            Page::Looks => {}
            Page::News(scroll) => {
                let content = Content::Page(Reading::new(read.map_or("", Read::text), scroll));
                to.view("news", &View { action: press(GOT_IT), ..View::new(updated, content) });
            }
            Page::Ended(outcome) => {
                let (name, title, heading, body) = match outcome {
                    Outcome::Done => ("news.updated", updated, ALL_SET, AS_IT_WAS),
                    Outcome::WithoutFiles => ("news.files", title, FILES_MISSING, NEW_BUT),
                    Outcome::WithoutSettings => ("news.settings", updated, CHECK_SETTINGS, SETTINGS_LOST),
                    Outcome::Failed => ("news.failed", title, NOT_UPDATED, SAME_AS_BEFORE),
                };
                let is_good = *outcome == Outcome::Done;
                let picture = if is_good { Picture::Dolphin } else { Picture::Icon(Icon::Warning) };
                let message = Message { picture, heading: sight.say(heading), body: sight.say(body), progress: None };
                let ok = if !is_good && sight.has(DONE_PAGE) { DETAILS } else { GOT_IT };
                to.view(name, &View { action: press(ok), ..View::new(title, Content::Message(message)) });
            }
            Page::Slide { slides, .. } => {
                let Some(read) = read else { return };
                let dots = Dots { size: slides.size, rows: &read.room };
                let is_portrait = sight.settings.turn == Turn::Portrait;
                let (width, height) = (i32::from(slides.size.width()), i32::from(slides.size.height()));
                let draw = |canvas: &mut Canvas<'_>| {
                    let (across, down) = if is_portrait { (height, width) } else { (width, height) };
                    let place = canvas.area().center(across, down);
                    for y in 0..height {
                        for x in (0..width).filter(|x| dots.is_dark(*x, y)) {
                            // Whole, for whoever turns the device, because words of half their size are none.
                            let (x, y) = if is_portrait { (height - 1 - y, x) } else { (x, y) };
                            canvas.dot(place.x + x, place.y + y, Ink::Dark);
                        }
                    }
                };
                to.view("news.picture", &View::new(sight.say(WHAT_IS_NEW), Content::Drawing(&draw)));
            }
        }
    }

    pub fn scenes(give: &mut dyn FnMut(Self, Read)) {
        let with = |page, text: &str| {
            // No version of ours has more letters.
            let is_long = matches!(page, Page::Ended(Outcome::Done));
            let name = Text::of(if is_long { "Oxiflipper 0.10.12-beta" } else { "Oxiflipper 0.2.0" });
            let mut read = Read { length: text.len(), ..Read::default() };
            read.room[..text.len()].copy_from_slice(text.as_bytes());
            (Self { page, name, ..Self::new(Language::English, false) }, read)
        };
        let text = "A remote learns a whole panel in one go.\nThe list of versions says which one is in use.\n";
        let mut give = |(fresh, read)| give(fresh, read);
        give(with(Page::News(Scroll::default()), text));
        for outcome in [Outcome::Done, Outcome::WithoutFiles, Outcome::WithoutSettings, Outcome::Failed] {
            give(with(Page::Ended(outcome), ""));
        }
        if let Ok(size) = Size::new(128, 64) {
            let (fresh, mut read) = with(Page::Slide { at: 0, slides: Slides { size, pictures: 2 } }, "");
            let edges = (0..128).flat_map(|x| [(x, 0), (x, 63)]).chain((0..64).flat_map(|y| [(0, y), (127, y)]));
            for (x, y) in edges.chain(MARK.dots().map(|(x, y)| (x + 48, y + 16))) {
                read.room[(y * 16 + x / 8) as usize] |= 0x80 >> (x % 8);
            }
            give((fresh, read));
        }
    }
}

/// How the last update ended and what is new in it, while nobody told the person. A package has its words in one language
/// at least.
pub async fn look(files: &mut Files<'_>, language: Language, tell: &mut dyn FnMut(Found)) -> Result<(), Error> {
    if find(files, UNTOLD).await?.is_none() {
        return Ok(());
    }
    let Some(mut file) = find(files, LAST).await? else { return Ok(()) };
    let (mut outcome, mut name, mut folder) = (None, Text::<40>::default(), Text::<64>::default());
    let mut has_lost = false;
    let read = files.read_text(&mut file, Place::START, |part| {
        if let Some(field) = part.field.filter(|_| part.is_first) {
            let value = field.value.beginning().trim();
            match field.key {
                "Result" => outcome = Outcome::named(value),
                "Step" => has_lost = Step::named(value) == Some(Step::Restore),
                "Package" => name = Text::of(value),
                "Folder" => folder = Text::of(value.trim_end_matches('/')),
                _ => {}
            }
        }
        ControlFlow::<()>::Continue(())
    });
    let _ = read.await?;
    let Some(outcome) = outcome.map(|outcome| if has_lost { Outcome::WithoutSettings } else { outcome }) else {
        return Ok(());
    };

    let mut length = 0;
    let other = Language::ALL.into_iter().filter(|other| *other != language);
    for language in [language].into_iter().chain(other).filter(|_| outcome == Outcome::Done) {
        let path = Line::from_format(format_args!("{}/{}", folder.as_str(), news_in(language)));
        let Some(mut file) = find(files, path.as_str()).await? else { continue };
        for at in 0..ROOM / PART {
            let mut bytes = [0; PART];
            let count = files.read(&mut file, (at * PART) as u64, &mut bytes).await?;
            tell(Found::Part { at, bytes });
            length += count;
            if count < PART {
                break;
            }
        }
        break;
    }
    tell(Found::Update { outcome, name, length });
    Ok(())
}

/// One picture of the file, if there is one.
pub async fn slide(files: &mut Files<'_>, wanted: u8, tell: &mut dyn FnMut(Found)) -> Result<(), Error> {
    let Some(mut file) = find(files, PICTURES).await? else { return Ok(()) };
    let mut room = [0; ROOM];
    let Some(slides) = read_slide(files, &mut file, wanted, &mut room).await? else {
        tell(Found::BrokenSlide);
        return Ok(());
    };
    for (at, bytes) in room.as_chunks::<PART>().0.iter().enumerate() {
        tell(Found::Part { at, bytes: *bytes });
    }
    tell(Found::Slide { at: wanted, slides });
    Ok(())
}

/// Nothing for a file that is not whole, or that is something else.
async fn read_slide(
    files: &mut Files<'_>,
    file: &mut File,
    wanted: u8,
    room: &mut [u8; ROOM],
) -> Result<Option<Slides>, Error> {
    let mut start = [0; Slides::BYTES];
    let count = files.read(file, 0, &mut start).await?;
    let Ok(slides) = Slides::read(&start[..count]) else { return Ok(None) };
    let mut place = Slides::BYTES as u64;
    let mut number = 0;
    let mut left = loop {
        let mut length = [0; Slides::LENGTH];
        let count = files.read(file, place, &mut length).await?;
        let Ok(length) = slide_length(&length[..count]) else { return Ok(None) };
        place += Slides::LENGTH as u64;
        if number == wanted {
            break usize::from(length);
        }
        place += u64::from(length);
        number += 1;
    };
    let Ok(mut reader) = PictureReader::new(slides.size, room) else { return Ok(None) };
    let mut piece = [0; 64];
    while left > 0 {
        let most = left.min(piece.len());
        let count = files.read(file, place, &mut piece[..most]).await?;
        if count == 0 || !reader.read(&piece[..count]) {
            break;
        }
        (place, left) = (place + count as u64, left - count);
    }
    Ok(reader.finish().is_ok().then_some(slides))
}

/// What was shown does not come again.
pub async fn sweep(files: &mut Files<'_>) -> Result<(), Error> {
    for path in [UNTOLD, PICTURES] {
        match files.delete(Folder::CARD.path(path)?).await {
            Ok(()) | Err(Error::NotFound) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

async fn find(files: &mut Files<'_>, path: &str) -> Result<Option<File>, Error> {
    match files.open(Folder::CARD.path(path)?).await {
        Ok(file) => Ok(Some(file)),
        Err(Error::NotFound | Error::NotAFolder | Error::IsAFolder) => Ok(None),
        Err(error) => Err(error),
    }
}
