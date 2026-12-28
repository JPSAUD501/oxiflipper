// SPDX-License-Identifier: GPL-3.0-only

//! Shows the pictures in a save of a Game Boy Camera, and turns them into images. It reads the `.sav` files that
//! Momentum's MALVEKE apps read out of a cartridge, or any other program, and saves its images where they do.

#![no_std]
#![forbid(unsafe_code)]

mod draw;
mod icon;
mod sample;
mod settings;
mod words;

pub mod palettes;
pub mod photo;

use oxiflipper_design::{
    Action, Canvas, Content, Detail, Icon, Key, Label, Line, List, Message, Name, Picture, Progress, Row, Signal,
    Touch, Turn, View, leap, step,
};
use oxiflipper_kit::{About, Answer, App, Ask, Both, Card, Change, Group, Language, License, Origin, Over};
use oxiflipper_kit::{Scene, Step, Trouble, With, free_file, name_of};

use draw::{Shown, steps};
use palettes::PALETTES;
use photo::{Image, Photo};
use settings::Settings;
use words::{WORDS, Words};

const ENDS: &str = ".sav";
const FOLDER: &str = "photos";
const PHOTO: Both<&str> = Both { english: "Photo", portuguese: "Foto" };
/// Where Momentum's app looks first. The list opens as deep in it as there are folders.
const SAVES: &str = "/ext/apps_data/malveke/rams/";

pub struct GbPhoto {
    screen: Screen,
    album: Option<Album>,
    /// The one that is seen or saved.
    photo: Photo,
    /// What the images that are saved together are called, before the number of each.
    name: Line,
    settings: Settings,
    /// As they are on the card.
    kept: Settings,
    /// It was opened with a file, so there is no first screen to go back to.
    has_no_start: bool,
}

/// A save with pictures in it.
struct Album {
    file: Line,
    count: usize,
    /// A bit for each picture.
    deleted: u32,
    /// Those that were saved with these colors.
    saved: u32,
}

#[derive(Clone, Copy)]
enum Screen {
    Start,
    Album {
        selected: usize,
    },
    /// The one at this place, whole or as large as it is.
    Photo {
        at: usize,
        step: Option<usize>,
    },
    Colors {
        selected: usize,
    },
    Saving(Job),
    Saved(Job),
    /// The file has no room for a picture.
    NoPhotos,
    Problem(Trouble, Then),
}

/// What there is to try again.
#[derive(Clone, Copy)]
enum Then {
    Choose,
    See(usize),
    Save(Job),
}

/// Saves many of them, one in each wake.
#[derive(Clone, Copy)]
struct Job {
    /// Whether the deleted ones are left out.
    only_kept: bool,
    /// The next one.
    at: usize,
    is_read: bool,
    saved: usize,
    total: usize,
    due: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    See,
    SaveAll,
    SaveAlbum,
    Colors,
    Mark,
    Another,
}

impl Album {
    fn open(file: Line, with: &mut With<'_>) -> Result<Option<Self>, Trouble> {
        let count = photo::count(with.files.size(file.as_str())?);
        if count == 0 {
            return Ok(None);
        }
        let deleted = photo::deleted(with.files, file.as_str())? & ((1 << count) - 1);
        Ok(Some(Self { file, count, deleted, saved: 0 }))
    }

    const fn is_deleted(&self, at: usize) -> bool {
        self.deleted >> at & 1 == 1
    }

    fn total(&self, only_kept: bool) -> usize {
        self.count - if only_kept { self.deleted.count_ones() as usize } else { 0 }
    }

    /// Without the ones that are deleted there is only something else to save when there are both.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let has_both = self.deleted != 0 && self.total(true) > 0;
        [Entry::See, Entry::SaveAll].into_iter().chain(has_both.then_some(Entry::SaveAlbum)).chain([
            Entry::Colors,
            Entry::Mark,
            Entry::Another,
        ])
    }

    fn row_of(&self, entry: Entry) -> usize {
        self.entries().position(|other| other == entry).unwrap_or(0)
    }
}

/// Most of them are names that somebody gave them.
fn colors_name(at: usize, words: &Words) -> Label<'static> {
    words.first_colors.get(at).map_or_else(|| Name(PALETTES[at].name).into(), |name| (*name).into())
}

