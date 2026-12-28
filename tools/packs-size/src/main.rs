// SPDX-License-Identifier: GPL-3.0-only

//! Calls everything that the packs have for the firmware, so that the linker keeps all of it. It is only measured, and
//! never runs. When the firmware reads packs, the firmware is what to measure, and this can go.
//!
//! ```sh
//! export RUSTFLAGS="-C link-arg=--entry=_start -C target-cpu=cortex-m4"
//! cargo build --locked --release --manifest-path tools/packs-size/Cargo.toml --target-dir target/packs-size \
//!     --target thumbv7em-none-eabihf
//! size -A target/packs-size/thumbv7em-none-eabihf/release/packs-size    # .text and .rodata
//! nm -S target/packs-size/thumbv7em-none-eabihf/release/packs-size      # and STATE_BYTES says how large each state is
//! ```
//!
//! With `--no-default-features` it calls the reader of text files and nothing of the packs. The firmware has that reader
//! already, so what the packs add is the difference.
//!
//! What Momentum takes for the same is in the `firmware.elf` of its SDK (`flipper-z-f7-sdk-mntm-012.zip`, in the release),
//! without its own reader of text files and what it needs of the system:
//!
//! ```sh
//! arm-none-eabi-nm -S firmware.elf | gawk '
//!     $3 ~ /[tTrR]/ && $4 ~ /^(asset_packs_|animation_(manager|storage|handler)_|bubble_animation_|slideshow_)/ ||
//!     $3 ~ /[tTrR]/ && $4 ~ /^(compress_(icon|alloc|free|decode)|heatshrink_decoder_)/ ||
//!     $3 ~ /[tT]/ && $4 ~ /^(u8g2_(font_|read_font|string_width|draw_string|Draw(Glyph|UTF8)|SetFont)|u8x8_utf8)/ ||
//!     $3 ~ /[tT]/ && $4 ~ /^u8g2_Get(Glyph|UTF8)Width/ { bytes += strtonum("0x" $2) }
//!     END { print bytes }'
//! ```

#![no_std]
#![no_main]

use core::fmt::{self, Write};
use core::hint::black_box;
use core::panic::PanicInfo;

use oxiflipper_files::{Place, Reader};

struct Nowhere;

impl Write for Nowhere {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        black_box(text);
        Ok(())
    }
}

#[cfg(feature = "packs")]
mod all {
    use core::mem::size_of;

    use oxiflipper_design::Icon;
    use oxiflipper_packs::{
        Animation, AnimationReader, BUILT_IN, Bubble, BubbleReader, Card, Conditions, Draw, Font, Form, Frame, Home, Letters,
        ManifestReader, Moving, Notices, Pace, Path, PictureReader, Playing, Size, Slides, Spelling, Stay, Tally,
        icon_names, is_name, order, slide_length,
    };

    use super::*;

    /// What is in memory at the same time or one after the other, in the order of docs/architecture/packs.md.
    #[unsafe(no_mangle)]
    static STATE_BYTES: [usize; 10] = [
        size_of::<Animation>(),
        size_of::<Playing>(),
        size_of::<Bubble>(),
        size_of::<AnimationReader>(),
        size_of::<BubbleReader>(),
        size_of::<ManifestReader>(),
        size_of::<PictureReader<'_>>(),
        size_of::<Reader<256>>(),
        size_of::<Font<'_>>(),
        size_of::<(Tally, Draw, Notices, Conditions)>(),
    ];

    #[inline(never)]
    fn pictures(file: &[u8], room: &mut [u8]) {
        let _ = black_box((Moving::read(file), slide_length(file)));
        let sizes = [Size::of_icon(file), Slides::read(file).map(|slides| slides.size)];
        for size in sizes.into_iter().flatten() {
            let Ok(mut reader) = PictureReader::new(size, room) else { continue };
            black_box(reader.read(file));
            if let Ok(picture) = reader.finish() {
                black_box(picture.is_dark(black_box(1), black_box(2)));
            }
        }
    }

    #[inline(never)]
    fn letters(file: &[u8]) {
        let Ok(font) = Font::new(file) else { return };
        black_box((font.line(), font.above(), font.below(), font.width(black_box("text"))));
        if let Some(glyph) = font.glyph(black_box('a')) {
            black_box((glyph.left, glyph.bottom, glyph.advance));
            glyph.runs(|x, y, length| _ = black_box((x, y, length)));
        }
    }

