// SPDX-License-Identifier: GPL-3.0-only

//! Draws icons and small animations of up to 128 by 64 dots, and gives them to a computer as PNG, C code, XBM or BMX.
//!
//! Momentum has the app IconEdit for this, which has no license, so nothing here comes from its source. What it does was
//! recorded by a program that stays elsewhere, and is in `recorded/apps/iconedit.golden`.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

pub mod album;
mod draw;
mod icon;
pub mod pen;
pub mod png;
pub mod read;
mod shape;
pub mod store;
mod words;
mod write;

use oxiflipper_design::{
    Action, Canvas, Content, Detail, Icon, Key, Line, List, Message, Name, Page, Picture, Question, Row, Scroll, Tabs,
    Touch, Turn, View, cut, is_same_name, step, within,
};
use oxiflipper_kit::{
    About, Answer, App, Ask, Both, Card, Change, End, Group, Language, Origin, Part as Hardware, Right, Rights, Scene,
    Step, Stroke, Through, Trouble, Typed, With, name_of, try_again,
};

use album::{Album, RATES, Size};
use draw::{LARGEST, draw_canvas, draw_choice, draw_view, zoom, zoom_text};
use pen::{Pen, Tool};
use read::{Fault, open};
use store::{Draft, Format, Frames, Own, Part, Target};
use words::{WORDS, Words};

pub struct IconEdit {
    album: Album,
    name: Line,
    /// The person gave the name, and it is not only the one that every new picture has.
    is_named: bool,
    /// The folder of its files: see [`Target::place`].
    place: Line,
    own: Own,
    is_unsaved: bool,
    /// Where it waits for the next time, when it is not saved.
    draft: Option<Draft>,
    /// The draft has every change.
    is_kept: bool,
    pen: Pen,
    screen: Screen,
    tab: usize,
    /// The row that is selected in each tab.
    rows: [usize; TABS.len()],
    /// The row in the sizes of a new picture, and the size that is not among them.
    size_row: usize,
    other_size: Size,
    /// The row where a format is chosen.
    format_row: usize,
    /// How large the picture is seen alone. None is as large as fits.
    zoom: Option<u8>,
    piece: Piece,
}

/// A part of what is typed. To get to its place all that is before it is worked out again, so it is a long one.
struct Piece {
    from: u32,
    letters: [char; 256],
    count: usize,
}

impl Piece {
    const NONE: Self = Self { from: 0, letters: ['\0'; 256], count: 0 };

    fn from(&self, from: u32) -> Option<&[char]> {
        self.letters[..self.count].get(from.checked_sub(self.from)? as usize..).filter(|rest| !rest.is_empty())
    }
}

enum Screen {
    Menu,
    /// It is not live after something covered it, until a key is pressed.
    Canvas {
        is_live: bool,
    },
    Player(Player),
    /// Left and Right change something about the frames, and Back takes it back.
    Choice(Choice),
    Sizes,
    OtherSize {
        selected: usize,
    },
    /// In which format, and which frames.
    Formats {
        way: Way,
        frames: Frames,
    },
    /// The answers are Keep and Lose.
    Lose {
        then: Then,
        selected: usize,
    },
    Replace {
        format: Format,
        frames: Frames,
        selected: usize,
    },
    Saved {
        format: Format,
        frames: Frames,
    },
    Typing {
        format: Format,
        frames: Frames,
        selected: usize,
    },
    /// What came of it.
    Typed {
        format: Format,
        frames: Frames,
        typed: Typed,
    },
    Help {
        page: usize,
        scroll: Scroll,
    },
    Told(Told),
    /// The changes could not be kept as the app closes.
    NotKept(Trouble),
}

struct Player {
    frame: u16,
    is_paused: bool,
    /// When the next frame comes.
    next: u32,
    /// Until when the size is said.
    told: Option<u32>,
}

enum Choice {
    Open { before: u16 },
    Place { before: u16 },
    Speed { before: u8, frame: u16, next: u32 },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Save,
    Type,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Then {
    New,
    Open,
}

/// Something to read, and then it goes on with the menu, or with the picture.
#[derive(Clone, Copy)]
enum Told {
    Restored,
    Cut,
    NoRoom,
    Fault(Fault),
    /// Of a save, which goes back to the formats.
    Save(Trouble, Format, Frames),
}

/// The one of [`App::ABOUT`], from the top of the card.
const FOLDER: &str = "/ext/apps_data/iconedit/";

const TABS: [Icon; 4] = [Icon::Pencil, Icon::Play, Icon::Folder, Icon::Info];
const DRAW: usize = 0;
const FRAMES: usize = 1;
const FILE: usize = 2;

/// The rows of the tabs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Do {
    Draw(Tool),
    Undo,
    View,
    Choose,
    Copy,
    Add,
    Carry,
    Speed,
    Delete,
    New,
    Open,
    Save,
    Type,
    Name,
    Read(usize),
}

/// With Undo at the end, for while there is something to take back.
const TOOLS: [Do; 7] = [
    Do::Draw(Tool::Dots),
    Do::Draw(Tool::Line),
    Do::Draw(Tool::Circle),
    Do::Draw(Tool::Box),
    Do::Draw(Tool::Block),
    Do::Draw(Tool::Erase),
    Do::Undo,
];
const ONE_FRAME: [Do; 4] = [Do::View, Do::Copy, Do::Add, Do::Undo];
const MANY_FRAMES: [Do; 8] = [Do::View, Do::Choose, Do::Copy, Do::Add, Do::Carry, Do::Speed, Do::Delete, Do::Undo];
const FILES: [Do; 5] = [Do::New, Do::Open, Do::Save, Do::Type, Do::Name];
const HELP: [Do; 3] = [Do::Read(0), Do::Read(1), Do::Read(2)];

/// The sizes of the icons and pictures in the Flipper's own menus, and of its display.
const SIZES: [Size; 7] =
    [size(8, 8), Size::FIRST, size(14, 14), size(16, 16), size(32, 32), size(64, 64), size(128, 64)];
/// The largest that is made here.
const MOST: Size = size(128, 64);
/// How long the size is over the picture, in milliseconds.
const TOLD: u32 = 1_500;

const fn size(width: u16, height: u16) -> Size {
    Size { width, height }
}

fn line(text: &str) -> Line {
    Line::from_format(format_args!("{text}"))
}

fn is_over(now: u32, then: u32) -> bool {
    now.wrapping_sub(then) as i32 >= 0
}

/// As in Momentum, 12 in a second are 83 milliseconds each.
fn period(rate: u8) -> u32 {
    1_000 / u32::from(rate)
}

impl Player {
    fn tell(&mut self, now: u32) {
        self.told = Some(now.wrapping_add(TOLD));
    }
}

