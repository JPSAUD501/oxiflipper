# Asset packs and animations

An asset pack is a folder on the card that changes how the device looks: its animations, its icons and its letters. The animations that come with the firmware have the same files. [`crates/packs`](../../crates/packs/src/lib.rs) reads all of them and decides which animation plays. [`crates/animations`](../../crates/animations/src/lib.rs) plays them on the home screen. [`areas/look`](../../areas/look/src/lib.rs) lists the packs, prepares one and has it as a setting. [`crates/theme`](../../crates/theme/src/lib.rs) has the letters and the icons of the chosen one, and every screen is drawn with them. The firmware does not run either of the two works yet, the one that plays an animation and the one that takes a theme to the flash.

What is written here was **read** in Momentum and compared with its own code on a computer, with the two packs of its release and with damaged ones ([the oracle](../../tools/oracle/README.md)). None of it was tried on a device.

## The files

```text
/ext/asset_packs/NAME/
  Anims/manifest.txt           which animations there are, and for whom
  Anims/ANIMATION/meta.txt     how one plays, and what the dolphin says
  Anims/ANIMATION/frame_0.bm   its pictures
  Anims/ANIMATION/frames.bms   or all of them in one file. This one is ours
  Anims/ANIMATION/upright/     meta.txt and frames.bms, for the display held upright. This one is ours
  Icons/GROUP/ICON.bmx         an icon
  Icons/GROUP/ICON/meta        an icon that moves
  Icons/GROUP/ICON/frame_00.bm its pictures
  Fonts/Primary.u8f            letters, in the format of u8g2
/ext/dolphin/                  the original animations, as in Anims
```