    #[inline(never)]
    fn paths(name: &str) {
        let home = if is_name(name) { Home::Pack(name) } else { Home::Original };
        let frame = Frame { number: black_box(1), spelling: black_box(Spelling::TwoDigits) };
        let paths = [
            Path::Icon { pack: name, name },
            Path::MovingIcon { pack: name, name },
            Path::MovingIconPicture { pack: name, name, frame },
            Path::Letters { pack: name, letters: black_box(Letters::Bold) },
            Path::Manifest(home),
            Path::Animation { home, name, form: Form::Upright },
            Path::AnimationPicture { home, name, frame },
            Path::Together { home, name, form: Form::Wide },
        ];
        let _ = paths.iter().try_for_each(|path| write!(Nowhere, "{}", black_box(path)));
        black_box((order(name, black_box("b")), icon_names(black_box(Icon::Radio))));
    }

    #[inline(never)]
    fn choice(file: &[u8], conditions: Conditions) {
        let mut tally = Tally::default();
        let mut draw = None;
        for _ in 0..2 {
            let mut reader = ManifestReader::new();
            let mut text = Reader::<256>::new();
            let mut file = file;
            while let Some(part) = text.next(&mut file) {
                match reader.read(&part) {
                    Ok(Some(entry)) if conditions.allow(&entry) => match &mut draw {
                        None => tally.add(entry.weight, entry.name == black_box("a")),
                        Some(draw) => _ = black_box(Draw::takes(draw, entry.weight, false)),
                    },
                    other => _ = black_box(other),
                }
            }
            black_box(reader.finish());
            BUILT_IN.iter().for_each(|entry| tally.add(entry.weight, false));
            draw = tally.draw(black_box(3));
        }
    }

    #[inline(never)]
    fn playing(file: &[u8]) {
        let mut reader = AnimationReader::new();
        let mut text = Reader::<256>::new();
        let mut rest = file;
        while let Some(part) = text.next(&mut rest) {
            let _ = black_box(reader.read(&part));
        }
        black_box(reader.unfinished());
        let Ok(animation) = reader.finish() else { return };
        let pace = Pace { speed: black_box(100), stay: black_box(Stay::Seconds(3)) };
        let mut playing = Playing::new(animation, pace, black_box(1), black_box(0));
        let mut bubble = None;
        if let Some(place) = playing.bubbles() {
            let mut reader = BubbleReader::default();
            let mut text = Reader::<256>::at(place);
            let mut rest = file;
            while let Some(part) = text.next(&mut rest) {
                bubble = reader.read(&part).ok().flatten();
            }
            black_box(reader.finish());
        }
        for now in 0..black_box(3) {
            black_box((playing.tick(now, 1), playing.press(now, 1), playing.next_at(), playing.ends_at()));
            black_box((playing.has_ended(now), playing.picture(), playing.next_picture()));
            if let Some(bubble) = &bubble {
                black_box((playing.shows(bubble), playing.is_over(bubble), bubble.text.as_str(), bubble.tail));
            }
            playing.pause(now);
            playing.resume(now);
        }
    }

    pub fn work(file: &[u8], room: &mut [u8]) {
        black_box(&STATE_BYTES);
        pictures(file, room);
        letters(file);
        paths(black_box("a"));
        let conditions =
            Conditions { butthurt: 1, level: 1, shows_all: false, is_battery_tired: false, has_card: true };
        choice(file, black_box(conditions));
        playing(file);
        let mut notices = Notices::new();
        while let Some(notice) = notices.next(black_box(Card::Broken), black_box(false)) {
            black_box(notice.animation());
        }
    }
}

/// What the firmware uses of the text files without any pack.
#[inline(never)]
fn text(mut file: &[u8]) {
    let mut reader = Reader::<256>::at(black_box(Place::START));
    while let Some(part) = reader.next(&mut file) {
        if let Some(field) = part.field {
            let _ = black_box((field.key, field.value.text()));
            let _ = black_box((field.value.numbers::<u8>().one(), field.value.numbers::<u32>().one()));
        }
    }
    let _ = write!(Nowhere, "{}{:02}", black_box(1), black_box(2_u8));
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

// SAFETY: this program has no other function with that name, and nothing calls this one.
#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    let mut room = [0; 1024];
    let file: &[u8] = black_box(b"file");
    text(file);
    #[cfg(feature = "packs")]
    all::work(file, black_box(&mut room));
    black_box(&mut room);
    loop {}
}