impl IconEdit {
    fn change(&mut self) {
        (self.is_unsaved, self.is_kept) = (true, false);
    }

    /// There is nothing to lose any more.
    fn settle(&mut self, with: &mut With<'_>) {
        self.is_unsaved = false;
        if let Some(draft) = self.draft.take() {
            // One that stays is offered again, and nothing is lost.
            _ = with.files.delete(draft.path().as_str());
        }
    }

    fn keep(&mut self, with: &mut With<'_>) -> Result<(), Trouble> {
        if self.is_unsaved && !self.is_kept {
            self.draft = Some(Draft::keep(self.draft, with.files, &self.album, self.name.as_str())?);
            self.is_kept = true;
        }
        Ok(())
    }

    fn go_to(&mut self, screen: Screen) -> Change {
        self.screen = screen;
        Change::Opened
    }

    fn return_to(&mut self, screen: Screen) -> Change {
        self.screen = screen;
        Change::Returned
    }

    fn draw_on(&mut self) -> Change {
        self.pen.rest();
        self.go_to(Screen::Canvas { is_live: true })
    }

    /// Another picture is in the album, and the pen goes to its first place.
    fn begin_with(&mut self, name: &str, place: &str) {
        (self.name, self.place) = (line(name), line(place));
        (self.own, self.zoom) = (Own::NONE, None);
        (self.pen, self.tab) = (Pen::new(self.pen.tool, self.album.size()), DRAW);
    }

    fn start(&mut self, size: Size, with: &mut With<'_>) -> Change {
        self.settle(with);
        self.album.clear(size);
        self.begin_with(WORDS.of(with.language).new_name, "");
        self.is_named = false;
        self.draw_on()
    }

    fn load(&mut self, file: &str, with: &mut With<'_>) -> Change {
        let file = in_folder(file);
        if let Some((draft, name)) = Draft::at(file, with.files)
            && open(with.files, file, &mut self.album, png::is_dark).is_ok()
        {
            if self.draft.is_some_and(|other| other != draft) {
                self.settle(with);
            }
            return self.restore(draft, name.as_str());
        }
        let mut opened = open(with.files, file, &mut self.album, png::is_dark);
        if opened == Err(Fault::NoRoom) {
            // What was there is saved, or the person said that it can go.
            self.start(Size::FIRST, with);
            opened = open(with.files, file, &mut self.album, png::is_dark);
        }
        let opened = match opened {
            Ok(opened) => opened,
            Err(fault) => return self.go_to(Screen::Told(Told::Fault(fault))),
        };
        self.settle(with);
        // What was chosen elsewhere cannot be written there, and one with its name here is another one.
        let is_here = !file.starts_with('/');
        let file = if is_here { file } else { name_of(file, "") };
        let file = if opened.is_folder { file.trim_end_matches(|letter| letter != '/') } else { file };
        let file = file.trim_end_matches('/');
        let name = name_of(file, "");
        let place = cut(file, ..file.len() - name.len());
        let end = name.rfind('.').filter(|end| *end > 0 && !opened.is_folder).unwrap_or(name.len());
        self.begin_with(cut(name, ..end), place);
        self.is_named = true;
        if is_here && opened.is_ours && opened.is_whole {
            let count = self.album.count();
            let frames = if opened.is_folder || count > 1 { Frames::All } else { Frames::One(0) };
            self.own.add(opened.format, frames, count);
        }
        if opened.is_whole { self.draw_on() } else { self.go_to(Screen::Told(Told::Cut)) }
    }

    /// The picture that is in the album now was not saved the last time.
    fn restore(&mut self, draft: Draft, name: &str) -> Change {
        self.begin_with(name, "");
        let is_new = |words: &Words| words.new_name == name;
        self.is_named = !is_new(&WORDS.english) && !is_new(&WORDS.portuguese);
        self.draft = Some(draft);
        (self.is_unsaved, self.is_kept) = (true, true);
        self.go_to(Screen::Told(Told::Restored))
    }

    fn rename(&mut self, name: &str) {
        if self.name.as_str() != name {
            (self.name, self.own) = (line(name), Own::NONE);
            self.change();
        }
        self.is_named = true;
    }

