# Brand

![Oxiflipper](../../assets/brand/logo.svg)

## The idea

*Oxi* is oxide: rust, and the language the firmware is written in. *Flipper* is the device, and a dolphin's fin. The brand is a dolphin the color of rust, made of the same pixels the device shows.

**Everything is drawn in pixels, once.** The mark and the name are rows of `#` and `.` in [`brand.rs`](../../crates/design/src/brand.rs). The display draws them, and `cargo brand` turns the same rows into the files in `assets/brand`. To change the brand, change the rows.

## Name

- **Oxiflipper**, one word, capital O, no other capitals. In a command, a path or a package: `oxiflipper`.
- Said "OX-ee-flip-er".
- The one-line description is "A firmware for the Flipper Zero, written from scratch in Rust."
- It is always "for the Flipper Zero", never "Flipper's". The project is unofficial and says so wherever someone may first meet it.

## Mark

<img src="../../assets/brand/mark.svg" alt="A dolphin leaping in a circle" width="128">

A dolphin in the middle of a leap. Its body closes into the O of the name.

| File | Use |
| --- | --- |
| `logo.svg`, `logo-on-dark.svg` | Mark and name together. The first choice where there is room |
| `mark.svg`, `mark-on-dark.svg` | The mark alone, where the name is already there |
| `icon.svg` | Square places: a project icon, a favicon, an avatar |

- **Whole pixels.** Show it at a multiple of its own size: 32, 64, 96 or 128 pixels tall for the mark. In between, the edges blur.
- **Room around it.** At least 4 of its own pixels on every side.
- **One color at a time,** from the table below. No outline, shadow, gradient or tilt.
- **It faces right.** Do not mirror it.
- On the device it is black on the display's light, like everything else.

## The dolphin that moves

The same animal as in the mark: a dark back, a light belly, a round eye and a short beak. Its body is written down once, as curves, in [`tools/dolphin`](../../tools/dolphin/src/dolphin.rs). A picture says how it bends, turns and looks, and the program places the dots. So it is the same dolphin in every picture, and a change to it reaches all of them.

`cargo dolphin` draws the places where it lives:

- **In the firmware,** as pieces: one body, three tails, two fins, a few eyes and five pictures of a leap. [`ours.rs`](../../crates/animations/src/ours.rs) puts them together, for a card without animations and for what is wrong.
- **In [`curves.rs`](../../crates/design/src/puppet/curves.rs),** as the curves themselves, in whole numbers. The firmware bends them as it draws, for [the moments that are its own](interface.md#the-dolphin).
- **In [`themes/Oxi`](../../themes/Oxi),** as the PNG and the text files that makers of themes use. Each animation is a small story without words, in [`stories.rs`](../../tools/dolphin/src/stories.rs). The first ones are there from the first level, more come as the dolphin grows, and two are for when nobody was there for long.

- **To judge a new one,** `cargo dolphin sheets FOLDER` puts all its pictures side by side, also as they are when the display is upright, at half the size.
- **Something always rests.** Between two movements it stands still for seconds, and a picture that is the same as the last one costs nothing.
- **At night only its outline is light,** so that it stays a dark dolphin.

## Names of versions

Each version that brings something new has the name of a dolphin, and says it on its first page in the settings. 0.1 is Boto, the pink one of the Amazon. The name is one word that both languages write the same.

## Colors

| Name | Value | Use |
| --- | --- | --- |
| **Rust** | `#B7410E` | The brand's color: the mark on light, the icon's background, links and buttons |
| **Ember** | `#F08A4B` | Rust on a dark background |
| **Ink** | `#1B120C` | Text, and dark backgrounds |
| **Foam** | `#FFF6EC` | Text on dark, and light backgrounds |
| **Tide** | `#0E6E78` | The one accent that is not warm: information, and a second series in a chart |
| **Tide on dark** | `#5CC2CC` | Tide on a dark background |

Each works as text on the backgrounds it is meant for, with a contrast of 5 to 1 or more. Rust and Tide never carry text on Ink. Use Ember and Tide on dark there.

The orange of the pictures in `docs/screens` is the display's backlight, not a color of the brand. Do not use it elsewhere.

## Type

- **On the device,** the interface's own letters ([Interface](interface.md#letters)).
- **Anywhere else,** the system's font for text, and its monospace for code. The pixel lettering is only for the name. Do not write other words with it.

## Voice

Plain, short and calm, for someone who bought a curious little device and is not an engineer.

- Say what happened and what to do. "Card moved. Hold it still and try again", not "Read error 0x04".
- No hacker theater: no skulls, no "pwn", no pretending to be dangerous. What the device does is interesting enough.
- No blame, no exclamation marks, and no jokes in an error.
- In Portuguese, talk to the person as "você", and use the word people use: "controle", "cartão", "senha".

## What is not ours

Flipper Devices' logo, its dolphin, and the art and animations of the official firmware belong to them. Upstream's asset packs belong to whoever made them. None of that enters this repository, and nothing we draw should be mistaken for it.
