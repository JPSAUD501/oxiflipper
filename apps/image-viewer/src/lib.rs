// SPDX-License-Identifier: GPL-3.0-only

//! Shows a picture from the SD card on the whole display: those made for Momentum's app, those of the firmware, and the
//! `.bmp` of any program that paints.

#![no_std]
#![forbid(unsafe_code)]

pub mod bits;
mod bmp;
mod icon;
mod scenes;

use oxiflipper_design::{Action, Canvas, Detail, Icon, Ink, Key, Line, Row, Touch, Turn};
use oxiflipper_kit::{About, Both, Change, Group, Language, License, Origin, Scene, With, name_of};
use oxiflipper_viewer::{Document, Next, Problem, Viewer, Viewing};

use bits::{BYTES, Order, Shape};
use bmp::{Bmp, Crop};
use scenes::SCENES;

pub type ImageViewer = Viewing<Image>;

pub struct Image {
    bits: [u8; BYTES],
    shape: Shape,
    /// Dark and clear are the other way round.
    is_negative: bool,
    source: Source,
}

#[expect(clippy::large_enum_variant, reason = "there is no heap, and there is only one")]
enum Source {
    /// All of it is there from the start.
    Bits { is_mirrored: bool },
    Bmp {
        bmp: Bmp,
        crop: Crop,
        /// The next dot to paint. None is that it is done.
        turn: Option<u32>,
    },
}

#[derive(Clone, Copy)]
pub enum Choice {
    Negative,
    Mirror,
    FullSize,
}

struct Words {
    negative: &'static str,
    mirror: &'static str,
    full_size: &'static str,
    change: &'static str,
    picture: &'static str,
}

const WORDS: &Both<Words> = &Both {
    english: Words { negative: "Invert", mirror: "Mirror", full_size: "Zoom", change: "Change", picture: "Picture" },
    portuguese: Words { negative: "Inverso", mirror: "Espelho", full_size: "Zoom", change: "Mudar", picture: "Imagem" },
};

const OTHER_KIND: &Both<[&str; 2]> = &Both {
    english: ["It does not open", "Save it as a .bmp that is not compressed"],
    portuguese: ["Esta imagem não abre", "Salve como .bmp sem compressão"],
};

/// How many dots an arrow goes over in a picture that is larger than the display.
const STEP: u32 = 32;

impl Image {
    /// Whether it lies on its side, because that is how it has room.
    fn is_turned(&self, is_portrait: bool) -> bool {
        let (width, height) = if is_portrait { (64, 128) } else { (128, 64) };
        self.shape.width > width || self.shape.height > height
    }

    fn paint(&mut self, new: Crop) {
        if let Source::Bmp { crop, turn, .. } = &mut self.source
            && *crop != new
        {
            (*crop, *turn) = (new, Some(0));
            (self.shape, self.bits) = (new.shape, [0; BYTES]);
        }
    }

    /// Goes to another part of a picture that is larger than the display.
    fn go(&mut self, key: Key, turn: Turn) {
        let is_portrait = turn == Turn::Portrait;
        let key = match (key, self.is_turned(is_portrait), is_portrait) {
            (key, false, _) => key,
            // Where the arrow points in the picture, as `draw` turns it.
            (Key::Down, _, true) | (Key::Up, _, false) => Key::Right,
            (Key::Up, _, true) | (Key::Down, _, false) => Key::Left,
            (Key::Right, _, true) | (Key::Left, _, false) => Key::Up,
            (Key::Left, _, true) | (Key::Right, _, false) => Key::Down,
            (key @ (Key::Ok | Key::Back), ..) => key,
        };
        let Source::Bmp { bmp, crop, .. } = &self.source else { return };
        let (left, top) = match key {
            Key::Left => (crop.left.saturating_sub(STEP), crop.top),
            Key::Right => (crop.left + STEP, crop.top),
            Key::Up => (crop.left, crop.top.saturating_sub(STEP)),
            Key::Down => (crop.left, crop.top + STEP),
            Key::Ok | Key::Back => return,
        };
        self.paint(bmp.part(left, top));
    }

    fn is_full_size(&self) -> bool {
        matches!(&self.source, Source::Bmp { bmp, crop, .. } if *crop != bmp.whole())
    }
}

impl Viewer for Image {
    const ABOUT: About = About {
        id: "image_viewer",
        name: Both { english: "Image Viewer", portuguese: "Ver imagens" },
        purpose: Both { english: "Shows a picture from the SD card", portuguese: "Mostra uma imagem do cartão SD" },
        group: Group::Media,
        folder: "image_viewer",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/image_viewer",
            authors: "Ivan Polushin (polioan)",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: oxiflipper_design::Drawing<'static> = icon::ICON;
    const SCENES: &'static [Scene] = SCENES;
    const ENDS: &'static [&'static str] = &[".bm", ".bmp", ".bmx"];
    const INVITE: Both<&'static str> =
        Both { english: "Choose a .bmp or .bm picture", portuguese: "Escolha uma imagem .bmp ou .bm" };
    type Choice = Choice;