fn choose(at: Option<&Line>, words: &'static Words) -> Change {
    let at = at.cloned().unwrap_or_else(|| Line::from_format(format_args!("{SAVES}-")));
    Change::Ask(Ask::Browse {
        title: words.choose_file,
        ends: &[ENDS],
        empty: words.none_yet,
        top: "/ext",
        at: Some(at),
    })
}

const fn message<'a>(icon: Icon, heading: &'a str, body: &'a str) -> Message<'a> {
    Message { picture: Picture::Icon(icon), heading, body, progress: None }
}

impl GbPhoto {
    fn open_album(&mut self, file: Line, with: &mut With<'_>) -> Change {
        self.screen = match Album::open(file, with) {
            Ok(Some(album)) => {
                self.album = Some(album);
                Screen::Album { selected: 0 }
            }
            Ok(None) => Screen::NoPhotos,
            Err(trouble) => Screen::Problem(trouble, Then::Choose),
        };
        Change::Opened
    }

    fn load(&mut self, at: usize, with: &mut With<'_>) -> Result<(), Trouble> {
        let album = self.album.as_ref().ok_or(Trouble::Gone)?;
        self.photo.load(with.files, album.file.as_str(), at)
    }

    /// The picture in memory goes to the card.
    fn save(&mut self, at: usize, with: &mut With<'_>) -> Result<(), Trouble> {
        let mut image = Image::new(&self.photo, &PALETTES[self.settings.palette].colors);
        let file = Line::from_format(format_args!("{}-{at}.bmp", self.name.as_str()));
        let file = free_file(with.files, FOLDER, file.as_str())?;
        with.files.save(file.as_str(), Over::Nothing, &mut |piece| image.fill(piece))?;
        if let Some(album) = &mut self.album {
            album.saved |= 1 << at;
        }
        Ok(())
    }

    /// `done` is what it is to the person when the picture is there.
    fn see(&mut self, at: usize, step: Option<usize>, done: Change, with: &mut With<'_>) -> Change {
        match self.load(at, with) {
            Ok(()) => {
                self.screen = Screen::Photo { at, step };
                done
            }
            Err(trouble) => self.problem(trouble, Then::See(at)),
        }
    }

    fn problem(&mut self, trouble: Trouble, then: Then) -> Change {
        self.screen = Screen::Problem(trouble, then);
        Change::Opened
    }

    fn save_many(&mut self, only_kept: bool, with: &mut With<'_>) -> Change {
        let Some(album) = &self.album else { return Change::Stay };
        let total = album.total(only_kept);
        self.name = with.new_name(PHOTO.of(with.language));
        self.screen = Screen::Saving(Job { only_kept, at: 0, is_read: false, saved: 0, total, due: with.now });
        Change::Opened
    }

    /// A piece of the work: it reads one, or saves the one that was read.
    fn work(&mut self, mut job: Job, with: &mut With<'_>) -> Change {
        let Some(album) = &self.album else { return Change::Stay };
        job.due = with.now;
        if !job.is_read {
            let is_next = |at: &usize| !(job.only_kept && album.is_deleted(*at));
            let Some(next) = (job.at..album.count).find(is_next) else {
                self.screen = Screen::Saved(job);
                return Change::Says(Signal::Done);
            };
            job.at = next;
        }
        let result = if job.is_read { self.save(job.at, with) } else { self.load(job.at, with) };
        if let Err(trouble) = result {
            // The one that did not work is read and saved again.
            self.problem(trouble, Then::Save(Job { is_read: false, ..job }));
            return Change::Says(Signal::Failed);
        }
        if job.is_read {
            job.saved += 1;
            job.at += 1;
        }
        job.is_read = !job.is_read;
        self.screen = Screen::Saving(job);
        Change::Progress
    }

