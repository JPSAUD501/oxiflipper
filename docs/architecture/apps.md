# External apps

Momentum ships 234 external apps, and all of them are written again here, on a platform of our own. The [sandbox](sandbox.md) that runs them is there, on trial. The screen that lists them, and what opens one from the card, are not. This page is about writing one: a crate that runs on a computer, and that the sandbox runs as it is.

## The shape

**An app is a value.** It implements [`App`](../../crates/kit/src/app.rs): keys, time, random numbers and files go in, and a `View`, sound and light come out. It has no loop, waits for nothing and starts nothing. So a test plays a whole game in a millisecond, and the same game every time.

| Where | What |
| --- | --- |
| `apps/<name>` | One crate per app: its screens, its words, its files, its rules |
| [`crates/kit`](../../crates/kit/src/lib.rs) | All that an app may use, besides the design system and the text format of the files |
| [`crates/stage`](../../crates/stage/src/lib.rs) | Runs an app in the real shell, with a card in memory, a speaker, a light and a computer that write down what they are given, and a clock that a test moves. It is in the place of the sandbox |
| [`crates/apps`](../../crates/apps/src/lib.rs) | The list of all apps, for whatever goes through them |
| [`firmware/apps`](../../firmware/apps/src/bin) | Makes a program of each with [`firmware/program`](../../firmware/program/src/lib.rs), for its package |

**An app depends on `kit`, `design`, `files`, and libraries that need no hardware either.** Never on `ui`, `firmware`, `storage`, `stage` or another app. What two apps need is a library of its own, or a crate in `protocols`. [`crates/qr`](../../crates/qr/src/lib.rs) and [`crates/cards`](../../crates/cards/src/lib.rs) are such libraries, and so are [`crates/arcade`](../../crates/arcade/src/lib.rs), with the pause, the end, the best and the fingers on Left and Right of our small games, [`crates/sketch`](../../crates/sketch/src/lib.rs), with the pencil and the pictures of our apps to draw with, [`crates/scenery`](../../crates/scenery/src/lib.rs), with the options of our apps to watch, [`crates/tunes`](../../crates/tunes/src/lib.rs), which reads songs, [`crates/viewer`](../../crates/viewer/src/lib.rs), which goes through a file of any size, and [`crates/timepiece`](../../crates/timepiece/src/lib.rs), with the large digits, the time that goes by and the alarm of what counts time. An app is `no_std`, has no heap and no `unsafe`, and `cargo device-lint` goes through it with the others.

**What an app needs from outside is asked for as a value.** The keyboards for text and for hex, the number that is set digit by digit, the list of files and the search for a free name are the firmware's: an app returns `Change::Ask` and hears the answer. So they are the same everywhere and take no room in each app. A person who typed an answer never hears that it is wrong afterwards: how many bytes, and from which number to which, is a part of the question. To type on a computer is such a question too. A new kind of app, one that reads a card or a pin, brings one more thing to ask for, and the apps that are there do not change. It comes with the first app that needs it. Such an app says so in `App::RIGHTS`, and the person reads that before it opens.

**A text is asked for as what it is.** `Ask::Text` is a name or a sentence, and loses the spaces that nobody sees. `Ask::Exact` keeps them all, for a text that goes into something else, and makes visible those that nobody would see. `Ask::Secret` is a password: nobody reads it on the display, and the firmware wipes its copy as soon as the app has heard it. What the app keeps of it is the app's to wipe. A number may have a sign, and goes as far as an `i32`.

**The firmware has the last word on the keys.** A held Back never reaches an app. A short one is `App::back`, in which the app goes one step back or says that there is none, and then it closes. While something is sent, typed or written, Back stops that first, and the app only hears that it was stopped. An app that does not answer is closed by the next Back. It saves in `leave`, or as it happens, and not on the way back, because it may not get that far.

## Two kinds of screens

**A tool gives lists, messages, questions and pages.** They turn, speak and answer keys as every other screen does, and the app only says what is in them. Whoever writes one never handles portrait.

**A screen has at most 48 facts, 8 answers and 16 tabs,** and a little less than 4 KB for all of its words. One with more ends the app as it says it, with "its screen is too much" for the place.

