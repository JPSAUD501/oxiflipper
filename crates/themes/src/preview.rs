// SPDX-License-Identifier: GPL-3.0-only

//! How a theme looks, as one picture. The animations are the home screen of the device itself, which plays them from a card
//! in memory with a clock that is moved by hand. The letters are those of the files, and the icons are as they go to the
//! screens.

use std::{
    collections::BTreeSet,
    io,
    task::{Context, Poll, Waker},
};

use oxiflipper_animations::{Bench, Piece, Play, Tools, play};
use oxiflipper_app::{Job, Needs, News, Runner, Why};
use oxiflipper_area_home as home;
use oxiflipper_design::{Canvas, Frame, HEIGHT, Icon, Ink, Key, Moment, Turn, WIDTH};
use oxiflipper_files::parts;
use oxiflipper_packs::{Entry, Font, Letters, ManifestReader};
use oxiflipper_ports::Files;
use oxiflipper_pretend::{ThemePages, run};
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_storage::{Error, Storage};
use oxiflipper_ui::{Ending, Order, Told};

use crate::{
    Packed,
    device::{Room, THEMES, settle},
    problem::Problems,
    system::{Found, Work},
};

/// The light of the display, its dots, and the paper around, as `docs/screens` has them.
const COLORS: [[u8; 3]; 3] = [[0xff, 0x8c, 0x29], [0x1b, 0x12, 0x0c], [0xff, 0xf6, 0xec]];
/// The dots of light around a picture, as the display has.
const EDGE: usize = 3;
const APART: usize = 6;
/// Each dot becomes a square this wide.
const SCALE: usize = 2;
/// How many pictures of each part of an animation there are, side by side, for each way to hold the display.
const EACH: usize = 3;
/// How long each part is watched, in milliseconds, and how often.
const WATCHED: u32 = 8_000;
const EVERY: u32 = 50;

/// A PNG with a row for each thing.
#[derive(Debug)]
pub struct Preview {
    pub png: Vec<u8>,
    /// What each row shows, from the top.
    pub rows: Vec<String>,
    /// Animations that there was no place for.
    pub left: usize,
}

impl Packed {
    /// With at most so many animations. None when there is nothing to draw.
    pub fn preview(&self, most: usize) -> io::Result<Option<Preview>> {
        // What is wrong is in the report.
        let room = Room::with(self, &mut Problems::default());
        let mut rows = Vec::new();
        let mut left = 0;
        for name in self.animations() {
            if rows.len() == most {
                left += 1;
                continue;
            }
            let mut frames = room.watch(&name, Turn::Landscape);
            frames.extend(room.watch(&name, Turn::Portrait));
            if !frames.is_empty() {
                rows.push((name, frames));
            }
        }
        for letters in Letters::ALL {
            let file = self.files.get(&format!("Fonts/{}.u8f", letters.file()));
            if let Some(Ok(font)) = file.map(|file| Font::new(&file.bytes)) {
                rows.push((format!("letters of {}", letters.file()), written(&font, letters)));
            }
        }
        let mut pages = ThemePages::new();
        let (theme, mut frame) = (room.worn(&mut pages), Frame::new());
        let canvas = Canvas::new(&mut frame, Turn::Landscape, Moment::default()).in_theme(theme.as_ref());
        let icons = Icon::ALL.iter().map(|icon| (canvas.icon(*icon), icon.drawing()));
        let icons: Vec<_> =
            icons.filter(|(theirs, ours)| theirs.bits() != ours.bits()).map(|(theirs, _)| theirs).collect();
        if !icons.is_empty() {
            const SIDE: i32 = 12;
            let mut frames = Vec::new();
            for icons in icons.chunks(WIDTH / SIDE as usize * (HEIGHT / SIDE as usize)) {
                frames.push(drawn(|canvas| {
                    for ((x, y), icon) in cells(SIDE).zip(icons) {
                        canvas.draw(icon, x + (SIDE - icon.width()) / 2, y + (SIDE - icon.height()) / 2);
                    }
                }));
            }
            rows.push(("icons".into(), frames));
        }
        if rows.is_empty() {
            return Ok(None);
        }
        let png = sheet(&rows.iter().map(|(_, frames)| &frames[..]).collect::<Vec<_>>()).map_err(io::Error::other)?;
        Ok(Some(Preview { png, rows: rows.into_iter().map(|(name, _)| name).collect(), left }))
    }

    /// Those of the list, each once.
    fn animations(&self) -> Vec<String> {
        let list = self.files.get("Anims/manifest.txt").map_or(&[][..], |file| &file.bytes);
        let (mut names, mut seen, mut reader) = (Vec::new(), BTreeSet::new(), ManifestReader::new());
        let Ok(()) = parts(list, |part| {
            if let Ok(Some(entry)) = reader.read(&part)
                && seen.insert(entry.name.to_owned())
            {
                names.push(entry.name.to_owned());
            }
            Ok::<_, std::convert::Infallible>(())
        });
        names
    }
}