    fn touch_album(&mut self, selected: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        let is_sideways = matches!(touch, Touch::Press(Key::Left | Key::Right));
        let Some(album) = &self.album else { return Change::Stay };
        match album.entries().nth(selected) {
            Some(Entry::See) if is_ok => return self.see(0, None, Change::Opened, with),
            Some(Entry::SaveAll) if is_ok => return self.save_many(false, with),
            Some(Entry::SaveAlbum) if is_ok => return self.save_many(true, with),
            Some(Entry::Colors) if is_ok => {
                self.screen = Screen::Colors { selected: self.settings.palette };
                return Change::Opened;
            }
            Some(Entry::Mark) if is_ok || is_sideways => {
                self.settings.marks_deleted = !self.settings.marks_deleted;
            }
            Some(Entry::Another) if is_ok => return choose(Some(&album.file), words),
            _ => self.screen = Screen::Album { selected: step(selected, album.entries().count(), touch) },
        }
        Change::Moved
    }

    fn touch_photo(&mut self, at: usize, step: Option<usize>, touch: Touch, with: &mut With<'_>) -> Change {
        let Some(album) = &self.album else { return Change::Stay };
        let (Touch::Press(key) | Touch::Repeat(key)) = touch else { return Change::Stay };
        let last = steps(with.turn == Turn::Portrait);
        let step = match key {
            Key::Left | Key::Right => {
                let steps = if key == Key::Left { album.count - 1 } else { 1 };
                let next = (at + steps) % album.count;
                return self.see(next, step, Change::Moved, with);
            }
            Key::Down => Some(step.map_or(0, |step| (step + 1).min(last))),
            Key::Up => step.and_then(|step| step.min(last).checked_sub(1)),
            Key::Ok if touch == Touch::Press(Key::Ok) => {
                self.name = with.new_name(PHOTO.of(with.language));
                return match self.save(at, with) {
                    Ok(()) => Change::Says(Signal::Done),
                    Err(trouble) => self.problem(trouble, Then::See(at)),
                };
            }
            Key::Ok | Key::Back => return Change::Stay,
        };
        self.screen = Screen::Photo { at, step };
        Change::Moved
    }

    fn return_to(&mut self, entry: Entry) -> Change {
        self.screen = match &self.album {
            Some(album) => Screen::Album { selected: album.row_of(entry) },
            None => Screen::Start,
        };
        Change::Returned
    }

    fn show_album(&self, album: &Album, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let count = |only_kept| Line::from_format(format_args!("{}", album.total(only_kept)));
            match album.entries().nth(at) {
                Some(Entry::See) => show(Row::new(words.see, Action::press(words.open))),
                Some(Entry::SaveAll) => {
                    let count = count(false);
                    let detail = Detail::Text(count.as_str().into());
                    show(Row::new(words.save_all, Action::press(words.save)).detail(detail));
                }
                Some(Entry::SaveAlbum) => {
                    let count = count(true);
                    let detail = Detail::Text(count.as_str().into());
                    show(Row::new(words.save_album, Action::press(words.save)).detail(detail));
                }
                Some(Entry::Colors) => {
                    let detail = Detail::Text(colors_name(self.settings.palette, words));
                    show(Row::new(words.colors, Action::press(words.change)).detail(detail));
                }
                Some(Entry::Mark) => {
                    let detail = Detail::Choice(words.marks[usize::from(self.settings.marks_deleted)].into());
                    show(Row::new(words.mark, Action::press(words.change)).detail(detail));
                }
                Some(Entry::Another) => show(Row::of(Action::press(words.another))),
                None => {}
            }
        };
        let list = List { count: album.entries().count(), selected, row: &row, empty: None };
        show(&View::new(Name(name_of(album.file.as_str(), ENDS)), Content::List(list)));
    }

    fn show_colors(&self, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let detail = Detail::Chosen(at == self.settings.palette);
            show(Row::new(colors_name(at, words), Action::press(words.pick)).detail(detail));
        };
        let list = List { count: PALETTES.len(), selected, row: &row, empty: None };
        show(&View::new(words.colors, Content::List(list)));
    }
}