**A game gives a `Content::Drawing`.** Then the canvas is all its own, and so is the work: it looks at the size and draws well in both ways to hold the device. In a package it crosses as the dots of one moment, so what moves in it by itself stands still until the app is called again: such an app says when with `App::wakes`. The shell knows nothing of what is there, so OK does what the app says and the picture has no mark for it. Its title is all that an agent can read of it, so it says what counts, such as the lines so far. What is around the game, from the pause to the end, is lists again.

**A game asks for its keys with `App::is_playing`.** Everywhere else OK counts as it comes up, because it can also be held, and nobody hears that an arrow came up: too late for a game. While `is_playing` is true, each key but Back is a `Press` as it goes down, a `Repeat` while it stays there and a `Release` as it comes up, and two of them can be down at once. It is true while the game runs, and false in its pause and at its end, where the lists want the keys as usual. Back stays `App::back`. `stage` does this for the tests. **The shell of the firmware does not yet,** and has to before it opens an app.

**A game says when it goes on, with `App::wakes`,** and is not called before that. Time is a number in `With::now`, from a clock that goes round. When something covers the screen, `App::pause` says so, and a game does not go on by itself.

## Time

**An app never waits.** It says when it wants to be called, with `App::wakes`, and is called then or a little later. `With::now` counts milliseconds and never jumps. `With::clock` is the time of day, with the way in which this person writes it, and it jumps when somebody sets it: `App::clock_set` says so. An app that shows the time wakes at the next minute with `Clock::until_next(60)`.

**The device has no time zone.** Its clock has what the person reads on the wall, and so do the files of Momentum's apps. An app that needs UTC, as a TOTP does, asks for the distance and keeps it in its own settings, as Momentum's does.

**Work that takes minutes is done in pieces.** While there is more to do, `wakes` gives a time that is over, and the app is called again after the 10 ms that the keys and the display get. A piece takes about 30 ms, or one call of the card. Each one returns `Change::Progress`, and a `Message` or a `Journey` shows how far it is. Back comes between two pieces, and the app stops there.

## When something else is on the screen

The panel and the lock cover an app at any time, and its own questions do when it asks. What the app sees is the same in the three cases, and `stage` does what the platform will:

| | While it is covered |
| --- | --- |
| `App::wake` | Comes as ever, so a timer rings and long work is done |
| `Change::Says` | Gets to the person at once, under a question and behind the lock. Under the panel they hear it as they close it, because the shell is quiet there. Of several only what matters most is said, so a timer is not lost under a "done" |
| `Change::Ask` | Is there when the person is back. A second question takes the place of the first, and only the last is answered |
| Any other change | Nobody sees it. The app shows itself as it is by then |
| `Sound` | Stops, and takes nothing. It does not come back by itself |
| `Device::light` and `Device::backlight` | Give way to the firmware, and come back by themselves. A charge that was held back goes on meanwhile |
| `Device::blink` and `Device::vibrate` | Stop, and do nothing. They do not come back |
| `Ask::Type` | Stops, and the app hears how far it got. It does not go on by itself |
| `App::pause` | Comes once or more for the panel and the lock, and not for the app's own question |
| `App::clock_set` | Comes as ever |

The light that goes off covers nothing. Nothing says that the person is back, because no app needed it so far: a game waits for a key, and what beats, such as a metronome, plays its next beat when it wakes.

**The shell of the firmware lacks three things for this.** It has no way to say that it no longer covers an app: `stage` finds out because it draws again. It locks by itself after a time without a key, also over an app that works or keeps the light on, and Momentum does not lock while an app is open. And nobody hears the clock being set.

## Sound

**There is one speaker, and it gives one tone or one stream.** `Sound::play` takes notes, which go on by themselves for as long as they say. So a tune is right to the millisecond, whatever the app draws meanwhile, and an app with a long song adds notes a while before the last ones end. `Sound::stream` is for samples: from then on the platform asks for the next 512 with `App::samples`.

**The person says how loud, and an app never asks.** With the sound off everything takes the same time in silence. An app has its own volume below that of the person, and a switch of its own only where Momentum's has one.

**A moment has one sound.** `Change::Says` brings the sound of its signal with it. So where an app plays notes of its own for a moment, such as the end of a game, it returns `Change::Felt`, or whatever else is true of the screen, and not `Says`.

