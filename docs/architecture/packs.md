# Asset packs and animations

An asset pack is a folder on the card that changes how the device looks: its animations, its icons and its letters. The animations that come with the firmware have the same files. [`crates/packs`](../../crates/packs/src/lib.rs) reads all of them and decides which animation plays. [`crates/animations`](../../crates/animations/src/lib.rs) plays them on the home screen. [`areas/look`](../../areas/look/src/lib.rs) lists the packs, prepares one, has it as a setting, and reads its letters and icons back to draw with. No screen draws with those yet, and the firmware does not run the work that plays an animation.

What is written here was **read** in Momentum and compared with its own code on a computer, with the two packs of its release and with damaged ones ([the oracle](../../tools/oracle/README.md)). None of it was tried on a device.

## The files

```text
/ext/asset_packs/NAME/
  Anims/manifest.txt           which animations there are, and for whom
  Anims/ANIMATION/meta.txt     how one plays, and what the dolphin says
  Anims/ANIMATION/frame_0.bm   its pictures
  Anims/ANIMATION.film         all of an animation in one file, which is ours
  Icons/GROUP/ICON.bmx         an icon
  Icons/GROUP/ICON/meta        an icon that moves
  Icons/GROUP/ICON/frame_00.bm its pictures
  Fonts/Primary.u8f            letters, in the format of u8g2
/ext/dolphin/                  the original animations, as in Anims
```

