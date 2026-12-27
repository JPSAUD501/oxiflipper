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

The same animal as in the mark: a dark back, a light belly, a round eye and a short beak. Its body is written down once, as curves, in [`curves.rs`](../../crates/design/src/dolphin/curves.rs). A picture says how it bends, turns and looks, and the program places the dots. So it is the same dolphin in every picture, and a change to it reaches all of them.

It lives in three places:

- **In the firmware, at home,** which draws each picture from the curves just before it is shown, for a card without animations and for what is wrong. A move is a few numbers in [`moves.rs`](../../crates/animations/src/ours/moves.rs), not pictures, so it is smooth at any speed and takes next to no room.
- **In the firmware, in [the moments that are its own](interface.md#the-dolphin),** which are drawn in the same way, as large as their place.
- **In [`themes/Oxi`](../../themes/Oxi),** as the PNG and the text files that makers of themes use, which `cargo dolphin` draws. Each animation is a small story without words, with a beginning, a turn and an end, and a short scene for a key. They are in [`stories`](../../tools/dolphin/src/stories.rs) by where they happen: at the surface, under it, at night, and in a bad mood. Some are there from the first level, more come as the dolphin grows, and three are for when nobody was there for long.

**On a display held upright it is not the same picture made smaller.** One sees the sky, the water and the ground at once, as in a cut through the sea. The dolphin stands in it with its head over the surface, so the height is used from the clock down to the sand, and it leaps straight up. In the firmware it does the same moves there, and [`upright.rs`](../../crates/animations/src/ours/upright.rs) only says what each of them is for one that stands. The stories are told again in [`upright`](../../tools/dolphin/src/upright/mod.rs), with the same body and the same things: what falls has a sky to fall out of, and what lives at the bottom has a bottom.

All of them have [one sea](../../crates/design/src/dolphin/water.rs), and the dolphin lies in it:

- **The surface cuts it.** Over the water are its back, its fin, its eye and its beak. What is under is not drawn, except in the cut on an upright display, where the line of the surface ends at its body. It is never a whole dolphin on top of a line.
- **The water answers it.** It ends at the body and bends around it, heaps up before the chest and closes behind the fin. What moves leaves a wake, which goes away behind it. What floats beside it lies in the water in the same way.
- **The body answers the water.** It goes up and down with the wave and leans as the wave does.
- **A leap is a leap.** All of it is out of the water, drops fall off it, and where it goes in there is a splash and then rings. Under water, and where it lies on something, one sees all of it.

How a story is made:

- **It begins and ends at home:** the dolphin at rest in the water, in the one place that [`stage.rs`](../../tools/dolphin/src/stage.rs) names, and [its own](../../tools/dolphin/src/upright/stage.rs) for upright. That is also where the firmware's own one rests. One animation goes over into the next there, without a jump. `cargo dolphin` refuses one that does not.
- **It gets under water and into the night in front of the person.** It dives and the view follows, or, upright, one sees both at once. The night comes over the sky, and the day after it. Nothing is cut.
- **What is quick has a picture for each step, up to 12 in a second. What is slow has half of them,** and water alone moves less often. A pose that has to be read is held. A picture that is the same as another one is one file.
- **The status line has its place:** the top right corner across, and the first ten rows upright, where only the sky, a line or something on its way up comes by.
- **A story has 254 steps at most,** because upstream counts them in one byte. Upstream also loads the pictures of one animation into memory at once, and the largest one across is 51 KB. It never opens the upright ones.
- **At night only its outline is light,** so that it stays a dark dolphin.

To judge one, `cargo dolphin sheets FOLDER` puts its pictures side by side, and `cargo dolphin films FOLDER` plays it at its true speed, each across and upright. `cargo dolphin moves FOLDER` makes the same of what the one in the firmware does. A browser plays them.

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