What the speaker can do, and what that asks of whoever writes its driver:

- **Read,** in Momentum's `furi_hal_speaker.c`: a tone is TIM16 on its pin, and how wide the pulses are is how loud it is, up to half of the time. The volume is cubed first, so that its steps are even to the ear, and ours are the same numbers. Its timer counts at 128 kHz, which makes high notes wrong: 4186 Hz, the highest C of a piano, comes out as 4267 Hz. The timer can count at 64 MHz, and nothing here needs it slower than the lowest note asks for.
- **Read,** in the players that Momentum ships: a stream is pulses faster than anybody hears, each as wide as its sample. WAV Player does it with 8 bits, at the rate of the file, and Flizzer Tracker with 10 bits at 44,100 samples in a second.
- **Assumed:** TIM16 alone can do both, with its repetition counter for the rates where the pulses themselves would be heard, such as 8,000 in a second, and DMA1 2, which [nobody has](hardware.md). At 44,100 that leaves 1451 steps, a little more than 10 bits. Nobody has heard it on a device.
- **Four pieces wait at most,** 2048 samples. At 44,100 that is 46 ms, which is how late an app may be. Later than that is silence for as long as it takes, and then the stream goes on.

## Light, vibration and the battery

**There are two kinds of things that an app does with the device.** What it sets, the steady light and how bright the display is, is a state that the platform keeps: it is there while the app's own screen is, so an app sets it once and forgets it. What it does once, a blink and a vibration, is only for that moment. When the app closes, or is stopped, the platform gives everything back, so no app can leave the device dark, or without its charge.

**The person says how bright, and whether anything vibrates.** The colors of an app are parts of the brightness that the person chose, its backlight is in percent of theirs, and in silence nothing vibrates. An app does not ask about any of it.

**Only a light may hold the charge back.** An app that needs the dark, or measures with a pin, sets a light that says so, black if it has to be. `With::battery` has how full the battery is and whether it charges, and no percent when the chip that counts it does not answer.

**There are two kinds of random numbers.** `With::random` is for games: the same start gives the same game, which is what a test wants. `Device::random_bytes` is for keys and passwords, comes from the chip, and can fail, and then the app makes no key and says so. `stage` gives it what the test says.

**The dolphin hears of a deed, and decides what it is worth.** `Device::did` takes one from a closed list, once the thing is done. An app does not say that it was opened, because the platform knows.

## Typing on a computer

**The firmware types, and the app gives the text in pieces.** `Ask::Type` opens a screen of the firmware that waits for the cable or for Bluetooth, and then says how far it is. `App::strokes` gives up to 32 strokes at a time: a letter, a key with others held, a media key, or a rest. So a whole source file goes out without being in memory at once. A letter goes through the layout that the person chose for their computer, as in BadUSB, and one that the layout does not have is left out and counted, so the app can say it.

**It takes two yeses.** One is `Right::Keyboard`. The other is the key: it has to be one whose action `sends` on the picture, so that the person read that it types. From a timer, an answer or any other key nothing goes out, and the app hears `End::NotAllowed`.

**It ends with Back, the panel, the lock, or the computer that goes away,** and never goes on by itself. The app hears how many strokes are behind it. Nothing is typed from the moment on that Back is down. When no computer comes in two minutes it ends too, so that nothing is typed into whatever is plugged in an hour later.

A remote, whose keys stay down for as long as the person's do, and a mouse are not here yet.

## Words

They are in one constant of the app, `Both<Words>`: a struct with a field for each sentence, once in English and once in Portuguese. A sentence that is missing in one of them does not compile. `ABOUT` has the name and the purpose the same way, for the list of apps. What every app says alike, such as that there is no card, comes from `kit`.

## Files

**They are those of Momentum's app,** in the same folder and with the same names, so a person can go back and forth. What an app reads there it reads here, also from older versions. What is new, such as the best of a game, goes in a file that Momentum's app never looks at. A setting that Momentum's app would not know never goes into a file of its own.

**A file is its whole path.** The list of files goes into the folders of the app's folder, as Momentum's does. So `Answer::File` is `shop/Book.txt`, and there may be another `Book.txt` outside. A path has at most 256 bytes. The card can have longer ones, and the list says how many it does not show for that reason. What acts on a file keeps the path as it came. The name without folder and ending is only for the person, and `file_named` puts a new one in the same folder.