    fn target(&self, format: Format, frames: Frames) -> Target<'_> {
        Target { album: &self.album, place: self.place.as_str(), name: self.name.as_str(), format, frames }
    }

    fn type_out(&mut self, format: Format, frames: Frames, selected: usize, words: &'static Words) -> Change {
        let mut count = 0;
        self.target(format, frames).type_out(parts(format)[selected], &mut |_| {
            count += 1;
            true
        });
        self.piece = Piece::NONE;
        Change::Ask(Ask::Type { title: words.type_it, through: Through::Cable, count })
    }

    fn ask_file(&self, words: &'static Words) -> Ask {
        // The list opens where this picture is, or in the folder of the app.
        let at = Line::from_format(format_args!("{FOLDER}{}{}", self.place.as_str(), self.name.as_str()));
        let ends = &[".png", ".c", ".xbm", ".bmx"];
        Ask::Browse { title: words.open, ends, empty: words.none_here, top: "/ext", at: Some(at) }
    }

    /// What the keyboard opens with.
    fn name_to_ask(&self, with: &mut With<'_>) -> Line {
        if self.is_named { self.name.clone() } else { with.new_name(self.name.as_str()) }
    }

    fn ask_file_name(&self, format: Format, frames: Frames, with: &mut With<'_>) -> Change {
        let ends = match (format, frames) {
            (Format::Png, Frames::All) => "",
            (Format::Xbm, Frames::All) => "_0.xbm",
            (Format::Bmx, Frames::All) => "_0.bmx",
            (format, _) => format.ending(),
        };
        // Its files are looked for beside this one.
        let own = Line::from_format(format_args!("{}{}{ends}", self.place.as_str(), self.name.as_str()));
        let own = (!self.place.as_str().is_empty()).then_some(own);
        Change::Ask(Ask::Name { title: WORDS.of(with.language).name, ends, name: self.name_to_ask(with), own })
    }

    fn save(&mut self, format: Format, frames: Frames, is_sure: bool, with: &mut With<'_>) -> Change {
        if !self.is_named {
            return self.ask_file_name(format, frames, with);
        }
        let mut own = self.own;
        let target = self.target(format, frames);
        let saved = target.save(with.files, &mut own, is_sure);
        let is_draft = self.draft.is_some_and(|draft| draft.is_at(&target));
        self.own = own;
        match saved {
            Ok(()) => {
                if is_draft {
                    // The person's file has its place now.
                    (self.draft, self.is_kept) = (None, false);
                }
                if frames == Frames::All || self.album.count() == 1 {
                    self.settle(with);
                }
                self.go_to(Screen::Saved { format, frames })
            }
            Err(Trouble::Taken) if !is_sure => self.go_to(Screen::Replace { format, frames, selected: 0 }),
            Err(trouble) => self.go_to(Screen::Told(Told::Save(trouble, format, frames))),
        }
    }

    fn menu(&self, tab: usize) -> &'static [Do] {
        let rows: &[Do] = match tab {
            DRAW => &TOOLS,
            FRAMES if self.album.count() > 1 => &MANY_FRAMES,
            FRAMES => &ONE_FRAME,
            FILE => return &FILES,
            _ => return &HELP,
        };
        &rows[..rows.len() - usize::from(!self.album.can_undo())]
    }

    fn touch_menu(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let menu = self.menu(self.tab);
        let row = within(self.rows[self.tab], menu.len());
        if is_ok {
            return self.act(menu[row], with);
        }
        match touch {
            Touch::Press(Key::Left) if self.tab > 0 => self.tab -= 1,
            Touch::Press(Key::Right) if self.tab + 1 < TABS.len() => self.tab += 1,
            Touch::Press(Key::Up | Key::Down) | Touch::Repeat(Key::Up | Key::Down) => {
                self.rows[self.tab] = step(row, menu.len(), touch);
            }
            _ => return Change::Stay,
        }
        Change::Moved
    }

    fn act(&mut self, what: Do, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        let (open, rate) = (self.album.open(), self.album.rate);
        match what {
            Do::Draw(tool) => {
                self.pen.choose(tool);
                self.draw_on()
            }
            Do::Undo => {
                self.album.undo();
                self.change();
                self.draw_on()
            }
            Do::View => {
                let next = with.now.wrapping_add(period(rate));
                self.go_to(Screen::Player(Player { frame: 0, is_paused: false, next, told: None }))
            }
            Do::Choose => self.go_to(Screen::Choice(Choice::Open { before: open })),
            Do::Carry => self.go_to(Screen::Choice(Choice::Place { before: open })),
            Do::Speed => {
                let next = with.now.wrapping_add(period(rate));
                self.go_to(Screen::Choice(Choice::Speed { before: rate, frame: 0, next }))
            }
            Do::Copy | Do::Add if !self.album.has_room() => self.go_to(Screen::Told(Told::NoRoom)),
            Do::Copy | Do::Add => {
                self.album.add(what == Do::Copy);
                self.change();
                self.draw_on()
            }
            Do::Delete => {
                self.album.delete();
                self.change();
                // Who did not mean it finds the way back under the finger.
                self.rows[FRAMES] = self.menu(FRAMES).len() - 1;
                Change::Moved
            }
            Do::New if self.is_unsaved => self.go_to(Screen::Lose { then: Then::New, selected: 0 }),
            Do::New => self.go_to(Screen::Sizes),
            Do::Open if self.is_unsaved => self.go_to(Screen::Lose { then: Then::Open, selected: 0 }),
            Do::Open => Change::Ask(self.ask_file(words)),
            Do::Save => self.go_to(Screen::Formats { way: Way::Save, frames: self.all_frames() }),
            Do::Type => self.go_to(Screen::Formats { way: Way::Type, frames: self.all_frames() }),
            Do::Name => {
                let own = self
                    .is_named
                    .then(|| Line::from_format(format_args!("{}{}", self.place.as_str(), self.name.as_str())));
                Change::Ask(Ask::Name { title: words.name, ends: "", name: self.name_to_ask(with), own })
            }
            Do::Read(page) => self.go_to(Screen::Help { page, scroll: Scroll::default() }),
        }
    }

    fn all_frames(&self) -> Frames {
        if self.album.count() > 1 { Frames::All } else { Frames::One(0) }
    }

    /// Whether the first row says which frames, and then the formats.
    fn formats(&self, way: Way, frames: Frames) -> (bool, &'static [Format]) {
        // An animation is not typed in one that cannot hold it.
        let is_short = way == Way::Type && frames == Frames::All;
        (self.album.count() > 1, if is_short { &Format::ALL[..2] } else { &Format::ALL })
    }

    fn format(&self, way: Way, frames: Frames) -> Option<Format> {
        let (has_frames, formats) = self.formats(way, frames);
        let row = within(self.format_row, formats.len() + usize::from(has_frames));
        row.checked_sub(usize::from(has_frames)).and_then(|row| formats.get(row)).copied()
    }

    fn touch_formats(&mut self, way: Way, frames: Frames, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let (has_frames, formats) = self.formats(way, frames);
        match self.format(way, frames) {
            Some(format) if is_ok && way == Way::Save => self.save(format, frames, false, with),
            Some(format) if is_ok => self.go_to(Screen::Typing { format, frames, selected: 0 }),
            None if is_ok
                || matches!(touch, Touch::Press(Key::Left | Key::Right) | Touch::Repeat(Key::Left | Key::Right)) =>
            {
                let last = self.album.count() - 1;
                let is_back = matches!(touch, Touch::Press(Key::Left) | Touch::Repeat(Key::Left));
                // All of them come before the first one.
                let frames = match (frames, is_back) {
                    (Frames::All, true) => Frames::One(last),
                    (Frames::All, false) => Frames::One(0),
                    (Frames::One(0), true) => Frames::All,
                    (Frames::One(at), true) => Frames::One(at - 1),
                    (Frames::One(at), _) if at == last => Frames::All,
                    (Frames::One(at), _) => Frames::One(at + 1),
                };
                self.screen = Screen::Formats { way, frames };
                Change::Moved
            }
            _ => {
                self.format_row = step(self.format_row, formats.len() + usize::from(has_frames), touch);
                Change::Moved
            }
        }
    }

    fn touch_other_size(&mut self, selected: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let Size { width, height } = &mut self.other_size;
        let (side, most) = match selected {
            0 => (width, MOST.width),
            1 => (height, MOST.height),
            _ if is_ok => return self.start(self.other_size, with),
            _ => {
                self.screen = Screen::OtherSize { selected: step(selected, 3, touch) };
                return Change::Moved;
            }
        };
        // One at a time, and a key that stays down goes over the sizes that end with a whole byte.
        *side = match touch {
            Touch::Press(Key::Left) => side.saturating_sub(1).max(1),
            Touch::Repeat(Key::Left) => (side.saturating_sub(1) / 8 * 8).max(1),
            Touch::Repeat(Key::Right) => (*side / 8 * 8 + 8).min(most),
            _ if is_ok || touch == Touch::Press(Key::Right) => (*side + 1).min(most),
            _ => {
                self.screen = Screen::OtherSize { selected: step(selected, 3, touch) };
                *side
            }
        };
        Change::Moved
    }

    fn touch_player(&mut self, touch: Touch, with: &With<'_>) -> Change {
        let Screen::Player(player) = &mut self.screen else { return Change::Stay };
        let count = self.album.count();
        let is_portrait = with.turn == Turn::Portrait;
        let fitting = zoom(self.album.size(), is_portrait, player.is_paused, count == 1);
        let size = self.zoom.unwrap_or(fitting);
        match touch {
            Touch::Press(Key::Up) | Touch::Repeat(Key::Up) if size < LARGEST => self.zoom = Some(size + 1),
            // Only what does not fit is made smaller than it is.
            Touch::Press(Key::Down) | Touch::Repeat(Key::Down) if size > fitting.min(1) => self.zoom = Some(size - 1),
            Touch::Press(Key::Up | Key::Down) => self.zoom = Some(size),
            Touch::Press(Key::Ok) if count > 1 => {
                player.is_paused = !player.is_paused;
                player.next = with.now.wrapping_add(period(self.album.rate));
                return Change::Moved;
            }
            Touch::Press(Key::Left) | Touch::Repeat(Key::Left) if player.is_paused => {
                player.frame = (player.frame + count - 1) % count;
                return Change::Moved;
            }
            Touch::Press(Key::Right) | Touch::Repeat(Key::Right) if player.is_paused => {
                player.frame = (player.frame + 1) % count;
                return Change::Moved;
            }
            _ => return Change::Stay,
        }
        player.tell(with.now);
        Change::Moved
    }

    fn touch_choice(&mut self, touch: Touch, with: &With<'_>) -> Change {
        let Screen::Choice(choice) = &mut self.screen else { return Change::Stay };
        let is_more = match touch {
            Touch::Press(Key::Ok) => {
                let has_changed = match choice {
                    Choice::Open { .. } => return self.draw_on(),
                    Choice::Place { before } => {
                        let has_moved = *before != self.album.open();
                        if has_moved {
                            self.album.carried(*before);
                        }
                        has_moved
                    }
                    Choice::Speed { before, .. } => *before != self.album.rate,
                };
                if has_changed {
                    self.change();
                }
                return self.return_to(Screen::Menu);
            }
            Touch::Press(Key::Left) | Touch::Repeat(Key::Left) => false,
            Touch::Press(Key::Right) | Touch::Repeat(Key::Right) => true,
            _ => return Change::Stay,
        };
        let (open, last) = (self.album.open(), self.album.count() - 1);
        let other = if is_more { (open + 1).min(last) } else { open.saturating_sub(1) };
        match choice {
            Choice::Open { .. } if other != open => self.album.go_to(other),
            Choice::Place { .. } if other != open => self.album.carry(other),
            Choice::Speed { next, .. } => {
                let rate = if is_more { self.album.rate + 1 } else { self.album.rate - 1 };
                if !RATES.contains(&rate) {
                    return Change::Stay;
                }
                self.album.rate = rate;
                *next = with.now.wrapping_add(period(rate));
            }
            _ => return Change::Stay,
        }
        Change::Moved
    }

    fn answer_replace(&mut self, format: Format, frames: Frames, selected: usize, with: &mut With<'_>) -> Change {
        match selected {
            0 => self.return_to(Screen::Formats { way: Way::Save, frames }),
            1 => self.ask_file_name(format, frames, with),
            _ => self.save(format, frames, true, with),
        }
    }

    fn answer_lose(&mut self, then: Then, selected: usize, with: &With<'_>) -> Change {
        // They are only lost when there is another picture in their place.
        match (selected, then) {
            (0, _) => self.return_to(Screen::Menu),
            (_, Then::New) => self.go_to(Screen::Sizes),
            (_, Then::Open) => {
                self.screen = Screen::Menu;
                Change::Ask(self.ask_file(WORDS.of(with.language)))
            }
        }
    }

    fn show_menu(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let menu = self.menu(self.tab);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let to_do = |label| Row::of(Action::press(label));
            show(match menu[at] {
                Do::Draw(tool) => {
                    let row = to_do(words.tool(tool));
                    if tool == self.pen.tool { row.detail(Detail::Chosen(true)) } else { row }
                }
                Do::Undo => to_do(words.undo),
                Do::View => to_do(if self.album.count() > 1 { words.play } else { words.view }),
                Do::Choose => to_do(words.choose),
                Do::Copy => to_do(words.copy),
                Do::Add => to_do(words.add),
                Do::Carry => to_do(words.carry),
                Do::Speed => to_do(words.speed),
                Do::Delete => to_do(words.delete),
                Do::New => to_do(words.new),
                Do::Open => to_do(words.open),
                Do::Save => {
                    let row = to_do(words.save);
                    row.detail(Detail::Chosen(self.is_named && !self.is_unsaved))
                }
                Do::Type => to_do(words.type_it),
                Do::Name => to_do(words.name),
                Do::Read(page) => to_do(words.pages[page].0),
            });
        };
        let list = List { count: menu.len(), selected: self.rows[self.tab], row: &row, empty: None };
        let frame;
        let title = match self.tab {
            DRAW => words.draw.into(),
            FRAMES if self.album.count() > 1 => {
                let (open, count) = (self.album.open() + 1, self.album.count());
                frame = Line::from_format(format_args!("{} {open}/{count}", words.frame));
                frame.as_str().into()
            }
            FRAMES => words.frame.into(),
            FILE => Name(self.name.as_str()).into(),
            _ => words.help.into(),
        };
        let tabs = Some(Tabs { icons: &TABS, selected: self.tab });
        show(&View { title, tabs, ..View::new("", Content::Menu(list)) });
    }

    fn show_sizes(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match SIZES.get(at) {
            Some(Size { width, height }) => {
                let name = Line::from_format(format_args!("{width}x{height}"));
                show(Row::new(name.as_str(), Action::press(words.begin)));
            }
            None => show(Row::new(words.other_size, Action::press(words.open)).detail(Detail::More)),
        };
        let list = List { count: SIZES.len() + 1, selected: self.size_row, row: &row, empty: None };
        show(&View::new(words.new, Content::List(list)));
    }

    fn show_other_size(&self, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let Size { width, height } = self.other_size;
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let mut side = |name, side: u16| {
                let side = Line::from_format(format_args!("{side}"));
                show(Row::new(name, Action::press(words.change)).detail(Detail::Choice(side.as_str().into())));
            };
            match at {
                0 => side(words.width, width),
                1 => side(words.height, height),
                _ => show(Row::of(Action::press(words.begin))),
            }
        };
        let list = List { count: 3, selected, row: &row, empty: None };
        show(&View::new(words.size, Content::List(list)));
    }

    fn show_formats(&self, way: Way, frames: Frames, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let (has_frames, formats) = self.formats(way, frames);
        let first = usize::from(has_frames);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(format) = at.checked_sub(first).map(|at| formats[at]) else {
                let only;
                let which = match frames {
                    Frames::All => words.all,
                    Frames::One(at) => {
                        only = Line::from_format(format_args!("{} {}", words.only, at + 1));
                        only.as_str()
                    }
                };
                return show(Row::new(words.frames, Action::press(words.change)).detail(Detail::Choice(which.into())));
            };
            show(Row::new(words.format(format), Action::press(if way == Way::Save { words.save } else { words.open })));
        };
        let list = List { count: formats.len() + first, selected: self.format_row, row: &row, empty: None };
        show(&View::new(if way == Way::Save { words.save } else { words.type_it }, Content::Menu(list)));
    }

    fn show_typing(
        &self,
        (format, frames): (Format, Frames),
        selected: usize,
        words: &Words,
        show: &mut dyn FnMut(&View<'_>),
    ) {
        let parts = parts(format);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let name = if parts[at] == Part::Name { words.its_name } else { words.picture };
            show(Row::new(name, Action::press(words.type_it).sends()));
        };
        let list = List { count: parts.len(), selected, row: &row, empty: None };
        show(&View::new(Name(self.target(format, frames).title().as_str()), Content::Menu(list)));
    }

    fn show_typed(typed: Typed, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let (icon, (heading, body)) = match typed {
            Typed { end: End::NotAllowed, .. } => {
                let message = Trouble::NotAllowed.message(language);
                return show(&View::new(words.type_it, Content::Message(message)));
            }
            Typed { end: End::Whole, left_out: 0, .. } => (Icon::Check, words.typed),
            Typed { end: End::Whole, .. } => (Icon::Warning, words.left_out),
            Typed { end: End::Stopped | End::Lost, .. } => (Icon::Usb, words.lost),
        };
        let message = Message { picture: Picture::Icon(icon), heading, body, progress: None };
        show(&View::new(words.type_it, Content::Message(message)));
    }

    fn show_told(&self, told: Told, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let (icon, (heading, body)) = match told {
            Told::Restored => (Icon::Pencil, words.restored),
            Told::Cut => (Icon::Warning, words.cut),
            Told::NoRoom => (Icon::Warning, words.no_room),
            Told::Fault(Fault::OtherKind) => (Icon::Warning, words.other_kind),
            Told::Fault(Fault::Damaged) => (Icon::Warning, words.damaged),
            Told::Fault(Fault::TooLarge | Fault::NoRoom) => (Icon::Warning, words.too_large),
            Told::Save(trouble, ..) => {
                let view = View::new(Name(self.name.as_str()), Content::Message(trouble.message(language)));
                return show(&View { action: Some(try_again(language)), ..view });
            }
            Told::Fault(Fault::Card(trouble)) => {
                return show(&View::new(words.name_of_app, Content::Message(trouble.message(language))));
            }
        };
        let message = Message { picture: Picture::Icon(icon), heading, body, progress: None };
        let action = match told {
            Told::Restored | Told::Cut => Some(Action::press(words.go_on)),
            _ => None,
        };
        let title = match told {
            Told::Restored | Told::Cut => Name(self.name.as_str()).into(),
            _ => words.name_of_app.into(),
        };
        show(&View { title, action, ..View::new("", Content::Message(message)) });
    }

    fn show_player(&self, player: &Player, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let size = self.album.size();
        let picture = self.album.frame(player.frame);
        let is_alone = self.album.count() == 1;
        let draw = |canvas: &mut Canvas<'_>| {
            let (is_portrait, is_paused) = (canvas.is_portrait(), player.is_paused);
            let zoom = self.zoom.unwrap_or(zoom(size, is_portrait, is_paused, is_alone));
            let size = player.told.map(|_| zoom_text(size, zoom, is_portrait, is_paused));
            let note = size.as_ref().map(Line::as_str);
            if is_paused {
                let frame = Line::from_format(format_args!("{}/{}", player.frame + 1, self.album.count()));
                draw_choice(picture, self.zoom, note, words.paused, frame.as_str(), [true; 2], canvas);
            } else {
                draw_view(picture, self.zoom, is_alone, note, canvas);
            }
        };
        show(&View::new("", Content::Drawing(&draw)));
    }

    fn show_choice(&self, choice: &Choice, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let (open, count, rate) = (self.album.open(), self.album.count(), self.album.rate);
        let (name, value, ways, frame) = match choice {
            Choice::Open { .. } | Choice::Place { .. } => {
                let name = if matches!(choice, Choice::Open { .. }) { words.choose } else { words.carry };
                let value = Line::from_format(format_args!("{}/{count}", open + 1));
                (name, value, [open > 0, open + 1 < count], open)
            }
            Choice::Speed { frame, .. } => {
                let value = Line::from_format(format_args!("{rate}{}", words.a_second));
                (words.speed, value, [rate > *RATES.start(), rate < *RATES.end()], *frame)
            }
        };
        let draw = |canvas: &mut Canvas<'_>| {
            draw_choice(self.album.frame(frame), None, None, name, value.as_str(), ways, canvas);
        };
        show(&View::new("", Content::Drawing(&draw)));
    }
}