fn cells(side: i32) -> impl Iterator<Item = (i32, i32)> {
    let (across, down) = (WIDTH as i32 / side, HEIGHT as i32 / side);
    (0..down).flat_map(move |y| (0..across).map(move |x| (x * side, y * side)))
}

/// What the display shows, and how a person holds it to see that.
struct Shot {
    frame: Frame,
    turn: Turn,
}

impl Shot {
    /// How many dots it has across and down.
    const fn size(&self) -> (usize, usize) {
        match self.turn {
            Turn::Landscape | Turn::LeftHanded => (WIDTH, HEIGHT),
            Turn::Portrait => (HEIGHT, WIDTH),
        }
    }

    fn is_dark(&self, x: usize, y: usize) -> bool {
        match self.turn {
            Turn::Landscape => self.frame.is_dark(x, y),
            Turn::LeftHanded => self.frame.is_dark(WIDTH - 1 - x, HEIGHT - 1 - y),
            Turn::Portrait => self.frame.is_dark(y, HEIGHT - 1 - x),
        }
    }
}

fn drawn(draw: impl FnOnce(&mut Canvas<'_>)) -> Shot {
    let mut frame = Frame::new();
    let turn = Turn::Landscape;
    draw(&mut Canvas::new(&mut frame, turn, Moment::default()));
    Shot { frame, turn }
}

/// All that a text needs, over as many pictures of the display as it takes. A letter that is not there is a box.
fn written(font: &Font<'_>, letters: Letters) -> Vec<Shot> {
    let text = match letters {
        Letters::Numerals => "0123456789",
        Letters::Percent => "0123456789%",
        Letters::Bold | Letters::Regular | Letters::Keyboard => {
            "ABCDEFGHIJKLMNOPQRSTUVWXYZ abcdefghijklmnopqrstuvwxyz 0123456789 .,:;!?'\"()/%+-_@# \
             ÀÁÂÃÇÉÊÍÓÔÕÚÜ àáâãçéêíóôõúü"
        }
    };
    let (above, below) = (i32::from(font.above()), i32::from(font.below()));
    let line = above + below + 2;
    let mut frames = Vec::new();
    let mut rest = text.chars().peekable();
    while rest.peek().is_some() {
        frames.push(drawn(|canvas| {
            let mut base = 2 + above;
            while base + below < HEIGHT as i32 && rest.peek().is_some() {
                let mut x = 2;
                while let Some(letter) = rest.peek().copied() {
                    let glyph = font.glyph(letter);
                    let width = glyph.map_or(5, |glyph| i32::from(glyph.advance).max(1));
                    if x > 2 && x + width > WIDTH as i32 - 2 {
                        break;
                    }
                    rest.next();
                    match glyph {
                        Some(glyph) => {
                            let left = x + i32::from(glyph.left);
                            let top = base - i32::from(glyph.bottom) - i32::from(glyph.height);
                            glyph.runs(|column, row, length| {
                                for column in column..column.saturating_add(length) {
                                    canvas.dot(left + i32::from(column), top + i32::from(row), Ink::Dark);
                                }
                            });
                        }
                        None if letter == ' ' => {}
                        None => {
                            for at in 0..4 {
                                for (x, y) in
                                    [(x + at, base - 1), (x + at, base - 4), (x, base - 1 - at), (x + 3, base - 1 - at)]
                                {
                                    canvas.dot(x, y, Ink::Dark);
                                }
                            }
                        }
                    }
                    x += width;
                }
                base += line;
            }
        }));
    }
    frames
}

impl Room {
    /// The home screen as this animation plays: some pictures of the part that goes round, and some of the one that a key
    /// starts. There are none when it does not play.
    fn watch(&self, name: &str, turn: Turn) -> Vec<Shot> {
        // It is the only one of the list, and plays for a dolphin of any level.
        let list = format!(
            "Filetype: Flipper Animation Manifest\nVersion: 1\n\nName: {name}\nMin butthurt: 0\nMax butthurt: 14\n\
             Min level: 1\nMax level: 30\nWeight: 1\n"
        );
        if name.len() > Entry::LONGEST_NAME || run(self.change_list(&list)).is_err() {
            return Vec::new();
        }

        let jobs: Runner<Play, Piece, 8> = Runner::new();
        let mut tasks = self.tasks();
        tasks.add(async {
            let mut bench = Bench::new();
            loop {
                let (running, first) = jobs.next().await;
                let (changes, tell) = (running.changes(), running.tell::<Piece>());
                let mut files = Files::new(&self.desks[0]);
                let (clock, random) = (&self.device.clock, &self.device.random);
                let tools = Tools { files: &mut files, clock, random, bench: &mut bench };
                let takes = || changes.take();
                let _ = running.run(clock, || running.stop().race(|| play(tools, &first, &takes, &tell))).await;
            }
        });

        let mut shell = self.shell(turn);
        let (mut now, mut plays, mut all) = (0, false, Vec::new());
        for part in 0..2 {
            let mut seen: Vec<Frame> = Vec::new();
            if part == 1 {
                shell.down(Key::Back, now);
                now += EVERY;
                shell.up(Key::Back, now);
            }
            let end = now + WATCHED;
            while now < end {
                now += EVERY;
                shell.tick(now);
                let order = shell.order(|_| Some(now));
                if let Some(Order { number, work: Work::Home(work), .. }) =
                    order.and_then(|order| shell.whole(order).ok())
                {
                    match work {
                        home::Work::Play(play) => {
                            if let Some(front) = jobs.front() {
                                jobs.stop(front, Why::Person);
                                settle(&mut tasks);
                                while jobs.poll_news(&mut Context::from_waker(Waker::noop())).is_ready() {}
                            }
                            // Nothing else uses the device.
                            let _ =
                                jobs.start(Job { number, effect: Effect::Reads, needs: Needs::NOTHING, work: play });
                        }
                        // There are no files of a person on this card.
                        home::Work::Things => {
                            shell.tell(number, Told::Found(Found::Home(home::Found::Things(false))));
                            shell.tell(number, Told::Over(Ending::Done));
                        }
                        _ => {
                            shell.tell(number, Told::Found(Found::Home(home::Found::Count(0))));
                            shell.tell(number, Told::Over(Ending::Done));
                        }
                    }
                }
                if let Some(front) = jobs.front()
                    && let Some(Order { work: Work::Home(home::Work::Play(play)), .. }) =
                        shell.change(front).and_then(|order| shell.whole(order).ok())
                {
                    jobs.change(front, play);
                }
                loop {
                    let goes_on = tasks.step();
                    while let Poll::Ready((number, news)) = jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
                        if let News::Fact(piece) = news {
                            plays = match piece {
                                Piece::Shows { .. } => true,
                                Piece::Stands => false,
                                _ => plays,
                            };
                            shell.tell(number, Told::Found(Found::Home(piece.into())));
                        }
                    }
                    if !goes_on {
                        break;
                    }
                }
                tasks.run_for(&self.device.clock, EVERY.into());
                if plays {
                    let frame = shell.draw();
                    if !seen.iter().any(|other| is_same(other, &frame)) {
                        seen.push(frame);
                    }
                }
            }
            let count = seen.len();
            let chosen: BTreeSet<_> = (0..EACH.min(count)).map(|at| at * count / EACH.min(count)).collect();
            let chosen = seen.into_iter().enumerate().filter(|(at, _)| chosen.contains(at)).map(|(_, frame)| frame);
            for frame in chosen {
                if !all.iter().any(|other: &Shot| is_same(&other.frame, &frame)) {
                    all.push(Shot { frame, turn });
                }
            }
        }
        all
    }

    async fn change_list(&self, list: &str) -> Result<(), Error> {
        let mut storage = Storage::new(self.device.card.clone());
        storage.mount().await?;
        let path = format!("{THEMES}/{}/Anims/manifest.txt", self.theme.as_str());
        let mut saving = storage.save(&path).await?;
        saving.write(list.as_bytes()).await?;
        saving.finish().await?;
        storage.unmount().await
    }
}