**Several files are one question.** `Ask::Several` lets the person tick up to 32 of them, in any folder, and the app hears of each by itself, in the order in which they were chosen, and may read it meanwhile. So no app needs room for all of their paths.

**What an older version left elsewhere is taken over once.** `About::old_folder` is for a whole folder, and `App::OLD_FILE` for one file, such as `apps/Games/game15.save`. The platform moves it before the app opens, and only when the app does not have the new one. When that goes wrong the app opens as a new one, and the old file is still there for the next time.

**Nobody loses a file.** A save says whether it may take the place of something: `Over::Nothing` or `Over::Itself`. When it cannot be written whole, the one from before is still there, also when the card goes away in the middle. What is too large to be written at once has three more calls, and `Files` says for each what is there after the card went away: `add` to the end, as a log does, `write` over a part, as a hex editor does, and `replace`, which puts a file that was made piece by piece in the place of another. Only `write` can leave a file half new and half old, and it says where the one ends and the other begins. Whoever converts a file makes a new one with `add`, and gives it the name at the end.

**An app has its own folder, and asks the person for the rest.** A name that starts with `/ext` is anywhere on the card. `Ask::Browse` is the list of the firmware for all of it, or for one folder such as `/ext/subghz`, with one ending or a few, and what the person chooses there may be read without any right, because they chose it. To look around by itself an app has `Right::AllFiles` in `App::RIGHTS`, and `Right::Write` to change what is not its own, or to put a file in the folder of another area. The person can say no to either, so `Trouble::NotAllowed` has its sentence as every other trouble. A converter that writes to `/ext/lfrfid` asks for the name with `Ask::Name` and that folder, so nothing there is lost to a name that was taken.

## How we know that it works

- **Against Momentum, not against us.** What an app works out, from a code to a move, is compared with what Momentum's own source gives, recorded in `crates/golden/recorded/apps`. [`tools/codes`](../../tools/codes) has a program for each group of apps: it compiles the part of the source that has the rules, without the firmware, and asks it. [`tools/codes/arcade`](../../tools/codes/arcade/record.py) plays the whole app of a game, over stand-ins for the firmware. An app without a license is run whole and from outside, by [`apps.py`](../../tools/codes/apps.py), which presses its keys and reads what it draws, so nothing of its source is here. Where a program that others use can read the result, it does that as well.
- **Files and keys through `Stage`,** which presses keys as a person does. It is for what can be lost: a name that is taken, a full card, a card pulled out.
- **Pictures of every screen.** `App::SCENES` says how to get to each, and `cargo screens` draws them in both languages and both ways to hold the device in [`docs/screens/apps`](../screens/apps). It refuses words that do not fit. The scenes are of an app when it is empty, too full and gone wrong, too.

## Whose work it is

`About::origin` says how the app came to be, and there are two ways:

- **`Origin::Follows`:** Momentum's app has a license that goes with GPL 3.0, and ours follows its source closely. Its authors keep their notice: `NOTICE` beside `Cargo.toml` has who they are, and the whole text when the license asks for it. It is a part of the app, so it goes wherever the app goes.
- **`Origin::Behavior`:** the authors gave no license, so nobody may copy from it. Whoever writes ours does not open the source. They work from the README, the pictures, the lines of [the ledger](../product/parity/README.md) and the files that the app writes.

**An app from behavior begins with a record, by somebody who does not write it.** A README leaves things out: that of Counter does not say that OK counts too, nor how far it goes, and both were missing in ours. So before the first line of ours, somebody reads the source and writes lines in the ledger: on each screen what every key does, short and held, the limits and the first values, what is heard, felt and lit, and what is saved. They are facts in their own words, and no code. What the lines do not say is asked, and not guessed.

A picture, a font, a sound or a list of words has a license of its own. One that is not clear is made again.

## A new one