/// What can be typed for this format. C code says its own name.
fn parts(format: Format) -> &'static [Part] {
    match format {
        Format::Png | Format::Bmx => &[Part::Name, Part::Picture],
        Format::C | Format::Xbm => &[Part::Picture],
    }
}

/// Where this file is in the folder of the app. The list gives the whole path of those too.
fn in_folder(file: &str) -> &str {
    match file.split_at_checked(FOLDER.len()) {
        Some((folder, own)) if is_same_name(folder, FOLDER) => own,
        _ => file,
    }
}

impl App for IconEdit {
    const ABOUT: About = About {
        id: "iconedit",
        name: Both { english: "Icon Editor", portuguese: "Editor de ícones" },
        purpose: Both {
            english: "Draws icons and small animations",
            portuguese: "Desenha ícones e pequenas animações",
        },
        group: Group::Tools,
        folder: "iconedit",
        old_folder: None,
        origin: Origin::Behavior {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/iconedit",
            authors: "Roberto De Feo (rdefeo)",
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    /// It types the picture on a computer.
    const RIGHTS: Rights = Rights::NONE.with(Right::Keyboard);
    const UNUSED: &'static [Hardware] = &[Hardware::Usb, Hardware::Bluetooth];

    const OPENS: &'static [&'static str] = &[".png", ".xbm", ".bmx"];

    const SCENES: &'static [Scene] = SCENES;

    const CLOSED: Option<Self> = Some(Self {
        album: Album::NEW,
        name: Line::EMPTY,
        is_named: false,
        place: Line::EMPTY,
        own: Own::NONE,
        is_unsaved: false,
        draft: None,
        is_kept: false,
        pen: Pen::new(Tool::Dots, Size::FIRST),
        screen: Screen::Menu,
        tab: DRAW,
        rows: [0; TABS.len()],
        size_row: 1,
        other_size: Size::FIRST,
        format_row: 0,
        zoom: None,
        piece: Piece::NONE,
    });

    fn begin(&mut self, _file: Option<&str>, with: &mut With<'_>) {
        self.name = line(WORDS.of(with.language).new_name);
    }

    fn opened(&mut self, file: Option<&str>, with: &mut With<'_>) {
        if let Some(file) = file {
            self.load(file, with);
        } else if let Some((draft, name)) = Draft::find(with.files)
            && open(with.files, draft.path().as_str(), &mut self.album, png::is_dark).is_ok()
        {
            self.restore(draft, name.as_str());
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let told = |icon, (heading, body)| {
            Content::Message(Message { picture: Picture::Icon(icon), heading, body, progress: None })
        };
        match &self.screen {
            Screen::Menu => self.show_menu(words, show),
            Screen::Canvas { .. } => {
                let draw = |canvas: &mut Canvas<'_>| draw_canvas(&self.album, &self.pen, words, canvas);
                show(&View::new("", Content::Drawing(&draw)));
            }
            Screen::Player(player) => self.show_player(player, words, show),
            Screen::Choice(choice) => self.show_choice(choice, words, show),
            Screen::Sizes => self.show_sizes(words, show),
            Screen::OtherSize { selected } => self.show_other_size(*selected, words, show),
            Screen::Formats { way, frames } => self.show_formats(*way, *frames, words, show),
            Screen::Lose { selected, .. } => {
                let answers = [words.keep, words.lose_it].map(Action::press);
                let thing = Name(self.name.as_str());
                let question =
                    Question { icon: Icon::Pencil, thing, words: "", by: "", answers: &answers, selected: *selected };
                show(&View::new(words.lose, Content::Question(question)));
            }
            Screen::Replace { format, frames, selected } => {
                let answers = [words.keep_file, words.other_name, words.replace_it].map(Action::press);
                let title = self.target(*format, *frames).title();
                let thing = Name(title.as_str());
                let question =
                    Question { icon: Icon::Warning, thing, words: "", by: "", answers: &answers, selected: *selected };
                show(&View::new(words.replace, Content::Question(question)));
            }
            Screen::Saved { format, frames } => {
                let told_of = match frames {
                    Frames::All => words.saved_all,
                    Frames::One(_) if self.album.count() > 1 => words.saved_one,
                    Frames::One(_) => words.saved,
                };
                let title = self.target(*format, *frames).title();
                show(&View::new(Name(title.as_str()), told(Icon::Check, told_of)));
            }
            Screen::Typing { format, frames, selected } => {
                self.show_typing((*format, *frames), *selected, words, show);
            }
            Screen::Typed { typed, .. } => Self::show_typed(*typed, language, show),
            Screen::Help { page, scroll } => {
                let (name, text) = words.pages[*page];
                show(&View::new(name, Content::Page(Page::new(text, scroll))));
            }
            Screen::Told(told) => self.show_told(*told, language, show),
            Screen::NotKept(trouble) => {
                let message = Message { body: words.not_kept, ..trouble.message(language) };
                let view = View::new(words.name_of_app, Content::Message(message));
                show(&View { action: Some(Action::press(words.go_on)), back: Some(words.leave), ..view });
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match &mut self.screen {
            Screen::Menu => self.touch_menu(touch, is_ok, with),
            Screen::Canvas { is_live } => {
                let was_live = core::mem::replace(is_live, true);
                if self.pen.touch(touch, &mut self.album) {
                    self.change();
                }
                if was_live {
                    return if matches!(touch, Touch::Release(_)) { Change::Stay } else { Change::Progress };
                }
                self.pen.rest();
                Change::Keys
            }
            Screen::Player(_) => self.touch_player(touch, with),
            Screen::Choice(_) => self.touch_choice(touch, with),
            Screen::Sizes if is_ok => match SIZES.get(self.size_row) {
                Some(size) => self.start(*size, with),
                None => self.go_to(Screen::OtherSize { selected: 0 }),
            },
            Screen::Sizes => {
                self.size_row = step(self.size_row, SIZES.len() + 1, touch);
                Change::Moved
            }
            Screen::OtherSize { selected } => {
                let selected = *selected;
                self.touch_other_size(selected, touch, is_ok, with)
            }
            Screen::Formats { way, frames } => {
                let (way, frames) = (*way, *frames);
                self.touch_formats(way, frames, touch, is_ok, with)
            }
            Screen::Lose { then, selected } if is_ok => {
                let (then, selected) = (*then, *selected);
                self.answer_lose(then, selected, with)
            }
            Screen::Lose { selected, .. } => {
                *selected = step(*selected, 2, touch);
                Change::Moved
            }
            Screen::Replace { format, frames, selected } if is_ok => {
                let (format, frames, selected) = (*format, *frames, *selected);
                self.answer_replace(format, frames, selected, with)
            }
            Screen::Replace { selected, .. } => {
                *selected = step(*selected, 3, touch);
                Change::Moved
            }
            Screen::Typing { format, frames, selected } if is_ok => {
                let (format, frames, selected) = (*format, *frames, *selected);
                self.type_out(format, frames, selected, WORDS.of(with.language))
            }
            Screen::Typing { format, selected, .. } => {
                *selected = step(*selected, parts(*format).len(), touch);
                Change::Moved
            }
            Screen::Help { scroll, .. } => {
                scroll.touch(touch);
                Change::Stay
            }
            Screen::Told(Told::Cut) if is_ok => self.draw_on(),
            Screen::Told(Told::Save(_, format, frames)) if is_ok => {
                let (format, frames) = (*format, *frames);
                self.save(format, frames, false, with)
            }
            Screen::Saved { .. } | Screen::Told(Told::Restored) | Screen::NotKept(_)
                if matches!(touch, Touch::Press(Key::Ok)) =>
            {
                self.return_to(Screen::Menu)
            }
            Screen::Saved { .. } | Screen::Typed { .. } | Screen::Told(_) | Screen::NotKept(_) => Change::Stay,
        }
    }

    fn is_playing(&self) -> bool {
        matches!(self.screen, Screen::Canvas { is_live: true })
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        let to = match &self.screen {
            Screen::Menu => match self.keep(with) {
                Ok(()) => return None,
                Err(trouble) => return Some(self.go_to(Screen::NotKept(trouble))),
            },
            Screen::NotKept(_) => {
                // The person knows, so it is not tried again.
                self.is_kept = true;
                return None;
            }
            Screen::Canvas { .. } if self.pen.from.take().is_some() => return Some(Change::Moved),
            Screen::Choice(choice) => {
                match choice {
                    Choice::Open { before } => self.album.go_to(*before),
                    Choice::Place { before } => self.album.carry(*before),
                    Choice::Speed { before, .. } => self.album.rate = *before,
                }
                Screen::Menu
            }
            Screen::OtherSize { .. } => Screen::Sizes,
            Screen::Replace { frames, .. } => Screen::Formats { way: Way::Save, frames: *frames },
            Screen::Told(Told::Save(..)) => Screen::Formats { way: Way::Save, frames: self.all_frames() },
            Screen::Typing { frames, .. } => Screen::Formats { way: Way::Type, frames: *frames },
            // After its name comes the picture.
            Screen::Typed { format, frames, .. } => {
                Screen::Typing { format: *format, frames: *frames, selected: parts(*format).len() - 1 }
            }
            Screen::Canvas { .. }
            | Screen::Player(_)
            | Screen::Sizes
            | Screen::Formats { .. }
            | Screen::Lose { .. }
            | Screen::Saved { .. }
            | Screen::Help { .. }
            | Screen::Told(_) => Screen::Menu,
        };
        Some(self.return_to(to))
    }

    fn strokes(&mut self, from: u32, into: &mut [Stroke], _with: &mut With<'_>) -> usize {
        let Screen::Typing { format, frames, selected } = self.screen else { return 0 };
        if self.piece.from(from).is_none() {
            let mut piece = Piece { from, ..Piece::NONE };
            let mut before = from;
            self.target(format, frames).type_out(parts(format)[selected], &mut |letter| {
                if before > 0 {
                    before -= 1;
                } else {
                    piece.letters[piece.count] = letter;
                    piece.count += 1;
                }
                piece.count < piece.letters.len()
            });
            self.piece = piece;
        }
        let letters = into.iter_mut().zip(self.piece.from(from).unwrap_or_default());
        letters.map(|(stroke, letter)| *stroke = Stroke::Letter(*letter)).count()
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        match answer {
            Answer::File(file) => return self.load(file.as_str(), with),
            Answer::Typed(typed) if typed.end != End::Stopped => {
                if let Screen::Typing { format, frames, .. } = self.screen {
                    return self.go_to(Screen::Typed { format, frames, typed });
                }
            }
            Answer::Name(name) => {
                self.rename(name);
                // It was asked for on the way to a save.
                let to_save = match self.screen {
                    Screen::Formats { way: Way::Save, frames } => {
                        self.format(Way::Save, frames).map(|format| (format, frames))
                    }
                    Screen::Replace { format, frames, .. } => Some((format, frames)),
                    _ => None,
                };
                if let Some((format, frames)) = to_save {
                    return self.save(format, frames, false, with);
                }
            }
            _ => {}
        }
        Change::Returned
    }

    fn wakes(&self) -> Option<u32> {
        let has_frames = self.album.count() > 1;
        match &self.screen {
            Screen::Player(player) => {
                let next = (has_frames && !player.is_paused).then_some(player.next);
                match (next, player.told) {
                    (Some(next), Some(told)) => Some(if is_over(next, told) { told } else { next }),
                    (next, told) => next.or(told),
                }
            }
            Screen::Choice(Choice::Speed { next, .. }) if has_frames => Some(*next),
            _ => None,
        }
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        let (count, period) = (self.album.count(), period(self.album.rate));
        let (frame, next) = match &mut self.screen {
            Screen::Player(player) => {
                player.told = player.told.filter(|told| !is_over(with.now, *told));
                if player.is_paused {
                    return Change::Progress;
                }
                (&mut player.frame, &mut player.next)
            }
            Screen::Choice(Choice::Speed { frame, next, .. }) => (frame, next),
            _ => return Change::Stay,
        };
        if is_over(with.now, *next) {
            *frame = (*frame + 1) % count;
            *next = next.wrapping_add(period);
            // Whoever was away does not see all of the frames that did not come go by at once.
            if is_over(with.now, *next) {
                *next = with.now.wrapping_add(period);
            }
        }
        Change::Progress
    }

    fn pause(&mut self, with: &mut With<'_>) {
        match &mut self.screen {
            Screen::Canvas { is_live } => *is_live = false,
            Screen::Player(player) if self.album.count() > 1 => player.is_paused = true,
            _ => {}
        }
        self.pen.rest();
        // The power may go away before the person is back. What does not work now is tried again, and told, on the way
        // out.
        _ = self.keep(with);
    }

    fn leave(&mut self, with: &mut With<'_>) {
        // From here on nobody can be told.
        _ = self.keep(with);
    }
}

/// Three frames of a ball that falls, as the app saves them.
const BALL: &str = "#include <gui/icon_i.h>
const uint8_t _I_Ball_0[] = { 0x00, 0x78, 0x00, 0xfc, 0x00, 0xfc, 0x00, 0xfc, 0x00, 0x78, 0x00, 0x00, 0x00, \
0x00, 0x00, 0x00, 0x00, 0xff, 0x03};
const uint8_t _I_Ball_1[] = { 0x00, 0x00, 0x00, 0x00, 0x00, 0x78, 0x00, 0xfc, 0x00, 0xfc, 0x00, 0xfc, 0x00, \
0x78, 0x00, 0x00, 0x00, 0xff, 0x03};
const uint8_t _I_Ball_2[] = { 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x78, 0x00, 0xfe, 0x01, \
0xfe, 0x01, 0xfc, 0x00, 0xff, 0x03};
const uint8_t* const _I_Ball[] = {_I_Ball_0,_I_Ball_1,_I_Ball_2};
const Icon I_Ball = {.width=10,.height=9,.frame_count=3,.frame_rate=6,.frames=_I_Ball};
";
const HEART: &str = "#define Heart_width 10\n#define Heart_height 9\nstatic unsigned char Heart_bits[] = {\n\
0xce,0x01,0xff,0x03,0xff,0x03,0xff,0x03,0xfe,0x01,0xfc,0x00,0x78,0x00,0x30,0x00,0x00,0x00 };\n";

const PICTURES: Card = Card::In(&[("Ball.c", BALL), ("Heart.xbm", HEART)]);
const EMPTY: Card = Card::In(&[]);

const OK: Step = Step::Press(Key::Ok);
const UP: Step = Step::Press(Key::Up);
const DOWN: Step = Step::Press(Key::Down);
const LEFT: Step = Step::Press(Key::Left);
const RIGHT: Step = Step::Press(Key::Right);
const BACK: Step = Step::Press(Key::Back);

const SCENES: &[Scene] = &[
    Scene { name: "as it opens", card: EMPTY, steps: &[] },
    Scene { name: "a new picture", card: EMPTY, steps: &[OK, OK, RIGHT, DOWN, OK] },
    Scene { name: "a circle on its way", card: EMPTY, steps: &[DOWN, DOWN, OK, OK, RIGHT, RIGHT, RIGHT] },
    Scene {
        name: "a large picture",
        card: EMPTY,
        steps: &[
            RIGHT,
            RIGHT,
            OK,
            UP,
            UP,
            UP,
            OK,
            BACK,
            DOWN,
            DOWN,
            DOWN,
            OK,
            OK,
            Step::Hold(Key::Right),
            Step::Hold(Key::Right),
            Step::Hold(Key::Right),
            Step::Hold(Key::Down),
            Step::Hold(Key::Down),
            OK,
            RIGHT,
            RIGHT,
            OK,
            LEFT,
            LEFT,
            LEFT,
            DOWN,
            DOWN,
        ],
    },
    Scene {
        name: "a picture as wide as the display, seen whole",
        card: EMPTY,
        steps: &[
            RIGHT,
            RIGHT,
            OK,
            UP,
            UP,
            UP,
            OK,
            BACK,
            DOWN,
            DOWN,
            OK,
            Step::Hold(Key::Right),
            Step::Hold(Key::Right),
            Step::Hold(Key::Right),
            Step::Hold(Key::Right),
            Step::Hold(Key::Down),
            Step::Hold(Key::Down),
            OK,
            Step::Hold(Key::Right),
            Step::Hold(Key::Right),
            Step::Hold(Key::Right),
            OK,
            BACK,
            RIGHT,
            OK,
            UP,
            DOWN,
        ],
    },
    Scene { name: "one frame", card: EMPTY, steps: &[OK, OK, BACK, RIGHT] },
    Scene { name: "a frame of three", card: PICTURES, steps: &[RIGHT, RIGHT, DOWN, OK, OK] },
    Scene { name: "what is done with frames", card: PICTURES, steps: &[RIGHT, RIGHT, DOWN, OK, OK, BACK, RIGHT] },
    Scene { name: "it plays", card: PICTURES, steps: &[RIGHT, RIGHT, DOWN, OK, OK, BACK, RIGHT, OK, Step::Wait(400)] },
    Scene {
        name: "it stands still, one frame on",
        card: PICTURES,
        steps: &[RIGHT, RIGHT, DOWN, OK, OK, BACK, RIGHT, OK, OK, RIGHT, UP],
    },
    Scene {
        name: "to choose a frame",
        card: PICTURES,
        steps: &[RIGHT, RIGHT, DOWN, OK, OK, BACK, RIGHT, DOWN, OK, RIGHT],
    },
    Scene {
        name: "the speed",
        card: PICTURES,
        steps: &[RIGHT, RIGHT, DOWN, OK, OK, BACK, RIGHT, DOWN, DOWN, DOWN, DOWN, DOWN, OK, RIGHT],
    },
    Scene { name: "its files, and a change that is not saved", card: EMPTY, steps: &[OK, OK, BACK, RIGHT, RIGHT] },
    Scene { name: "to lose the changes", card: EMPTY, steps: &[OK, OK, BACK, RIGHT, RIGHT, OK] },
    Scene { name: "the size of a new one", card: EMPTY, steps: &[RIGHT, RIGHT, OK] },
    Scene { name: "a size that is not in the list", card: EMPTY, steps: &[RIGHT, RIGHT, OK, UP, UP, OK, RIGHT, RIGHT] },
    Scene { name: "to open one", card: PICTURES, steps: &[RIGHT, RIGHT, DOWN, OK] },
    Scene { name: "none yet", card: EMPTY, steps: &[RIGHT, RIGHT, DOWN, OK] },
    Scene {
        name: "a file that is no picture",
        card: Card::In(&[("notes.c", "Buy milk")]),
        steps: &[RIGHT, RIGHT, DOWN, OK, OK],
    },
    Scene {
        name: "a file that is cut short",
        card: Card::In(&[(
            "Heart.xbm",
            "#define Heart_width 10\n#define Heart_height 9\nstatic unsigned char Heart_bits[] = {\n0xce,0x01,0xff",
        )]),
        steps: &[RIGHT, RIGHT, DOWN, OK, OK],
    },
    Scene {
        name: "how to save an animation",
        card: PICTURES,
        steps: &[RIGHT, RIGHT, DOWN, OK, OK, BACK, RIGHT, RIGHT, DOWN, OK],
    },
    Scene {
        name: "the name of a file that is there",
        card: PICTURES,
        steps: &[
            RIGHT,
            RIGHT,
            DOWN,
            OK,
            DOWN,
            OK,
            BACK,
            RIGHT,
            RIGHT,
            DOWN,
            DOWN,
            DOWN,
            OK,
            Step::Type("Ball"),
            UP,
            UP,
            OK,
            DOWN,
            OK,
        ],
    },
    Scene {
        name: "it is saved",
        card: EMPTY,
        steps: &[OK, OK, BACK, RIGHT, RIGHT, DOWN, DOWN, OK, OK, Step::Type("Dot")],
    },
    Scene {
        name: "only one frame is saved",
        card: PICTURES,
        steps: &[RIGHT, RIGHT, DOWN, OK, OK, BACK, RIGHT, RIGHT, DOWN, OK, RIGHT, RIGHT, DOWN, OK],
    },
    Scene {
        name: "to type it on a computer",
        card: PICTURES,
        steps: &[RIGHT, RIGHT, DOWN, OK, DOWN, OK, BACK, RIGHT, RIGHT, DOWN, DOWN, OK, OK],
    },
    Scene {
        name: "it waits for a computer",
        card: PICTURES,
        steps: &[RIGHT, RIGHT, DOWN, OK, DOWN, OK, BACK, RIGHT, RIGHT, DOWN, DOWN, OK, OK, OK],
    },
    Scene { name: "how the keys work", card: EMPTY, steps: &[LEFT, RIGHT, RIGHT, RIGHT, OK] },
    Scene {
        name: "one that was not saved the last time",
        card: Card::In(&[(
            "Unsaved.c",
            "// Not saved yet: Heart\nconst uint8_t _I_Unsaved_0[] = { 0x00, 0x36, 0x7f, 0x7f, 0x3e, 0x1c, 0x08};\n\
             const uint8_t* const _I_Unsaved[] = {_I_Unsaved_0};\n\
             const Icon I_Unsaved = {.width=7,.height=6,.frame_count=1,.frame_rate=0,.frames=_I_Unsaved};\n",
        )]),
        steps: &[],
    },
    Scene { name: "no card for the changes", card: Card::Out, steps: &[OK, OK, BACK, BACK] },
    Scene { name: "no card", card: Card::Out, steps: &[RIGHT, RIGHT, DOWN, OK] },
];