- **Every part can be missing,** and then ours stays. With a `manifest.txt` the animations are those of the pack alone, without one the original ones, and without those [ours](#the-one-that-is-ours). A folder whose name starts with a dot is not a pack.
- **Packs of the first versions** were in `/ext/dolphin_custom`. Each moves to the new place at the start. One whose name is taken there stays where it is, whole, and is not in the list until a person renames it. This rule is ours. [`move_old`](../../areas/look/src/prepare.rs) does it, and the firmware does not call it yet. Momentum puts the two folders together and gives a number to each file whose name is taken, so nothing asks for it, and what one pack does not have comes from the other.
- **A picture** (`.bm`) is one byte that says if it is packed, and the dots: a row starts on a byte, and its first dot is the lowest bit. A packed one has a byte that means nothing and its length in two bytes, and then heatshrink with a window of 8 bits and a length of 4. It does not say its own size. An icon has it before the picture, in two numbers of four bytes, and the pictures of an animation have the size in their text file.
- **The pictures of an animation are `frame_0.bm`, and those of an icon `frame_00.bm`.** Momentum's document has the first for both, and its packer makes the right ones. So a pack made by hand can have the other, and [`Frame`](../../crates/packs/src/folder.rs) can name both.
- **There is no file for an icon called `.icon`.** The nearest thing is the folder of an icon that moves, whose `meta` has the width, the height, the pictures in a second and how many there are.
- **Slides** (`hdgr`) are several pictures in one file, for a person to go through. The firmware shows them after an update.

## A film

A folder of Momentum has a file for each picture. Our theme has 3,595 of them, and on a card with clusters of 32 KB each takes one: about 115 MB for 1 MB of pictures. So an animation can also be one file, a film. The list names it as it names a folder, and both can be in one pack. A folder is played as it is and is never turned into a film. When both have the same name the film plays. [`film.rs`](../../crates/packs/src/film.rs) reads and writes it, and its numbers have the low byte first:

| Bytes | What |
| --- | --- |
| 0 to 3 | `OXFM` |
| 4 | version, 1. A reader refuses any other |
| 5, 6 | width and height of the upright pictures, up to 64 by 128, or 0 and 0 when it has none |
| 7 | 0 |
| 8 to 15 | where the text is |
| 16 to 19 | length of the whole file |
| 20, 21 | how many pictures, 1 to 256 |
| 22, 23 | sum of the bytes before |
| from 24 on | where each picture is, and then where each upright one is |
| | the pictures, each as in a `.bm`, one behind the other |
| the end | the text, as in `meta.txt` |

"Where" is eight bytes: the place in the file in four, the length in two and the sum in two. The sum is a CRC-16 with the polynomial `0x1021`, from `0xffff`. So any picture is found in one step, a film that was cut short is known by its length, and a damaged picture by its own sum. A pack that has a damaged film says so when it is prepared, and that animation does not play.

- **Upright pictures are the same steps for a display that stands,** as many as the others and in the same order, so one text is enough. None has them yet, and `Play` shows the others.
- **One film for each animation, and not one for the theme.** An update writes what changed, and a change to one story is one file of about 35 KB and not 1 MB. Damage takes one animation and not all. For 29 files the clusters cost about 0.6 MB more than one file would.
- **Each picture is whole.** Kept as what differs from the one before, with a whole one at least every eighth, ours would take 604 to 725 KB and not 977, and the longest way to a picture would be 2.7 KB and not 0.5 KB. A step would not cost the card less, because a whole one is already in one block or two. It would save a third of a megabyte, and a damaged picture would take others with it.

What the card is asked for, in blocks of 512 bytes, for the 144 steps of our largest animation on a card of the simulator with clusters of 32 KB ([the test](../../crates/animations/tests/play.rs)):

| | Most for one step | All steps |
| --- | --- | --- |
| Film | 2 | 80 |
| Folder, each file looked for from the start | 20 | 1,832 |
| Folder, looked for from the last file on | 18 | 815 |

The last row is how a folder plays now. The files of one that was copied in the order of the letters have 1, 10, 100, 101 and then 11, so a step may still go through much of the folder.

How fast that can be depends on the card. The specification lets it take 100 ms for a read. If every read took that long, a film would go up to 5 pictures in a second at its worst step and 17 on average, and a folder one picture in 1.8 seconds at its worst step. With 1 ms for a read, which is **assumed**, a film holds 500 and a folder 55. The next picture is read as soon as the one before it shows, so a slow read is seen only when it takes longer than a step.

## Read in pieces

Momentum keeps the whole pack in memory, and each picture of the animation that plays. The largest animation of its release takes 49 KB that way. We keep what the text file says, the bubble that shows, the letters, and one picture or two: at most 1 KB each. [`Playing`](../../crates/packs/src/playing.rs) says which picture comes next, so that it is read before it has to show.

A packed picture only repeats what came up to 256 bytes before, and that is still in the picture. So it needs no other memory, wherever the pieces are cut.

## Prepared once

A pack has hundreds of files, and a start may not read all of them. So the first time that a person uses one, every file is checked, and what has a place here goes to one file in its folder, [`.oxi.theme`](../../areas/look/src/theme.rs). It starts with a digest of the names, the sizes and the dates of all the files: with the same ones the pack is in use at once, and with others it is prepared again. It is written whole or not at all, so to stop halfway leaves the pack that was in use. [`Worn`](../../areas/look/src/worn.rs) reads it back into a memory of a fixed size. What has no room there, or is not as it was written, stays ours.

Animations are not in it, only how many can play. They are read from their own files as they play.

## Made on a computer

`oxi theme pack` turns a folder of PNG pictures and letters into a pack, and `oxi theme check` says what is wrong with one. An agent has the same two through MCP. All of it is in [`crates/themes`](../../crates/themes/src/lib.rs), and needs nothing else installed.

- **The same files as Momentum's packer, byte by byte,** from the folder that a maker of themes has today. Its answers are [recorded](../../tools/oracle/README.md), dots of grays included.
- **So what is transparent in a PNG takes the color that the file has under it,** which is most often black. An icon drawn on nothing comes out as a black box in both, and here that is said.
- **The check is that of the device.** The program runs the same code on a card that it makes up, and says the answer about the file that the person drew, not about the one that was packed.
- **What is too large is packed all the same,** because Momentum may show it, and the check says that this device will not.
- **It makes folders and no films,** so a theme made with it plays on a Flipper with Momentum too. A film in the folder goes on as it is, and is checked.
- **What would never be used is named.** An animation that is not in `manifest.txt` is one, and is left out.
- **A folder that `oxi` did not make stays,** and so does one that was changed since, until the person says `--over`. A hidden file, `.oxi-packed`, has what was made. The old theme goes only when the new one is whole. The folder that is read is never written, whatever is asked.
- **The preview is the home screen of our own shell,** with the pictures of each animation. Letters and icons stand below it by themselves, because no screen draws with them yet.

Where Momentum's packer goes wrong, ours does not follow:

- The pictures of an icon that moves go by their numbers, 2 before 10. There they go by letters.
- `frame_01.png` of an animation is its picture 1. There it is packed under a name that no device looks for.
- A PNG with grays of 16 bits keeps its grays. There nearly all of them become white.
- `.PNG` is a picture too.
- Everything that cannot be read is listed at once. There the first one ends it all.

## The one that is ours

`Oxi` has [our own dolphin](../design/brand.md#the-dolphin-that-moves). It is made from code each time and is not in git: `cargo bundle --files FILES` draws it and puts it into the package as films, beside `FILES`, and `cargo dolphin` writes the same to `target/themes/Oxi`. `cargo dolphin momentum FOLDER` writes it as folders, for a Flipper with Momentum. An update from a version that had it as folders takes those files away, as [any that the new version does not have](update.md). It is in the list as any other, and it also plays by itself on a card that has no original animations. It never goes to `/ext/dolphin`, because those files belong to the other firmware, which reads them too.

## What is too large, or damaged

A pack comes from anywhere. What is wrong hides nothing else, and always has an answer:

| What | Limit | Beyond it |
| --- | --- | --- |
| Picture | 128 by 64 | `TooLarge`: ours stays, or the animation that says that something is wrong |
| Picture that ends early | | `CutShort`. Bytes after the last dot do not matter |
| Film that is not as it was written | | `Damaged`: the animation does not play |
| Pictures of one animation, icon or file | numbers from 0 to 255 | an error |
| Steps of an animation, both parts | 255 | an error, and the animation does not play |
| Bubbles | 20 sets, of any number of bubbles | the first 20 count |
| Text of a bubble | 100 bytes in the file | that bubble is left out |
| Bubble with a wrong or a missing line | | that bubble is left out |
| Name of a pack | 64 bytes | it is not in the list. Momentum has 31, and lists a longer one that cannot be found when it is chosen |
| Name of an animation | 64 bytes | that entry is left out |
| Entry of the list with a wrong or a missing line | | that entry is left out |
| Any other number | 255, or 65,535 seconds | as large as it can be |
| Letters | the memory that there is | whoever reads the file decides. All of it is checked once, and no letter can be wrong after that |

Momentum wants the lines of both text files in one order, and drops the rest of the list at the first that is not. We take them in any order.

## Which animation plays

An animation may play when the level and the mood of the dolphin are in its range, or when the person asked for all of them. In Momentum two are inside the firmware and join every list: one for a battery that does not hold its charge, one for no card. Here the dolphin of the firmware tells both, as said below. Chance chooses among those, by weight, and the one that plays now only plays again when there is no other.

[`Tally`](../../crates/packs/src/choice.rs) goes through the list twice, adding up and then finding, so the list stays on the card. Each animation comes as often as in Momentum. For the same number of chance it is another one, because Momentum goes through its list from the end.

Before all of that comes what [the dolphin](../../areas/home/src/dolphin.rs) has to tell, in words of ours: that it can go up a level, that there is no card, that the card cannot be read, that a new card works, and that the battery holds 70 percent or less of what it once did. When no list of animations is on the card, it says that files are missing. A new level stays for as long as it is there to take. What is wrong is said again at each key, and after twelve seconds the dolphin rests, and then sleeps. The battery is said once after each start. That a card works goes by itself. In Momentum each one stays until a short press of Right. Here none has to be sent away, so the arrows open what the person chose for them, except that Right goes up a level when there is one to go up.

A person chooses how long an animation stays: as its file says, for ever, or any time up to a day.

What a person would notice next to Momentum:

- The active part starts as the key is pressed. Momentum waits for two steps, which takes a second in an animation with two pictures a second.
- After an app closes, an animation goes on where it stood. Momentum starts it again, with its active part.
- When no animation has a weight they all count the same. Momentum divides by zero there, which on this chip always gives the first of its list that does not play (**read** in its program and the manual of the core).

## What a pack replaces

For whoever changes `crates/design`: what of Momentum has a place there, and what does not. The names are in [`pieces.rs`](../../crates/packs/src/pieces.rs).

| In the pack | Here |
| --- | --- |
| `Fonts/Primary` | the bold letters |
| `Fonts/Secondary` | the regular letters |
| `Fonts/BigNumbers` | the numerals |
| `Fonts/Keyboard`, `Fonts/BatteryPercent` | the regular letters in these two places. We have none of their own |
| 17 icons of up to 10 by 10 dots | 14 of our 56 icons |
| the other 255 icons, and the 15 that move | nothing |
| `Anims` | the animations of the home screen |

- **Our other 42 icons have none in Momentum,** such as Gate, Car, Pencil and Trash. With a pack of Momentum they stay ours, next to those that changed. A pack made for us has them in `Icons/Oxi`, by the names in `pieces.rs`: `Icons/Oxi/Gate.bmx`. Any of our icons can be there, and wins over the one of Momentum for the same thing.
- **Ours are 9 by 9 dots, and most of Momentum's lists have 10 by 10.** A row and a column have to go, or the lists have to make room.
- **Most of Momentum's icons are pictures for one screen of its own,** such as the 96 for its infrared panels, the pictures next to a question and the 14 dot icons of its main menu. Our screens are laid out in another way, so these have nowhere to go today. A main menu, a passport or a lock that has a place for a picture of a pack needs one more kind of place in `pieces.rs`, which only knows our small `Icon`s.
- **The pieces that draw icons take one of ours by its name.** `Worn` gives a picture of the pack for that name, or none, and the piece that draws has to ask it.
- **The letters of design have a fixed height,** and a place for an accent. Those of a pack say their own line, above and below, and can be higher than a row. A letter that a pack does not have is best drawn as ours, since a font made for English has no "ã".
- **A bubble has no size in the file.** It is as wide as its text in the letters that are in use, and its place is that of its corner.