fn is_same(one: &Frame, other: &Frame) -> bool {
    one.strips().eq(other.strips())
}

/// The pictures of the display, a row of them for each thing.
fn sheet(rows: &[&[Shot]]) -> Result<Vec<u8>, png::EncodingError> {
    const PAPER: u8 = 2;
    const AROUND: usize = 2 * EDGE + APART;
    let wide = |shots: &&[Shot]| shots.iter().map(|shot| shot.size().0 + AROUND).sum::<usize>();
    let tall = |shots: &&[Shot]| shots.iter().map(|shot| shot.size().1 + AROUND).max().unwrap_or_default();
    let width = rows.iter().map(wide).max().unwrap_or_default() + APART;
    let height = rows.iter().map(tall).sum::<usize>() + APART;
    let mut dots = vec![PAPER; width * height];
    let mut top = APART;
    for shots in rows {
        let mut left = APART;
        for shot in *shots {
            let (across, down) = shot.size();
            for y in 0..down + 2 * EDGE {
                for x in 0..across + 2 * EDGE {
                    let inside = x.checked_sub(EDGE).zip(y.checked_sub(EDGE)).filter(|(x, y)| *x < across && *y < down);
                    let is_dark = inside.is_some_and(|(x, y)| shot.is_dark(x, y));
                    dots[(top + y) * width + left + x] = u8::from(is_dark);
                }
            }
            left += across + AROUND;
        }
        top += tall(shots);
    }
    let mut pixels = Vec::with_capacity(dots.len() * SCALE * SCALE);
    for line in dots.chunks(width) {
        for _ in 0..SCALE {
            pixels.extend(line.iter().flat_map(|dot| [*dot; SCALE]));
        }
    }
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, (width * SCALE) as u32, (height * SCALE) as u32);
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_palette(COLORS.concat());
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&pixels)?;
    writer.finish()?;
    Ok(file)
}
