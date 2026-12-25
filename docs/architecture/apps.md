# External apps

Momentum ships 234 external apps, and all of them are written again here, on a platform of our own. The [sandbox](sandbox.md) that runs them is there, on trial. The screen that lists them, and what opens one from the card, are not. This page is about writing one: a crate that runs on a computer, and that the sandbox runs as it is.

## The shape

**An app is a value.** It implements [`App`](../../crates/kit/src/app.rs): keys, time, random numbers and files go in, and a `View` comes out. It has no loop, waits for nothing and starts nothing. So a test plays a whole game in a millisecond, and the same game every time.

| Where | What |
| --- | --- |
| `apps/<name>` | One crate per app: its screens, its words, its files, its rules |
| [`crates/kit`](../../crates/kit/src/lib.rs) | All that an app may use, besides the design system and the text format of the files |
| [`crates/stage`](../../crates/stage/src/lib.rs) | Runs an app in the real shell, with a card in memory and a clock that a test moves. It is in the place of the sandbox |
| [`crates/apps`](../../crates/apps/src/lib.rs) | The list of all apps, for whatever goes through them |
| [`firmware/apps`](../../firmware/apps/src/lib.rs) | Makes a program of each, for its package |

**An app depends on `kit`, `design`, `files`, and libraries that need no hardware either.** Never on `ui`, `firmware`, `storage`, `stage` or another app. What two apps need is a library of its own, as [`crates/qr`](../../crates/qr/src/lib.rs) is, or a crate in `protocols`. It is `no_std`, has no heap and no `unsafe`, and `cargo device-lint` goes through it with the others.

**What an app needs from outside is asked for as a value.** The keyboard, the list of files and the search for a free name are the firmware's: an app returns `Change::Ask` and hears the answer. So they are the same everywhere, take no room in each app, and a permission can go the same way. A new kind of app, one that reads a card or a pin, brings one more thing to ask for, and the apps that are there do not change. Nothing of that kind is here yet, and it comes with the first app that needs it. Such an app says so in `App::RIGHTS`, and the person reads that before it opens.

**The firmware has the last word on the keys.** A held Back never reaches an app. A short one is `App::back`, in which the app goes one step back or says that there is none, and then it closes. While something is sent, typed or written, Back stops that first. An app that does not answer is closed by the next Back. It saves in `leave`, or as it happens, and not on the way back, because it may not get that far.

**[Interface](../design/interface.md#what-belongs-to-the-firmware) does not know this yet.** It says that Back never reaches a mod, and what protects the passcode builds on that: on a false lock, Back leaves. An app that takes the short Back could draw such a lock and go on. So before an app opens from the list, the real lock needs a sign that an app cannot give, such as a held Back.

## Two kinds of screens

**A tool gives lists, messages, questions and pages.** They turn, speak and answer keys as every other screen does, and the app only says what is in them. Whoever writes one never handles portrait.

**A screen has at most 48 facts, 8 answers and 16 tabs,** and a little less than 4 KB for all of its words. One with more ends the app as it says it, with "its screen is too much" for the place.

**A game gives a `Content::Drawing`.** Then the canvas is all its own, and so is the work: it looks at the size and draws well in both ways to hold the device. In a package it crosses as the dots of one moment, so what moves in it by itself stands still until the app is called again: such an app says when with `App::wakes`. The shell knows nothing of what is there, so OK does what the app says and the picture has no mark for it. Its title is all that an agent can read of it, so it says what counts, such as the lines so far. What is around the game, from the pause to the end, is lists again.

**A game asks for its keys with `App::is_playing`.** Everywhere else OK counts as it comes up, because it can also be held, and nobody hears that an arrow came up: too late for a game. While `is_playing` is true, each key but Back is a `Press` as it goes down, a `Repeat` while it stays there and a `Release` as it comes up, and two of them can be down at once. It is true while the game runs, and false in its pause and at its end, where the lists want the keys as usual. Back stays `App::back`. `stage` does this for the tests. **The shell of the firmware does not yet,** and has to before it opens an app.

**A game says when it goes on, with `App::wakes`,** and is not called before that. Time is a number in `With::now`, from a clock that goes round. When something covers the screen, `App::pause` says so, and a game does not go on by itself.

## Words

They are in one constant of the app, `Both<Words>`: a struct with a field for each sentence, once in English and once in Portuguese. A sentence that is missing in one of them does not compile. `ABOUT` has the name and the purpose the same way, for the list of apps. What every app says alike, such as that there is no card, comes from `kit`.

## Files

**They are those of Momentum's app,** in the same folder and with the same names, so a person can go back and forth. What an app reads there it reads here, also from older versions. What is new, such as the best of a game, goes in a file that Momentum's app never looks at. A setting that Momentum's app would not know never goes into a file of its own.

**A file is its whole path.** The list of files goes into the folders of the app's folder, as Momentum's does. So `Answer::File` is `shop/Book.txt`, and there may be another `Book.txt` outside. What acts on a file keeps the path as it came. The name without folder and ending is only for the person, and `file_named` puts a new one in the same folder.

**Nobody loses a file.** A save says whether it may take the place of something: `Over::Nothing` or `Over::Itself`. When it cannot be written whole, the one from before is still there. An app sees its own folder, and the one file that the person opened with it.

## How we know that it works

- **Against Momentum, not against us.** What an app works out, from a code to a move, is compared with what Momentum's own source gives, recorded in `crates/golden/recorded/apps`. [`tools/codes`](../../tools/codes/record.py) does it for the first apps: it compiles the part of the source that has the rules, without the firmware, and asks it. Where a program that others use can read the result, it does that as well.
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