    fn new(options: u32) -> Self {
        let shape = Shape { width: 0, height: 0, order: Order::HighestFirst };
        Self { bits: [0; BYTES], shape, is_negative: options & 1 == 1, source: Source::Bits { is_mirrored: false } }
    }

    fn options(&self) -> u32 {
        self.is_negative.into()
    }

    fn open(&mut self, _place: u32, document: &mut Document, with: &mut With<'_>) -> Result<(), Problem> {
        const NO_PICTURE: Problem = Problem::Said(OTHER_KIND);
        (self.source, self.bits) = (Source::Bits { is_mirrored: false }, [0; BYTES]);
        if Bmp::is_one(document) {
            let bmp = Bmp::read(document, with.files)?.ok_or(NO_PICTURE)?;
            let crop = bmp.whole();
            self.shape = crop.shape;
            self.source = Source::Bmp { bmp, crop, turn: Some(0) };
            return self.work(document, with);
        }
        if document.size() as usize > BYTES + 16 {
            return Err(NO_PICTURE);
        }
        document.read_on(0, document.size(), with.files)?;
        let has_size = name_of(document.name(), ".bmx") != name_of(document.name(), "");
        self.shape = bits::read(document, has_size, &mut self.bits).ok_or(NO_PICTURE)?;
        Ok(())
    }

    fn draw(&self, _document: &Document, _language: Language, canvas: &mut Canvas<'_>) {
        let Shape { width, height, order } = self.shape;
        let stride = width.div_ceil(8);
        let is_turned = self.is_turned(canvas.is_portrait());
        let (across, down) = if is_turned { (height, width) } else { (width, height) };
        let place = canvas.area().center(across as i32, down as i32);
        for y in 0..height {
            for x in 0..width {
                let byte = self.bits.get((y * stride + x / 8) as usize).copied().unwrap_or(0);
                if (byte & order.bit(x) != 0) == self.is_negative {
                    continue;
                }
                let (column, row) = match (is_turned, canvas.is_portrait()) {
                    (false, _) => (x, y),
                    // Upright when the device is held the other way.
                    (true, true) => (height - 1 - y, x),
                    (true, false) => (y, width - 1 - x),
                };
                canvas.dot(place.x + column as i32, place.y + row as i32, Ink::Dark);
            }
        }
        canvas.keep();
    }

    fn touch(
        &mut self,
        touch: Touch,
        _document: &mut Document,
        with: &mut With<'_>,
    ) -> Result<Option<Change>, Problem> {
        match touch {
            Touch::Press(key) | Touch::Repeat(key) if key != Key::Ok && self.is_full_size() => {
                self.go(key, with.turn);
                Ok(Some(Change::Stay))
            }
            _ => Ok(None),
        }
    }

    fn choices(&self) -> &'static [Choice] {
        match &self.source {
            Source::Bits { .. } => &[Choice::Negative, Choice::Mirror],
            Source::Bmp { bmp, .. } if bmp.is_larger() => &[Choice::Negative, Choice::FullSize],
            Source::Bmp { .. } => &[Choice::Negative],
        }
    }

    fn row(&self, choice: Choice, language: Language) -> Row<'static> {
        let words = WORDS.of(language);
        let (name, is_on) = match choice {
            Choice::Negative => (words.negative, self.is_negative),
            Choice::Mirror => (words.mirror, matches!(self.source, Source::Bits { is_mirrored: true })),
            Choice::FullSize => (words.full_size, self.is_full_size()),
        };
        Row::new(name, Action::press(words.change)).detail(Detail::Switch(is_on)).icon(match choice {
            Choice::Negative => Icon::Light,
            Choice::Mirror => Icon::Turn,
            Choice::FullSize => Icon::Eye,
        })
    }

    fn choose(&mut self, choice: Choice, _document: &mut Document, _with: &mut With<'_>) -> Result<Next, Problem> {
        match choice {
            Choice::Negative => self.is_negative = !self.is_negative,
            Choice::Mirror => {
                if let Source::Bits { is_mirrored } = &mut self.source {
                    (*is_mirrored, self.shape.order) = (!*is_mirrored, self.shape.order.other());
                }
            }
            Choice::FullSize => {
                if let Source::Bmp { bmp, .. } = &self.source {
                    let new = if self.is_full_size() { bmp.whole() } else { bmp.part(0, 0) };
                    self.paint(new);
                }
            }
        }
        Ok(Next::Menu)
    }

    fn fact(&self, language: Language) -> Option<(&'static str, Line)> {
        let (width, height) = match &self.source {
            Source::Bits { .. } => (self.shape.width, self.shape.height),
            Source::Bmp { bmp, .. } => (bmp.width, bmp.height),
        };
        Some((WORDS.of(language).picture, Line::from_format(format_args!("{width} x {height}"))))
    }

    fn is_working(&self) -> bool {
        matches!(self.source, Source::Bmp { turn: Some(_), .. })
    }

    fn work(&mut self, document: &mut Document, with: &mut With<'_>) -> Result<(), Problem> {
        if let Source::Bmp { bmp, crop, turn } = &mut self.source
            && let Some(next) = *turn
        {
            *turn = bmp.paint(*crop, next, &mut self.bits, document, with.files)?;
        }
        Ok(())
    }
}