Begin with a copy of [`apps/counter`](../../apps/counter/src/lib.rs), which is the least there is. [`apps/tetris`](../../apps/tetris/src/lib.rs) is a game, [`apps/barcode`](../../apps/barcode/src/lib.rs) a tool with an editor and files, and [`apps/qrcode`](../../apps/qrcode/src/lib.rs) one that leans on a library. Then it takes two lines in `crates/apps`, and the pictures, the lint for the chip and the tests find it. A file in `firmware/apps/src/bin` makes its package. It says how much stack the app gets, and too little ends the app the first time that it goes that deep. So open its deepest screen in a package, as [`app_test`](../../firmware/examples/app_test.rs) does.

## One of your own

An app needs no place in this repository, and no copy of it:

```sh
oxi app new "Lap timer"     # makes the folder lap_timer
cd lap_timer
cargo test                  # its keys, on the computer
cargo run                   # draws its screens again, in the folder pictures
oxi app run                 # builds it, puts it on the Flipper and opens it
```

**What `oxi app new` makes is [`tools/starter`](../../tools/starter),** which is built and tested here with the rest: a manifest, one screen, its test and its pictures. It has another name and nothing else changes, so what somebody begins with always compiles.

**It takes our crates from git, at one revision.** `Cargo.toml` names it, so the same source gives the same app next year. A newer Oxiflipper opens it all the same, as long as [the calls](sandbox.md#the-calls) are of the same version. To go to a newer revision is to change that name in `Cargo.toml`. `--crates FOLDER` takes them from a copy of this repository instead, for whoever changes both.

**`oxi app build` makes the `.oxi` file,** and says how much memory the app takes. It is what others get. `oxi app put FILE` copies one to the card and `oxi app run FILE` also opens it, with `--with` for a file on the card. The new version comes beside the old one and takes its place when it is whole. An app that is open is closed first.

**An app that a program opened closes when that program leaves,** so `oxi app run` stays until the app closes, and says how it ended. Meanwhile the cable is taken.

The firmware does not open an app that way yet. The simulated Flipper does everything but run it: `oxi simulate --planned`.

## If you know Momentum's examples

Each of them shows one thing that an app there has to know. Most of that is not needed here, or is somewhere else:

| Example there | Here |
| --- | --- |
| `example_apps_assets`: files inside of the app, unpacked at the first start | A file that comes with an app is a part of its code: `include_str!` for a list of words, as [`apps/flipbip`](../../apps/flipbip/src/phrase.rs) has, and `include_bytes!` for anything else. Nothing is unpacked, so nothing takes room twice, is out of date or has a checksum beside it |
| `example_apps_data`: files of its own | [Files](#files). A name without a folder is in the app's own, as `/data` is there |
| `example_images`: a picture | `drawing!`, whose dots are written in the source, as in [`apps/4inrow`](../../apps/4inrow/src/draw.rs). No program turns a PNG into code |
| `example_custom_font`: letters of its own | A drawing for each letter, as the [large digits](../../crates/timepiece/src/lib.rs) of our clocks. An app takes no file of u8g2 |
| `example_view_dispatcher`, `example_view_holder`: pages, and the way between them | A field of the app says which screen it is on. `App::show` gives that one, and `App::back` goes back. An action that does nothing is not shown |
| `example_number_input` | `Ask::Number`, with its limits and a sign. One outside of them is no answer, so an app has nothing to check |
| `example_date_time_input` | Not there yet: no app asks for a date. The clock comes with `With::clock`, and writes the time in 12 or 24 hours as the person chose |
| `example_event_loop_*`: threads, locks, queues, streams, flags and timers | None of them. One app is one value, called for one thing at a time. A timer is `App::wakes`, and work that takes long goes [in pieces](#time) |
| `example_plugins`, `example_plugins_advanced`: parts that are loaded from the card, a list of functions for them, and the checks of whose they are | [Libraries](#the-shape) that are built into each app that uses them. So a part is always there, and always the right one |
| `example_adc`, `example_thermo`, `example_ble_beacon` | Not there yet: [no request of an app](sandbox.md#what-an-app-may-do) reaches a pin or a radio so far |
| `cli_hello_world`: a command of its own | An app has none. An area of the firmware does, and [`crates/console`](../../crates/console/src/lib.rs) begins with a whole one. A command that wants more to be typed reads it itself, so there is no second prompt |

Our own programs for the chip alone, the ones that Momentum calls debug apps, are the [examples of the firmware](../../firmware/examples). None is in what a person installs.