impl App for GbPhoto {
    const ABOUT: About = About {
        id: "malveke_gb_photo",
        name: Both { english: "GB Photo", portuguese: "Foto GB" },
        purpose: Both {
            english: "Turns the photos of a Game Boy Camera into images",
            portuguese: "Transforma as fotos de uma Game Boy Camera em imagens",
        },
        group: Group::Gpio,
        folder: "malveke",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/EstebanFuentealba/MALVEKE-Flipper-Zero",
            authors: "Esteban Fuentealba",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const OPENS: &'static [&'static str] = &[ENDS];

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: CAMERA, steps: &[] },
        Scene { name: "the files", card: CAMERA, steps: &[Step::Press(Key::Ok)] },
        Scene { name: "a file", card: CAMERA, steps: OPEN },
        Scene {
            name: "the end of its list",
            card: CAMERA,
            steps: &[OPEN[0], OPEN[1], Step::Press(Key::Up), Step::Press(Key::Up)],
        },
        Scene { name: "a photo", card: CAMERA, steps: &[OPEN[0], OPEN[1], Step::Press(Key::Ok)] },
        Scene {
            name: "one that was deleted",
            card: CAMERA,
            steps: &[OPEN[0], OPEN[1], Step::Press(Key::Ok), Step::Press(Key::Right)],
        },
        Scene {
            name: "one that is saved",
            card: CAMERA,
            steps: &[OPEN[0], OPEN[1], Step::Press(Key::Ok), Step::Press(Key::Ok)],
        },
        Scene {
            name: "a photo as large as it is",
            card: CAMERA,
            steps: &[OPEN[0], OPEN[1], Step::Press(Key::Ok), Step::Press(Key::Down)],
        },
        Scene {
            name: "its other end, deleted",
            card: CAMERA,
            steps: &[
                OPEN[0],
                OPEN[1],
                Step::Press(Key::Ok),
                Step::Press(Key::Right),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
            ],
        },
        Scene {
            name: "the colors",
            card: CAMERA,
            steps: &[
                OPEN[0],
                OPEN[1],
                Step::Press(Key::Down),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Press(Key::Right),
                Step::Press(Key::Right),
                Step::Press(Key::Right),
                Step::Press(Key::Right),
                Step::Press(Key::Right),
                Step::Press(Key::Right),
                Step::Press(Key::Right),
                Step::Press(Key::Left),
                Step::Press(Key::Left),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
            ],
        },
        Scene {
            name: "all are saved",
            card: CAMERA,
            steps: &[OPEN[0], OPEN[1], Step::Press(Key::Down), Step::Press(Key::Ok), Step::Wait(1000)],
        },
        Scene {
            name: "the card is gone",
            card: CAMERA,
            steps: &[OPEN[0], OPEN[1], Step::PullCard, Step::Press(Key::Down), Step::Press(Key::Ok), Step::Wait(1000)],
        },
        Scene {
            name: "a save of something else",
            card: Card::In(&[("rams/Game.sav", "It is only a game")]),
            steps: OPEN,
        },
        Scene { name: "no files", card: Card::In(&[]), steps: &[Step::Press(Key::Ok)] },
        Scene { name: "no card", card: Card::Out, steps: &[Step::Press(Key::Ok)] },
    ];

    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        let settings = Settings::load(with.files);
        let has_no_start = file.is_some();
        let (screen, album) = (Screen::Start, None);
        let mut app =
            Self { screen, album, photo: Photo::EMPTY, name: Line::default(), settings, kept: settings, has_no_start };
        if let Some(file) = file {
            app.open_album(Line::from_format(format_args!("{file}")), with);
        }
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let mut tell = |message, action: Option<&str>| {
            show(&View { action: action.map(Action::press), ..View::new(words.title, Content::Message(message)) });
        };
        match (self.screen, &self.album) {
            (Screen::Album { selected }, Some(album)) => self.show_album(album, selected, words, show),
            (Screen::Photo { at, step }, Some(album)) => {
                let shown = Shown {
                    photo: &self.photo,
                    number: at + 1,
                    count: album.count,
                    is_deleted: self.settings.marks_deleted && album.is_deleted(at),
                    is_saved: album.saved >> at & 1 == 1,
                    step,
                    words,
                };
                let draw = |canvas: &mut Canvas<'_>| shown.draw(canvas);
                show(&View::new("", Content::Drawing(&draw)));
            }
            (Screen::Colors { selected }, _) => self.show_colors(selected, words, show),
            (Screen::Saving(job), _) => {
                let (number, total) = ((job.saved + 1).min(job.total), job.total);
                let heading = Line::from_format(format_args!("{} {number} {} {total}", words.saving, words.of));
                let halves = 2 * job.saved + usize::from(job.is_read);
                let progress = Some(Progress::Known((halves * 50 / total.max(1)) as u8));
                let message = Message { progress, ..message(Icon::SdCard, heading.as_str(), "") };
                show(&View { back: Some(words.stops), ..View::new(words.title, Content::Message(message)) });
            }
            (Screen::Saved(job), _) => {
                let heading = match job.saved {
                    1 => Line::from_format(format_args!("{}", words.one_saved)),
                    count => Line::from_format(format_args!("{count} {}", words.all_saved)),
                };
                let is_whole = job.saved == job.total;
                let title = if is_whole { words.title } else { words.stopped };
                let icon = if is_whole { Icon::Check } else { Icon::Stop };
                let body = if job.saved == 0 { "" } else { words.place };
                let message = message(icon, heading.as_str(), body);
                show(&View { action: Some(Action::press(words.done)), ..View::new(title, Content::Message(message)) });
            }
            (Screen::NoPhotos, _) => {
                tell(message(Icon::Warning, words.no_photos, words.no_photos_body), Some(words.pick));
            }
            (Screen::Problem(trouble, then), _) => {
                let action = if let Then::Choose = then { words.pick } else { words.again };
                tell(trouble.message(language), Some(action));
            }
            (Screen::Start | Screen::Album { .. } | Screen::Photo { .. }, _) => {
                tell(message(Icon::Game, words.start, words.start_body), Some(words.pick));
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        match self.screen {
            Screen::Start | Screen::NoPhotos | Screen::Problem(_, Then::Choose) if is_ok => {
                choose(self.album.as_ref().map(|album| &album.file), words)
            }
            Screen::Album { selected } => self.touch_album(selected, touch, is_ok, with),
            Screen::Photo { at, step } => self.touch_photo(at, step, touch, with),
            Screen::Colors { selected } if is_ok => {
                if self.settings.palette != selected {
                    self.settings.palette = selected;
                    // With these colors none is saved yet.
                    self.album.iter_mut().for_each(|album| album.saved = 0);
                }
                self.return_to(Entry::Colors)
            }
            Screen::Colors { selected } => {
                self.screen = Screen::Colors { selected: leap(selected, PALETTES.len(), touch) };
                Change::Moved
            }
            Screen::Saved(_) if is_ok => self.return_to(Entry::See),
            Screen::Problem(_, Then::See(at)) if is_ok => self.see(at, None, Change::Opened, with),
            Screen::Problem(_, Then::Save(job)) if is_ok => {
                self.screen = Screen::Saving(Job { due: with.now, ..job });
                Change::Opened
            }
            Screen::Start | Screen::NoPhotos | Screen::Saving(_) | Screen::Saved(_) | Screen::Problem(..) => {
                Change::Stay
            }
        }
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        Some(match self.screen {
            Screen::Start => return None,
            Screen::Album { .. } | Screen::NoPhotos | Screen::Problem(_, Then::Choose) if self.has_no_start => {
                return None;
            }
            Screen::Album { .. } | Screen::NoPhotos | Screen::Problem(_, Then::Choose) => {
                self.screen = Screen::Start;
                Change::Returned
            }
            Screen::Photo { .. } | Screen::Saved(_) | Screen::Problem(_, Then::See(_)) => self.return_to(Entry::See),
            Screen::Colors { .. } => self.return_to(Entry::Colors),
            // What was saved until now is there, and they are told how many.
            Screen::Saving(job) | Screen::Problem(_, Then::Save(job)) => {
                self.screen = Screen::Saved(job);
                Change::Opened
            }
        })
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        match answer {
            Answer::File(file) => self.open_album(file.clone(), with),
            _ => Change::Returned,
        }
    }

    fn wakes(&self) -> Option<u32> {
        if let Screen::Saving(job) = self.screen { Some(job.due) } else { None }
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        if let Screen::Saving(job) = self.screen { self.work(job, with) } else { Change::Stay }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        if self.settings != self.kept && self.settings.save(with.files).is_ok() {
            self.kept = self.settings;
        }
    }
}

const CAMERA: Card = Card::In(&[("rams/GAMEBOYCAMERA.sav", sample::SAVE)]);
const OPEN: &[Step] = &[Step::Press(Key::Ok), Step::Press(Key::Ok)];