- **Every part can be missing,** and then ours stays. With a `manifest.txt` the animations are those of the pack alone, without one the original ones, and without those [ours](#the-one-that-is-ours). A folder whose name starts with a dot is not a pack.
- **Packs of the first versions** were in `/ext/dolphin_custom`. Each moves to the new place at the start. One whose name is taken there stays where it is, whole, and is not in the list until a person renames it. This rule is ours, and [`move_old`](../../crates/theme/src/old.rs) does it whenever a card comes. Momentum puts the two folders together and gives a number to each file whose name is taken, so nothing asks for it, and what one pack does not have comes from the other.
- **A picture** (`.bm`) is one byte that says if it is packed, and the dots: a row starts on a byte, and its first dot is the lowest bit. A packed one has a byte that means nothing and its length in two bytes, and then heatshrink with a window of 8 bits and a length of 4. It does not say its own size. An icon has it before the picture, in two numbers of four bytes, and the pictures of an animation have the size in their text file.
- **The pictures of an animation are `frame_0.bm`, and those of an icon `frame_00.bm`.** Momentum's document has the first for both, and its packer makes the right ones. So a pack made by hand can have the other, and [`Frame`](../../crates/packs/src/folder.rs) can name both.
- **There is no file for an icon called `.icon`.** The nearest thing is the folder of an icon that moves, whose `meta` has the width, the height, the pictures in a second and how many there are.
- **Slides** (`hdgr`) are several pictures in one file, for a person to go through. The firmware shows them after an update.

## Held upright

Every picture of Momentum is made for the display held across. Ours turns, so an animation can have a folder `upright` in its own, with a `meta.txt` and pictures of up to 64 by 128 dots. For who draws them it is an animation like any other, with its own steps, its own speed and its own bubbles, whose places are those of the display held upright. Its name, its level and its weight are in the list already.

- **On the card all of them are in [one file](#all-pictures-in-one-file),** which `oxi theme pack` makes of the PNG pictures.
- **The other pictures stay needed.** They show when the display lies, and on every other firmware.
- **Another firmware does not mind.** It opens what the `meta.txt` of the animation names, and nothing else (**read** in Momentum). Its packer passes over a folder in an animation, so a pack made with it comes without these and still plays.
- **When they are missing, or one of them is wrong,** the pictures for the display held across show instead. Half of one fits. It is not made smaller, because that takes the thin lines and the small letters away. A [camera](../../crates/animations/src/camera.rs) looks at the half where something happens, and goes to the rest from time to time. The picture stands on the lower edge, its sky goes on up to the clock, dark by night, and what the dolphin says is in there, in lines that fit. With less motion the camera stays where it is.
- **When the person turns the display,** the same animation goes on with the other pictures from its first step, and leaves when it would have.

## All pictures in one file

`frames.bms` starts with the place of each of the 256 pictures that there can be, in four bytes, or 0 where there is none. What is there is a `.bm` as any other, one after the other. The size of all of them is in the `meta.txt` beside it. A card is slow with thousands of files, because each one is written, listed and found by its name, and takes at least one cluster, which is 32 KB on most cards. In one file, a picture is found by its place, and the file stays open while the animation plays.

- **The pictures for the display held upright are always like this,** in any theme, because no other firmware reads them.
- **Those for the display held across are like this in [our own theme](#the-one-that-is-ours) alone.** Momentum opens only a file for each picture, so `oxi theme pack` makes those, and a theme of a person works in both firmwares as before.
- **An animation that has `frames.bms` plays from it,** also when the other files are there. So the two forms of a theme can lie in the same folder, and each firmware takes its own.

## Prepared once, and kept in the flash

A pack has hundreds of files, and a start may read none of them. So its letters and icons go through two places:

1. **One file in the folder of the pack,** `.oxi.theme`. [`areas/look`](../../areas/look/src/prepare.rs) makes it when the person chooses the pack, with everything in it checked. [`prepared.rs`](../../crates/theme/src/prepared.rs) says how it lies there. It starts with a digest of the names, the sizes and the dates of all the files: with the same ones the pack is in use at once, and with others it is prepared again. It is written whole or not at all, so to stop halfway leaves the pack that was in use. Animations are not in it, only how many can play: they are read from their own files as they play.
2. **The 8 KB of the flash that are for a theme.** What a screen can use goes there, as letters and icons that are drawn from where they are. So they take no memory, and are there before a card is read and without one. [`worn.rs`](../../crates/theme/src/worn.rs) says how they lie there.

[`Wardrobe`](../../crates/theme/src/wardrobe.rs) decides what the screens have:

- **The name that the person chose is in the settings, and the flash only has what it looks like.** When the two do not agree, the screens have ours until the card with the chosen one is there. A card with other packs changes nothing.
- **A theme is tried on before it is chosen.** The settings get its name once the screens have it. Until its file was checked whole and the flash is ours to write, the one of before stays on the screens. With Back, a damaged file or a card that is pulled out, the one of before counts again. There is room for one theme only, so when the new one was already being written, the one of before comes from the card once more, and the screens have ours until then. A card on which that one was never prepared does not have it, and then it has to be chosen again.
- **Whole, or ours.** The first piece has the sum of all the others and is written last. So after a loss of power, and with a bit that changed, everything is ours, and the theme comes from the card again.
- **It writes only when the flash does not have the theme that was chosen,** which is after a choice, after another firmware took the pages, or after an update whose icons are others. An erase stops the processor for some 22 ms. So it waits until nothing goes on whose time counts, and starts again when that begins in the middle. A theme that comes back with a card also waits until no key was pressed for two seconds. One that the person just chose does not: they wait for it, and a key is held for longer than an erase.
- **A pack that has too many letters goes without some of its faces.** Those of the keys go first, then those of the battery, and the letters of lists last. Where there are none for the keys or the battery, those of lists stand in. The three of WatchDogs and its icons take 2.4 KB. Of the 889 fonts of U8g2 whose files are short enough, half take less than 0.4 KB, and the largest one 2.5.

[`theme-test`](../../scripts/theme-test/run.py) takes the power away while a theme is written, in the emulator. [`look-test`](../../scripts/look-test/run.py) chooses themes there with the keys, on the screens and with the drivers of the firmware. It stops that at any moment with Back and by pulling the card out, and looks at the animations of a pack, at the light, and at what is said when somebody else has the card or the flash.

## Read in pieces

Momentum keeps the whole pack in memory, and each picture of the animation that plays. The largest animation of its release takes 49 KB that way. We keep what the text file says, the bubble that shows, the letters, and one picture or two: at most 1 KB each. [`Playing`](../../crates/packs/src/playing.rs) says which picture comes next, so that it is read before it has to show.

A packed picture only repeats what came up to 256 bytes before, and that is still in the picture. So it needs no other memory, wherever the pieces are cut.

## Made on a computer

`oxi theme pack` turns a folder of PNG pictures and letters into a pack, and `oxi theme check` says what is wrong with one. An agent has the same two through MCP. All of it is in [`crates/themes`](../../crates/themes/src/lib.rs), and needs nothing else installed.

- **The same files as Momentum's packer, byte by byte,** from the folder that a maker of themes has today. Its answers are [recorded](../../tools/oracle/README.md), dots of grays included.
- **So what is transparent in a PNG takes the color that the file has under it,** which is most often black. An icon drawn on nothing comes out as a black box in both, and here that is said.
- **The check is that of the device.** The program runs the same code on a card that it makes up, and says the answer about the file that the person drew, not about the one that was packed.
- **What is too large is packed all the same,** because Momentum may show it, and the check says that this device will not.
- **What would never be used is named.** An animation that is not in `manifest.txt` is one, and is left out.
- **A folder that `oxi` did not make stays,** and so does one that was changed since, until the person says `--over`. A hidden file, `.oxi-packed`, has what was made. The old theme goes only when the new one is whole. The folder that is read is never written, whatever is asked.
- **The preview is the home screen of our own shell,** with the pictures of each animation, first held across and then upright. Letters and icons stand below it by themselves.

Where Momentum's packer goes wrong, ours does not follow:

- The pictures of an icon that moves go by their numbers, 2 before 10. There they go by letters.
- `frame_01.png` of an animation is its picture 1. There it is packed under a name that no device looks for.
- A PNG with grays of 16 bits keeps its grays. There nearly all of them become white.
- `.PNG` is a picture too.
- Everything that cannot be read is listed at once. There the first one ends it all.

## The one that is ours

`cargo bundle --files FILES` packs every theme of [`themes`](../../themes) into the package, beside `FILES`. There is one, `Oxi`, with [our own dolphin](../design/brand.md#the-dolphin-that-moves), and `cargo dolphin` draws it. It is in the list as any other, and it also plays by itself on a card that has no original animations. It never goes to `/ext/dolphin`, because those files belong to the other firmware, which reads them too.

**In the package its pictures are [together](#all-pictures-in-one-file),** so the list of the package has four files for each animation, and not one for each of its 150 pictures or so. Momentum still lists the theme, and shows its animation for an error when somebody chooses it (**read** in upstream, `animation_manager.c`). Whoever wants it there takes `oxiflipper-VERSION-theme.tgz` of [a release](update.md#a-release), or makes the same with `cargo oxi theme pack themes`.

## What is too large, or damaged

A pack comes from anywhere. What is wrong hides nothing else, and always has an answer:

| What | Limit | Beyond it |
| --- | --- | --- |
| Picture | 128 by 64, and 64 by 128 in `upright` | `TooLarge`: ours stays, or the other pictures of the animation, or the animation that says that something is wrong |
| Picture that ends early | | `CutShort`. Bytes after the last dot do not matter |
| Pictures of one animation, icon or file | numbers from 0 to 255 | an error |
| Steps of an animation, both parts | 255 | an error, and the animation does not play |
| Bubbles | 20 sets, of any number of bubbles | the first 20 count |
| Text of a bubble | 100 bytes in the file | that bubble is left out |
| Bubble with a wrong or a missing line | | that bubble is left out |
| Name of a pack | 64 bytes | it is not in the list. Momentum has 31, and lists a longer one that cannot be found when it is chosen |
| Name of an animation | 64 bytes | that entry is left out |
| Entry of the list with a wrong or a missing line | | that entry is left out |
| Any other number | 255, or 65,535 seconds | as large as it can be |
| Letters | 3,584 bytes for each file, 8 KB of the flash for all, and at least one letter as high as a row of ours | that file is left out. All of it is checked once, and no letter can be wrong after that |

Momentum wants the lines of both text files in one order, and drops the rest of the list at the first that is not. We take them in any order.

## Which animation plays

An animation may play when the level and the mood of the dolphin are in its range, or when the person asked for all of them. In Momentum two are inside the firmware and join every list: one for a battery that does not hold its charge, one for no card. Here the dolphin of the firmware tells both, as said below. The gauge says how much the battery still holds of what it held when it was new, and at 70% or less it is worn out. **Read** in upstream, `POWER_HEALTH_LOW_THRESHOLD`. Chance chooses among those, by weight, and the one that plays now only plays again when there is no other.

[`Tally`](../../crates/packs/src/choice.rs) goes through the list twice, adding up and then finding, so the list stays on the card. Each animation comes as often as in Momentum. For the same number of chance it is another one, because Momentum goes through its list from the end.

Before all of that comes what [the dolphin](../../areas/home/src/dolphin.rs) has to tell, in words of ours: that it can go up a level, that there is no card, that the card cannot be read, that the files of this version are not on it, that a new card works, and that the battery is worn out. A new level stays for as long as it is there to take. What is wrong is said again at each key, and after twelve seconds the dolphin rests, and then sleeps. The battery is said once after each start. With files missing, OK opens their repair. OK is also the way to the menu, so after any key it is silent about them until a card goes in again. That a card works goes by itself. In Momentum each one stays until a short press of Right. Here none has to be sent away, so the arrows open what the person chose for them, except that Right goes up a level when there is one to go up. A paired program reads what is in the bubble. The words of an animation come and go by themselves, so they do not make another screen for it.

A person chooses how long an animation stays: as its file says, for ever, or any time up to a day.

What a person would notice next to Momentum:

- The active part starts as the key is pressed. Momentum waits for two steps, which takes a second in an animation with two pictures a second.
- After an app closes, an animation goes on where it stood. Momentum starts it again, with its active part.
- When no animation has a weight they all count the same. Momentum divides by zero there, which on this chip always gives the first of its list that does not play (**read** in its program and the manual of the core).

## On a dark display

A person who has a [dark display](../design/interface.md#the-dark-display) sees all pictures turned over, and a night becomes a day with black stars. So a line of ours can say that pictures stay as they were drawn:

- **`Dark: keep` in the `meta.txt` of an animation,** anywhere before its bubbles, is for that one.
- **`Dark: night`** keeps only those of its pictures that are mostly dark. It is for one that begins by day and goes into the night, so that nothing on the display is suddenly bright.
- **The same line in `manifest.txt`,** before the first `Name`, is for all animations of the theme that say nothing themselves.

Momentum reads past a line that it does not know (**read** in its code), so a theme with it works there as before. The letters and the icons of a theme are always turned over with the screen that they are on.

## What a pack replaces

What of Momentum has a place here, and what does not. The names are in [`pieces.rs`](../../crates/packs/src/pieces.rs).

| In the pack | Here |
| --- | --- |
| `Fonts/Primary` | the bold letters |
| `Fonts/Secondary` | the regular letters |
| `Fonts/BigNumbers` | the numerals |
| `Fonts/Keyboard`, `Fonts/BatteryPercent` | the letters on the keys of the keyboard, and the number of the battery. Without them, `Secondary` is there too |
| 17 icons of up to 10 by 10 dots | 14 of our 58 icons |
| the other 255 icons, and the 15 that move | nothing |
| `Anims` | the animations of the home screen |

- **Our other 43 icons have none in Momentum,** such as Gate, Car, Pencil and Trash. With a pack of Momentum they stay ours, next to those that changed. A pack made for us has them in `Icons/Oxi`, by the names in `pieces.rs`: `Icons/Oxi/Gate.bmx`. Any of our icons can be there, and wins over the one of Momentum for the same thing.
- **Ours are 9 by 9 dots, and most of Momentum's lists have 10 by 10.** Of a larger one stays the part with the most dark dots, and a smaller one is in the middle.
- **Most of Momentum's icons are pictures for one screen of its own,** such as the 96 for its infrared panels, the pictures next to a question and the 14 dot icons of its main menu. Our screens are laid out in another way, so these have nowhere to go today. A main menu, a passport or a lock that has a place for a picture of a pack needs one more kind of place in `pieces.rs`, which only knows our small `Icon`s.
- **The letters stand on the same row as ours.** Those of a pack can be higher than a row of ours. One that is does not count, and what is written with it is in ours. What decides that for a whole text is in [Interface](../design/interface.md#themes).
- **A bubble has no size in the file.** It is as wide as its text in the letters that are in use, and its place is that of its corner.
