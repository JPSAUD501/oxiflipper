# External apps

Momentum ships 234 external apps, and all of them are written again here, on a platform of our own. The [sandbox](sandbox.md) that runs them and opens them from the card is there, on trial. So is [the screen that lists them](../../areas/mods/src/lib.rs), and the firmware that people get does not start it yet. This page is about writing one: a crate that runs on a computer, and that the sandbox runs as it is.

## The shape

**An app is a value.** It implements [`App`](../../crates/kit/src/app.rs): keys, time, random numbers and files go in, and a `View`, sound and light come out. It has no loop, waits for nothing and starts nothing. So a test plays a whole game in a millisecond, and the same game every time.

| Where | What |
| --- | --- |
| `apps/<name>` | One crate per app: its screens, its words, its files, its rules |
| [`crates/kit`](../../crates/kit/src/lib.rs) | All that an app may use, besides the design system and the text format of the files |
| [`crates/stage`](../../crates/stage/src/lib.rs) | Runs an app in the real shell, with a card in memory, a speaker, a light, a computer and radios that write down what they are given, and a clock that a test moves. It is in the place of the sandbox |
| [`crates/apps`](../../crates/apps/src/lib.rs) | The list of all apps, for whatever goes through them |
| [`firmware/apps`](../../firmware/apps/src/lib.rs) | Makes a program of each with [`firmware/program`](../../firmware/program/src/lib.rs), for its package |

**An app depends on `kit`, `design`, `files`, and libraries that need no hardware either.** Never on `ui`, `firmware`, `storage`, `stage` or another app. What two apps need is a library of its own, or a crate in `protocols`. [`crates/qr`](../../crates/qr/src/lib.rs) and [`crates/cards`](../../crates/cards/src/lib.rs) are such libraries, and so are [`crates/arcade`](../../crates/arcade/src/lib.rs), with the pause, the best, the fingers on the arrows and the tilt of our small games, [`crates/sketch`](../../crates/sketch/src/lib.rs), with the pencil and the pictures of our apps to draw with, [`crates/scenery`](../../crates/scenery/src/lib.rs), with the options of our apps to watch, [`crates/tunes`](../../crates/tunes/src/lib.rs), which reads songs, [`crates/voice`](../../crates/voice/src/lib.rs), which reads a text aloud, [`crates/player`](../../crates/player/src/lib.rs), with what our players of sound and of video share, [`crates/viewer`](../../crates/viewer/src/lib.rs), which goes through a file of any size, [`crates/archive`](../../crates/archive/src/lib.rs), which reads and makes what is packed, [`crates/hash`](../../crates/hash/src/lib.rs), with the sums of a file, [`crates/tones`](../../crates/tones/src/lib.rs), with a pure tone and the names of notes, and [`crates/timepiece`](../../crates/timepiece/src/lib.rs), with the large digits, the time that goes by and the alarm of what counts time. What sensors, tires and pagers say is in [`protocols/weather`](../../protocols/weather/src/lib.rs) and [`protocols/pocsag`](../../protocols/pocsag/src/lib.rs): an app gives them the pulses of `News`, gets numbers, and writes those in the units of `With::units`. An app is `no_std`, has no heap and no `unsafe`, and `cargo device-lint` goes through it with the others.

**What an app needs from outside is asked for as a value.** The keyboards for text and for hex, the number, the day and the time that are set digit by digit, the list of files and the search for a free name are the firmware's: an app returns `Change::Ask` and hears the answer. So they are the same everywhere and take no room in each app. How many bytes, and from which number to which, is a part of the question, so an answer that is wrong cannot be given. What a question cannot say, such as that a key has only some letters, the app looks at as it hears the answer: `Change::Refused` puts the question back with what was typed and the reason, until it is right or the person goes back. So nobody types a long key twice, and the shortest text that will do is such a reason too. To type on a computer is such a question too. What goes on while the app has its own screens, such as a radio or a pin, is [another thing](#radios-cards-pins-and-cables). Such an app says so in `App::RIGHTS`, and the person reads that before it opens.

**A text is asked for as what it is.** `Ask::Text` is a name or a sentence, and loses the spaces that nobody sees. `Ask::Exact` keeps them all, for a text that goes into something else, and makes visible those that nobody would see. `Ask::Secret` is a password: nobody reads it on the display, and the firmware wipes its copy as soon as the app has heard it. What the app keeps of it is the app's to wipe. `Ask::Optional` can be saved empty, as the phone of a contact. A number may have a sign, and goes as far as an `i32`.

**The firmware has the last word on the keys.** A held Back never reaches an app. A short one is `App::back`, in which the app goes one step back or says that there is none, and then it closes. While something is sent, typed or written, Back stops that first, and the app only hears that it was stopped. What the device is for something else, a pin that it drives or a serial port, goes on after Back. An app that does not answer it for half a second is closed by the next one. It saves in `leave`, or as it happens, and not on the way back, because it may not get that far.

**What is too large for the state goes in `With::room`,** as many bytes as `App::ROOM` says. To unpack an archive of anybody takes the last 32 KB of what came out, `archive::WINDOW`, and a value of that size would go over the stack each time that it is made. The room is zeros when the app opens, and none of it is in its package. What fills a large state is done in `App::opened`, when the state is already in its place: what `open` changes in it is in memory twice for that moment.

**An app has no modules of its own.** Momentum's apps load plugins for two reasons. Some are data in the shape of code, such as the parsers of a transit card, and here those are plain Rust, or [files that come with the app](#files). Others are there because the whole does not fit in the memory at once, and here that is two apps, of which one [opens the other](#the-end-of-an-app-and-the-next-one). So a package is one program, and one hash covers all that runs. The [modules](modules.md) are the firmware's.

**What an app does not get,** because no app needs it, or because it belongs to the person or to the firmware: to unlock the device or change a setting, the registers of the chip and the debug port, the keys that come with the device, an app beside it that goes on running, and to know or say what else may open. One app is open at a time, and it knows its own name.

## Two kinds of screens

**A tool gives lists, messages, questions and pages.** They turn, speak and answer keys as every other screen does, and the app only says what is in them. Whoever writes one never handles portrait.

**A screen has at most 48 facts, 8 answers and 16 tabs,** and a little less than 4 KB for all of its words. One with more ends the app as it says it, with "its screen is too much" for the place.

**A game gives a `Content::Drawing`.** Then the canvas is all its own, and so is the work: it looks at the size and draws well in both ways to hold the device. Upright that is a field, a camera or a layout made for 64 by 128, and not the landscape one made small. Where the field is another one its rules may be too, and those of landscape stay as they were recorded from Momentum. In a package it crosses as the dots of one moment, so what moves in it by itself stands still until the app is called again: such an app says when with `App::wakes`. The picture of a `Message` and of a row crosses as an `Animation` with all of its drawings, and moves without the app. The shell knows nothing of what is there, so OK does what the app says and the picture has no mark for it. Its title is all that an agent can read of it, so it says what counts, such as the lines so far. What is around the game, from the pause to the end, is lists again.

**A game asks for its keys with `App::is_playing`.** Everywhere else OK counts as it comes up, because it can also be held, and nobody hears that an arrow came up: too late for a game. While `is_playing` is true, each key but Back is a `Press` as it goes down, a `Repeat` while it stays there and a `Release` as it comes up, and two of them can be down at once. It is true while the game runs, and false in its pause and at its end, where the lists want the keys as usual. Back stays `App::back`. `stage` does this for the tests, and [`Game`](../../crates/sandbox/src/beside.rs) in the firmware.

**A game says when it goes on, with `App::wakes`,** and is not called before that. Time is a number in `With::now`, from a clock that goes round. When something covers the screen, `App::pause` says so, and a game does not go on by itself.

**There is one app, and it has one screen.** What Momentum's apps do with layers, piles of views and areas that show or hide, an app does with what it gives to `App::show`: a `Content::Loading` or a `Message` in the place of the list while it waits. What lies over what, the bar with the time and the home screen are the firmware's. An app never gets a picture of what else was on the display, which may be a message or a passcode, and a computer sees the display through its own link.

**The person says how the device is held, and an app never turns the display.** `With::turn` says it, and each screen is right in all of the ways. The remote for air conditioners that Momentum's apps stand up is a `Value` or a `Pad` here, and works lying down too. Standing on its head, with the keys over the display, is no way of ours: Momentum has it for the thumb of the left hand in two remotes for a computer, and no external app uses it.

**What cannot be used now stays in its list, and says why before anybody tries.** It is a `Row::fact` with `Icon::Lock` and the reason as its value, such as "too large for this card". Momentum's says it after OK.

**A key that acts for as long as it is down** is an action with `Action::at_once`: the app hears a `Hold` as it begins and a `Release` as it ends. On a `Pad` each arrow can be one, by `Side::held`.

**A `Panel` has pictures where the app wants them,** for screens that were made that way. In a package it crosses as dots, as a game does, so no key of it can say that it sends. What sends is a `Pad`, a `Value` or a list.

## Time

**An app never waits.** It says when it wants to be called, with `App::wakes`, and is called then or a little later. `With::now` counts milliseconds and never jumps. `With::clock` is the time of day, with the way in which this person writes it, and it jumps when somebody sets it: `App::clock_set` says so. An app that shows the time wakes at the next minute with `Clock::until_next(60)`.

**The device has no time zone.** Its clock has what the person reads on the wall, and so do the files of Momentum's apps. An app that needs UTC, as a TOTP does, asks for the distance and keeps it in its own settings, as Momentum's does.

**Work that takes minutes is done in pieces.** While there is more to do, `wakes` gives a time that is over, and the app is called again after the 10 ms that the keys and the display get. A piece takes about 30 ms, or one call of the card. Each one returns `Change::Progress`, and a `Message` or a `Journey` shows how far it is. Back comes between two pieces, and the app stops there.

## The end of an app, and the next one

**An app ends with the last Back, or by itself with `Change::Leave`,** such as after "Quit" in the menu of a game. In both `App::leave` comes first.

**It opens something else with `Change::Open`,** which names a file. The app ends, and the firmware opens the file with what opens it in Files: a saved remote in Sub-GHz, a script, or another app, whose file ends in `.oxi`. With `Next::and_back` the app opens again when the person leaves that, as a new one, so what it wants to find again it saves in `leave`. An app that lists the saved signals nearby is made of this.

**Only a person opens something.** It takes a key, or an answer to a question. From a timer or from what a radio heard, `Open` counts as `Moved`, and `Leave` always counts. It takes no right either, because nothing is sent by it: the area opens as it does from Files, and asks for its own keys. But the app has to be able to read the file itself. Otherwise it could give a file of the person to another app that they allowed less.

**An app says in `App::OPENS` which files it opens:** `.wav` for all that end so, or `subghz/playlist/*.txt` for those in a folder of the card. It is in the package, so the person sees the app for such a file before anything of it runs. Files opens a kind that no area knows with it, and asks which one when there are several. For a kind that an area opens, it is behind "Open with" in the menu of the file, because the area stays the first choice. An app that takes any file, such as one that shows its bytes, names none: it would be offered everywhere, and Files shows them itself.

**There is no more of it than that.** Momentum's loader has a line of apps, locks, signals and events for whoever starts and stops others. Of its external apps one opens something, and that is a file and then itself. When the file does not open, the person reads the reason from the firmware, so no app has to say it.

## When something else is on the screen

The panel and the lock cover an app at any time, and its own questions do when it asks. What the app sees is the same in the three cases, in `stage` and on the platform:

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
| `Hardware` | What sends ends, and the app hears it. What the device is for others goes on under the panel, and ends with the lock. What listens goes on under the panel, rests behind the lock, and comes back by itself. The 5 V stay on |
| `App::pause` | Comes once or more for the panel and the lock, and not for the app's own question |
| `App::clock_set` and `App::card_changed` | Come as ever |

The light that goes off covers nothing. Nothing says that the person is back, because no app needed it so far: a game waits for a key, and what beats, such as a metronome, plays its next beat when it wakes.

**The shell of the firmware lacks one thing for this.** It locks by itself after a time without a key, also over an app that works or keeps the light on, and Momentum does not lock while an app is open.

## Sound

**There is one speaker, and it gives one tone or one stream.** `Sound::play` takes notes, which go on by themselves for as long as they say. So a tune is right to the millisecond, whatever the app draws meanwhile, and an app with a long song adds notes a while before the last ones end. `Sound::stream` is for samples: from then on the platform asks for the next 512 with `App::samples`.

**The person says how loud, and an app never asks.** With the sound off everything takes the same time in silence. An app has its own volume below that of the person, and a switch of its own only where Momentum's has one.

**A moment has one sound.** `Change::Says` brings the sound of its signal with it. So where an app plays notes of its own for a moment, such as the end of a game, it returns `Change::Felt`, or whatever else is true of the screen, and not `Says`.

What the speaker can do, and what that asks of whoever writes its driver:

- **Read,** in Momentum's `furi_hal_speaker.c`: a tone is TIM16 on its pin, and how wide the pulses are is how loud it is, up to half of the time. The volume is cubed first, so that its steps are even to the ear, and ours are the same numbers. Its timer counts at 128 kHz, which makes high notes wrong: 4186 Hz, the highest C of a piano, comes out as 4267 Hz. The timer can count at 64 MHz, and nothing here needs it slower than the lowest note asks for.
- **Read,** in the players that Momentum ships: a stream is pulses faster than anybody hears, each as wide as its sample. WAV Player does it with 8 bits, at the rate of the file, and Flizzer Tracker with 10 bits at 44,100 samples in a second.
- **Assumed:** TIM16 alone can do both, with its repetition counter for the rates where the pulses themselves would be heard, such as 8,000 in a second, and DMA1 2, which [the speaker has](hardware.md#who-has-what) for this. At 44,100 that leaves 1451 steps, a little more than 10 bits. It does so in the [emulator](emulator.md#what-our-patches-assume), to the sample. Nobody has heard it on a device.

[`Voice`](../../firmware/src/voice.rs) is the driver behind `Sound`, over the [`Stream`](../../firmware/src/speaker.rs) that a radio also uses to be heard:

- **A late app leaves a silence.** DMA goes round a ring of about 2,000 samples, and what was played is made silent behind it. So nothing is heard twice, and what comes after the silence is whole.
- **It has the speaker only while something plays.** The signals of the firmware are left out meanwhile, and are heard again as soon as the app is quiet.
- **Its memory is the app's.** The ring and a piece of samples, about 5 KB, are nowhere while no app is open.
- **Four pieces wait at most,** 2048 samples. At 44,100 that is 46 ms, which is how late an app may be. Later than that is silence for as long as it takes, and then the stream goes on.

## Light, vibration and the battery

**There are two kinds of things that an app does with the device.** What it sets, the steady light and how bright the display is, is a state that the platform keeps: it is there while the app's own screen is, so an app sets it once and forgets it. What it does once, a blink and a vibration, is only for that moment. When the app closes, or is stopped, the platform gives everything back, so no app can leave the device dark, or without its charge.

**The person says how bright, and whether anything vibrates.** The colors of an app are parts of the brightness that the person chose, its backlight is in percent of theirs, and in silence nothing vibrates. An app does not ask about any of it.

**Only a light may hold the charge back.** An app that needs the dark, or measures with a pin, sets a light that says so, black if it has to be. `With::battery` has how full the battery is and whether it charges, and no percent when the chip that counts it does not answer.

**There are two kinds of random numbers.** `With::random` is for games: the same start gives the same game, which is what a test wants. `Device::random_bytes` is for keys and passwords, comes from the chip, and can fail, and then the app makes no key and says so. `stage` gives it what the test says.

**An app locks what it saves with `Device::own_key`.** It is 32 bytes that this app gets on this device and nobody else, so whoever takes the card reads nothing. The app does the rest itself, with this key or with one that it made from a password: `aes`, `cbc`, `ctr` and `aes-gcm` are plain Rust and run in the app, so the kit does not repeat them. What also has to show that nobody changed it takes `aes-gcm`, with a nonce from `random_bytes` each time. It wipes the key after use.

**It keeps a `KeyMark` beside what it locked, and looks at that first.** When the person deletes everything on the device there is another key, and nothing that was locked opens again. Without the mark that would look like a wrong password or a broken file. `OtherKey::message` is what to tell the person. An update keeps the key when the person says that it is one, and [what the key protects from](sandbox.md#the-key-of-an-app) is on the page of the sandbox.

**A key inside the chip is only for files that exist.** Momentum's TOTP made one in the secure store and locked its codes with it, and `Device::use_slot` opens those without anybody reading the key. No app makes such a key, because it can never be undone, and none uses or checks those that came with the device.

**The dolphin hears of a deed, and decides what it is worth.** `Device::did` takes one from a closed list, once the thing is done. An app does not say that it was opened, because the platform knows.

## What the device says of itself

**An app reads what it has a use for, and not a list.** `Device::fact` has the name of the firmware, its version, and the number of the chip. What the terminal and a computer read is longer, and is for whoever looks after the device. The approvals are on the page about the device, in its settings. An app that wants its own version has it in its crate.

**What tells one Flipper from another takes `Right::Identity`.** Only the number of the chip does, for a login that belongs to this device. The name of the device is `With::name`, which the person chose and can change. The Bluetooth address has no call: a phone sees it, and for the name and the address of a service there is `BluetoothRole`.

**The battery has two calls.** `With::battery` is there at each call: how full it is, and whether it charges. `Device::battery_details` has the voltage, the current, the temperature, the charge in mAh and the health, for an app that measures how much something takes. Nothing calls an app when the battery changes: one that shows it wakes once in a while, and reads it.

**`App::card_changed` says that a card came, went or cannot be read,** and `With::files` says which of the three. Nobody else has the files of an app, so nothing says that one was closed.

**Where the modules are is a setting of the person,** and `Device::modules` has it: the serial port of the Wi-Fi board and of the GPS, and the pin that chooses the nRF24. An app begins there and does not ask again.

**The settings themselves are not for an app.** The person chooses the units, the clock and its alarms, the dolphin's mood, the charge limit and when the device turns off, on their own screens, and an app cannot change any of it. It has what concerns it in `With`. These have no call either, each for its reason:

- **To unlock the device, or to show something over the lock:** then a PIN would protect nothing. `App::pause` and `Ban::Locked` say that it is locked.
- **To set the clock or an alarm:** none of Momentum's apps does. The alarms ring with every app closed, and an app that rings by itself does it with `App::wakes` while it is open.
- **To read the dolphin, or to raise it:** no app does. It says with `Device::did` what the person did, and what that is worth is the dolphin's.
- **To turn the device off, or to restart it:** the person does it, or the time that they chose. The firmware restarts for an update, and only when the person began it.
- **To keep the warning of an empty battery away:** the person can put it aside, and it comes back shortly before the device turns off.
- **The chip itself:** its registers, its sleep, its memory protection, the tasks of the firmware. An app is alone in its [cage](sandbox.md), has all of its memory from the start, and starts nothing.

## Typing on a computer

**The firmware types, and the app gives the text in pieces.** `Ask::Type` opens a screen of the firmware that waits for the cable or for Bluetooth, and then says how far it is. `App::strokes` gives up to 32 strokes at a time: a letter, a key with others held, a media key, or a rest. So a whole source file goes out without being in memory at once. A letter goes through the layout that the person chose for their computer, as in BadUSB, and one that the layout does not have is left out and counted, so the app can say it. What types comes from the card when the person begins it and goes after it, so it is not in the way of the app before.

**It takes two yeses.** One is `Right::Keyboard`. The other is the key: it has to be one whose action `sends` on the picture, so that the person read that it types. From a timer, an answer or any other key nothing goes out, and the app hears `End::NotAllowed`.

**It ends with Back, the panel, the lock, or the computer that goes away,** and never goes on by itself. The app hears how many strokes are behind it. Nothing is typed from the moment on that Back is down. When no computer comes in two minutes it ends too, so that nothing is typed into whatever is plugged in an hour later.

**A text is typed like this, and a remote or a mouse is not.** Their keys stay down for as long as the person's do, so they are a [device](#radios-cards-pins-and-cables) that the app is.

## Radios, cards, pins and cables

**None of it works on a device yet.** All of it [crosses the wall](sandbox.md#what-an-app-may-do) from a package, and waits for the drivers. Bluetooth has [one behind it](hardware.md#the-second-core), and so have [infrared and Sub-GHz](signals.md#an-app-with-the-light-and-the-radio), the [cards of 125 kHz, the contact keys and 1-Wire](signals.md#cards-and-keys-for-an-app), the [cards of 13.56 MHz](hardware.md#the-nfc-chip) the [pins, the buses on them and the 5 V](hardware.md#an-app-on-the-pins), and the [cable](hardware.md#the-cable). `crates/app-cable` stands between the app and the command line or the link for the terminal and the remote control. Two uses of the pins are still refused as not possible: a sound on a pin, and SPI where the device is the chip. All of them are on trial in the emulator, and the firmware does not start them for an app yet. `stage` has a pretend one of each.

**An app never owns a driver.** It asks `With::hardware` for a use of something, with one call that says all of it as a value. The answer is there at once: it goes on now, or a `Refusal` says why not. From then on the firmware has it, does the exact timing, and shows it. There is nothing to keep and nothing to give back: the app names the part again to stop it, with `Hardware::stop`, and whatever it forgets ends when it closes.

**What comes by itself gets to `App::news`,** and what an app asks a chip or a card is answered by the call. We looked at two other shapes. A `Change` for each use can only come out of a key, says nothing at once, and leaves no room for two uses. A value that the app holds and drops would be a second account of what the firmware knows, and wrong as soon as Back or the lock ended it.

**Three things decide when a use begins and ends,** and each call says which it is ([`Nature`](../../crates/kit/src/hardware.rs)):

| | Begins | Back | Panel | Lock |
| --- | --- | --- | --- | --- |
| Listens: receives, reads a card, looks at a pin, talks on I2C | At any time | Goes on | Goes on | Rests, and comes back |
| Serves: drives a pin, SPI, a serial port, a disk, a smart card, a service of its own, carries the remote control | With a key that sends | Goes on | Goes on | Ends |
| Powers: the 5 V | With a key that sends | Goes on | Goes on | Goes on |
| Sends: a signal, a beacon, being a card, talking to one or writing it, a keyboard, a field | With a key that sends | Ends | Ends | Ends |

A key that sends is one whose `Action` `sends` on the picture, as for typing, so the person read what it does. From a timer, an answer or any other key the refusal is `Ban::Key`. A list of signals, or one in every hour, begins with `keep_sending`: then the app sends again without a key for each, and the device says all that time that it sends. A text that the person wrote with `Ask::Text` goes out with one more key, on the screen that shows it.

**What a key began, the app may change without another.** On the pins, SPI, the serial ports and the 5 V the key was for the board, and a board needs more than one step: `drive` takes one more pin, `open` another rate, and `Power::restart` turns the board off and on. So a flasher or a debugger goes on by the clock, or as the computer asks. The lock ends that too, and then it takes a key again.

**A lock that is for ever is asked for apart.** Its key has to say on the picture that it sends and that it cannot be taken back (`Action::commits`), and `keep_sending` is not enough. An app only has frames and gaps to say to a card, so the firmware reads what they say, and knows the [few commands that nobody can take back](sandbox.md#what-an-app-may-do).

**A board with many screens is why Back does not end what serves.** Its 5 V and its serial port would go away with each step back. What only pulls a line low, I2C and 1-Wire, begins without a key, so a sensor has its value as the app opens. The firmware cannot tell a write that chooses a register from one that erases a memory. So whoever writes an app for a memory chip puts what erases or writes on a key that says so.

**A right lets an app listen, and never lets it send.** `App::RIGHTS` names the rights of all that it uses: `Radio` for infrared and Sub-GHz, `Card` for the three kinds of cards and keys, `Pins` for pins, buses and the 5 V, `Keyboard` for what types, `Accessory` for whatever else the device is to a computer or a phone, `Terminal`, and `Remote` to carry the remote control. To send with a radio or to be a card, it is enough that the app names the right, and the key is what counts. A device for people (HID) could type, so it takes `Keyboard`, whatever it says that it is.

Which call needs which right. A call that is not here needs none:

| Right | Calls |
| --- | --- |
| `Keyboard` | `Change::Type`, `press`, and `be` of the cable and of Bluetooth for a keyboard, a mouse, media keys, or any other device for people |
| `AllFiles` | `Files` that list or read outside of the app's own folder, and the calls of the hardware that read such a file |
| `Write` | `Files` that change something there, and the calls of the hardware that save such a file |
| `Pins` | All of `pins`, `i2c`, `spi`, `serial`, `one_wire` and `power`, but for `Power::is_on`. `SubGhz::mirror` takes `Radio` too |
| `Radio` | All of `infrared`. All of `subghz`, but for `may_send`, `region`, `frequency`, `preset` and `has`, which only say what the device is set to |
| `Card` | All of `nfc`, `rfid` and `contact_keys` |
| `Accessory` | `be` of the cable and of Bluetooth for a serial port, a disk, a smart card or a device of its own, `put_card`, `answer_card`, `beacon` |
| `Terminal` | All of `terminal`, and `App::COMMAND` |
| `Identity` | `Device::fact` for the numbers that no other device has |
| `Remote` | All of `session` |

`Internet` is for calls that are not there yet. What goes on after `be`, such as `send` on the cable, takes the right that `be` took, and `stop`, `Pins::release` and `Serial::close` never need one. The program that leads an app is no right but `App::IS_LED`.

**What the device settles by itself is not a call.** These things of Momentum have none, because an app is better off without them:

- **How a voltage is measured.** `millivolts` is the mean of many long looks, in millivolts, whatever the converter has to be told for that. With one way for all apps, two of them never show different numbers for the same pin.
- **How fast the edge of a pin is.** It follows from the use: a wave of many MHz needs what a relay does not.
- **Which port the board for the pins is on.** That is a setting of the person, and no app changes it. An app hears that a board has its pin with `By::Module`.
- **Whether something goes on in the background.** The answer of a long transfer makes only the app wait, and never the keys, the light or a radio.

A row of short signals is `Pins::bits`, with the two shapes of a bit in nanoseconds, or `Pins::pulses`, and an app puts it together as any other row. Looking at a pin at an even rate has no call, because no app that we know of needs it: `Pins::listen` gives how long each level lasted, and what is on one wire is read from that.

**What is refused has its sentence,** as a trouble with a file has: `Refusal::message` says in both languages what is in use, what is missing, what is not allowed. The region of the device counts for every radio. `SubGhz::may_send` says before the person tries whether a signal may go out there, how loud and for how much of the time. Its refusal tells a frequency where nobody may send from one that has to rest: `Ban::Airtime` says for how many minutes. `SubGhz::region` has the country and its bands, for a screen that shows them.

**What the person decides, an app only reads.** The region, sending outside of it, the wider range of the radio, and which infrared light sends are in the settings of the device, and there is no call for them. The registers and the pins of the radio chip are not an app's either, but for the registers of a preset of its own, and the firmware takes the path to the antenna that fits the frequency. For a radio with another chip there is no way in: `Radio` names the two that the firmware has drivers for.

**An app makes a signal while it goes out** with `send_made`, for infrared and for Sub-GHz in the same way. It is for one that has no end, or is longer than 1024 pulses. The firmware asks `App::pulses` for a few milliseconds of it at a time, when less than 40 ms are left, so a key that the person presses is heard in the signal within 50 ms. An app that is late leaves a hole that nobody can fill, so its signal ends there, with a refusal.

**The button of a saved remote is the firmware's to press.** `SubGhz::press_file` sends another button of the remote in a file, or moves its counter by another step, and the file goes on from there. The app gets neither the key of the maker nor the counter. `SubGhz::buttons` says which keys stand for a button.

**The settings of the person come with it.** `SubGhz::frequency` and `SubGhz::preset` have those that they can choose, with the ones that they added. `With::units` says in which units they think, and `With::name` how their device is called, for a chat or for the name that a phone shows.

**By Bluetooth each app is a device of its own.** `AppIdentity` says who: a name, an address, how a new phone proves itself, and whether it is known from then on. By default the address is made from that of the device and the folder of the app, so a computer that knows the remote does not take a game for it. An app that is made after one of Momentum gives the number that this one has (`mac_xor`), and a computer that paired there finds it here. The device keeps the pairings of each app by themselves, and `Bluetooth::forget` clears them, and no others. An app has no store of pairings to make, load, lock or save, and never sees the root keys: whoever has those can work out the keys of every link.

**Whoever talks to an app is somebody that the person let in.** [`crates/app-bluetooth`](../../crates/app-bluetooth/src/lib.rs) stands before the radio, and asks for the right, the key and an open lock before anything else. A new phone always proves itself with a code, also where the app said `Pairing::Open`, and the firmware shows that code. The app hears `Connected` only after that, and never of a device that did not get so far. While the radio still belongs to what was there before, what the app sends waits, so it never gets to the person's own phone. When something else on the device takes the radio, the app hears `Ended`, and has to begin again with a key.

**A beacon is one signal, and a key begins it.** It goes out beside whatever the device is to a phone, never faster than every 20 ms, until the app or the person stops it. A sensor may say something new without another key, as long as it is the same address. Another address is another device to who hears it, and takes a key each time. It goes out on all three channels, because who listens is on one of them at a time, and with fewer some hear it late or never.

**The rest of Bluetooth is the device's to know.**

- How often two devices talk, how many turns may be left out, and when a silent one is gone, are settled with the other side. The device asks for the fastest and takes what serves, and an app cannot know better. The size of a packet is told by `send`, which says how much there was room for.
- `send` gives a characteristic its value before anybody asks. A value that is only made when it is read would make the radio wait for an app.
- What Momentum adds to the answer of a scan, the bytes of a maker, goes in a beacon.
- There is no call for the state. `be` says whether it can be found now, or why not, and news say who came and who went. How loud the other side is helps a test of the radio, and not an app.
- The settings of the person are read and changed on their page. An app does not see them. That Bluetooth is off there is about the link of their phone, and does not keep an app from what a key just began.
- The second core, its stack and its installer are the firmware's. No app starts, stops or asks them anything.

An infrared remote, whole:

```rust
fn touch(&mut self, _: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
    if is_ok {
        self.refused = with.hardware.infrared().send(Signal::Known(self.button), Lasts::WhileHeld).err();
    }
    Change::Progress
}

fn news(&mut self, news: News<'_>, _: &mut With<'_>) -> Change {
    let News::Infrared(Signal::Known(button)) = news else { return Change::Stay };
    self.button = button;
    Change::Moved
}
```

And how the others begin, each with what comes of it:

```rust
// Infrared, all that the eye sees: News::Pulses, and News::Silence when the signal is over
hardware.infrared().listen_raw(150_000)?;
// Sub-GHz: News::Code, News::Pulses, News::Packet
hardware.subghz().listen(&Tuning::new(433_920_000, Preset::Am650))?;
hardware.subghz().send_file("/ext/subghz/Gate.sub", Radio::Chosen, Lasts::Once)?;
hardware.subghz().press_file("/ext/subghz/Gate.sub", Key::Up, Step::By(1), Radio::Chosen, Lasts::Once)?;
hardware.subghz().listen_for_packets(&Tuning::new(433_920_000, Preset::GFSK_9K99))?;
hardware.subghz().send_made(&Tuning::new(433_920_000, Preset::Am650), Lasts::UntilStopped)?; // then App::pulses
hardware.subghz().mirror(Some(Pin::C3))?; // for a logic analyzer
// NFC, frame by frame: look without a key, or be a reader with one. News::Ended when Back ends it
hardware.nfc().look()?;
while !hardware.nfc().run(&mut reader)? {}
// A card of its own: News::Chosen, News::Frame, News::Field
hardware.nfc().be(Front::A(identity))?;
hardware.nfc().prepare(&[0x30, 4], Some(&page))?;
// Whole cards, with the library that is in the package of the app
type Cards = oxiflipper_kit_nfc::Cards<{ families(&[Family::Ultralight]) }>;
if let Some(Seen::Card { card, .. }) = cards.look(hardware.nfc(), &mut progress)? { cards.save(files, "Badge.nfc")?; }
cards.act(hardware.nfc())?; // and then cards.news for each News
be_ntag(hardware.nfc(), id, &message)?;
// 125 kHz, wave by wave: hear a card, be one, and tell a blank something. What comes back is News::Pulses
hardware.rfid().listen(Demodulation::Ask.field())?;
hardware.rfid().send(OnCoil::Load(Lasts::UntilStopped), &mut card.waves())?;
hardware.rfid().send(OnCoil::Ask(Demodulation::Ask.field()), &mut waves(gaps))?;
// Contact keys: ask one, or be one. News::Served for each reader that took the number
hardware.contact_keys().listen()?;
hardware.contact_keys().talk(how, &[0x33], &mut number)?;
hardware.contact_keys().be(number, &memory)?;
// Whole ones, with the library for both. Each gets all of the news, and wakes when it says
tags.write(hardware, &card, now)?; // then Seen::Tried for each try, and Seen::Written
keys.read(hardware.contact_keys(), now)?; // then Seen::There, with all of its memory
play(hardware, files, "/ext/lfrfid/Badge.ask.raw", Lasts::Once)?;
// The cable: News::Connected, News::Bytes, News::Port, News::Request, News::Disk
hardware.usb().be(UsbRole::Controls(None))?;
hardware.usb().press(Report::Mouse(Mouse { x: 5, ..Mouse::default() }))?;
let identity = DiskIdentity::default();
hardware.usb().be(UsbRole::Disk { file: "Stick.img", is_read_only: false, identity: &identity })?;
let ends = [Endpoint::new(1, Way::ToComputer, EndpointKind::Bulk)];
hardware.usb().be(UsbRole::Class(&UsbClass::new(who, &[UsbInterface::new([0xFF, 0, 0], &[], &ends)])))?;
// Bluetooth: the same news. A beacon goes out beside it
hardware.bluetooth().be(BluetoothRole::Controls(AppIdentity::default()))?;
hardware.bluetooth().be(BluetoothRole::Serial(AppIdentity { pairing: Pairing::ShowCode, ..AppIdentity::default() }))?;
hardware.bluetooth().beacon(&beacon)?;
hardware.stop(Part::Beacon);
// Pins: News::Pin, News::PinPulses, News::PinSilence, News::Samples
hardware.pins().watch(Pin::B2, Pull::Up)?;
hardware.pins().ask(Pin::B3, 19_000, 1_000)?; // a sensor with a wire for itself
hardware.pins().drive(Pin::A7, Drive::Both, Level::Low)?; // and from then on, without a key:
hardware.pins().pulses(Pin::A7, &[Pulse::high(10), Pulse::low(1)], Lasts::Once)?;
hardware.pins().wave(Pin::A7, 38_000, 330_000)?;
let steps = [Shift { beats: 32, read: Some(Pin::A6), ..Shift::default() }];
hardware.pins().shift(Pin::A7, 1_000_000, &steps, &mut word)?; // a chip with a clock and wires of its own
// Buses: the call has the answer. A serial port: News::Bytes. What others say on I2C: News::OnBus
hardware.i2c().open(400_000)?;
hardware.i2c().exchange(0x23, &[0x10], &mut light)?;
let steps = &mut [I2cStep::Write(&[0x00, 0x20]), I2cStep::Read(&mut page)];
hardware.i2c().steps(I2cAddress::Long(0x2A5), steps)?; // 10 bits, or more than one of each in one go
hardware.spi().open(SpiSettings::new(8_000_000, SpiMode::Mode0))?;
hardware.spi().exchange(&[0x9F], &mut kind)?;
hardware.one_wire().open(Pin::W1)?;
hardware.one_wire().exchange(&[0xCC, 0xBE], &mut warmth)?;
let warmth = Command { code: 0xBE, takes: 0, says: &[0x50, 0x05], is_addressed: false };
hardware.one_wire().be(Pin::W1, WireChip { number, knows_overdrive: false, commands: &[warmth] })?; // News::Told
// And News::Sent when the last bit is out, News::Flawed for each byte that came wrong
hardware.serial().open(SerialPort::Main, SerialSettings::new(115_200))?;
let turns = Some((Pin::A4, Level::High)); // RS-485: high while the device talks
hardware.serial().open(SerialPort::Main, SerialSettings { turns, ..SerialSettings::new(9_600) })?;
// The 5 V: News::Ended when too much hangs on them
hardware.power().turn_on()?;
// A smart card in a reader: News::CardOn, News::CardAsked
hardware.usb().be(UsbRole::SmartCard(&SmartCard { reader: None, hello }))?;
hardware.usb().answer_card(&data, Status::DONE)?;
// The terminal: News::Command, News::Key, News::Interrupted
hardware.terminal().print("21.5 C\r\n")?;
hardware.terminal().done()?;
// The remote control over a module of the app: News::Waiting, News::Room
hardware.session().open()?;
let taken = hardware.session().feed(came)?;
let count = hardware.session().take(&mut goes)?;
// The program that leads the app: News::Led
hardware.leader().answer(Ok(()))?;
```

To hold the charge back is `Glow::holding_charge`, with the light.

**An app that is a reader brings a program, and not calls for each step.** Momentum's apps ask its library to choose a card, to wake it, to send some bits, and to wait in between. Here all of that is a [`Reader`](../../protocols/nfc/src/radio.rs): it says what to send, when, and until when to listen, and is told what came. `Nfc::run` lets one talk. The readers of each family are crates of their own, so an app reads an ST25TB, or a FeliCa Lite and a SLIX with the key that the person typed, without a line about frames. The driver keeps the gap that a reader asks for as the least, and a card minds no more than that. An app hears how a step ended, and not when the radio began to send or to hear, because there is nothing to do at that moment. How long the receiver is deaf after a question is for the driver, which knows the chip.

**A card that an app makes up has its answers ready before it is asked.** A reader waits for less than a tenth of a millisecond in type A. That is over before an app hears of the question, also one that is built in. So `Nfc::prepare` says what the answer is to all that starts with some bytes, and an app that hears `News::Frame` gets ready for the next time. A memory is ready as a whole, with `prepare_pages` and `prepare_blocks`, and what is read of it is no news to the app, because there is nothing to do. What needs the question to work out the answer is ready with `prepare_once` when the reader asks again, and [`Program`](../../crates/kit-nfc/src/program.rs) is a card of ISO 14443-4, which can ask the reader to wait. When an answer starts is not for the app either: the standards say it, and the device keeps to them. The card goes to sleep when the reader says so, and an app that wants to be nobody any more stops it. A card of type B cannot be made at all, because the chip does not hear its readers.

**Whole cards are a library in the package, and not a driver in the firmware.** [`kit-nfc`](../../crates/kit-nfc/src/lib.rs) finds a card, reads it, writes it, keeps it in the files of the Flipper and is it, and [`be_ntag`](../../crates/kit/src/hardware/ntag.rs) is the small one for a tag with a message. As a driver it took 146 KB of flash from everybody, also from who has no such app. An app names its families when it is built, because all of them together do not fit in the memory that an app may take. Nothing in it waits: it looks at the air once for each call, and the app calls it again when it is woken. What a reader writes is in the memory of the app, and the app says whether that goes to the file. [`kit-cards`](../../crates/kit-cards/src/lib.rs) is the same for cards of 125 kHz and for contact keys. A recording that it plays ends after 1,365 waves, which is a second of a card, because all of them wait in the memory of the firmware before the first one goes out.

**An app explains a card without being open.** It names the families in `App::EXPLAINS`, which are in its package too. When one of them was read, the device gives `App::explain` the file and shows the facts that it says with the card. An app that does not know the card says nothing, and then the next one is asked, in the order of the list. The first that says something is the only one, so two that know the same city do not say it twice. This is what the parsers of Momentum are on its SD card. The difference is that it is an app as all others: the person allowed it, it runs in the sandbox, and it has nothing of the hardware meanwhile. One that has to ask the card for more does that open, as a reader.

**An app has one command in the terminal,** `App::COMMAND`, and it is in the package, so the help shows it without running the app. When the app is closed, the device opens it for that line, without a screen, and closes it when the answer is done. Nobody presses a key there, so nothing begins that takes one. Ctrl+C always ends an answer, whether the app listens to it or not.

**The remote control on a transport of the app is the same link.** The app only carries bytes. The device asks the person each time whether the program may come in, also when they paired it before, because the app stands in the middle and could keep what it heard.

**A program leads only an app that says so,** with `App::IS_LED`, and only one that is on the screen of a device that is not locked. The person paired it, so its press counts as a key that sends, and the device shows it. Back ends what it sends, at once.

**What is typed on a computer is a key first.** Enter, Escape and the arrows are the keys of the device, wherever the person is. A letter goes to the keyboard that is open, and only without one to the app, as `News::Typed`.

**A test feeds all of it and asks afterwards.** `Stage::news` gives the app what comes from outside, and says whether it listens. `Stage::change_bench` plugs in a radio, puts a level or a voltage on a pin, says what a chip or a card answers, and changes the frequencies that the person can choose. Cards of ours in `Bench::near` answer a reader of the app, and `Stage::reader_says` asks the card that it is. `Stage::done` is what the app did, on which pin and when. A scene has `Step::News`, `Step::Answers`, `Step::Level` and `Step::Millivolts` for its pictures. There is an app for each group in [`crates/stage/tests`](../../crates/stage/tests).

**`stage` holds the rules,** and whoever joins a driver to them gives it the same ones, as the pins have.

## Words

They are in one constant of the app, `Both<Words>`: a struct with a field for each sentence, once in English and once in Portuguese. A sentence that is missing in one of them does not compile. `ABOUT` has the name and the purpose the same way, for the list of apps. What every app says alike, such as that there is no card, comes from `kit`.

**What happens in many apps is one thing of `kit`,** so that a person learns it once:

- `GameOver` is the end of every game that ends with a number: the number large, how it ended, and the best, or the one before it. OK begins again, and what else there is waits under Down. A game that ends on a board says so over its board.
- `NotSaved` says why something is not on the card, as the row "Not saved" of a list or as a sentence, and OK there tries once more. `try_again` has the word for it.
- `draw_foot` and `draw_key` are the keys as marks, for a screen that an app draws itself. "OK: throw" in letters is only for a sentence.
- `Language::number` writes a number for the display, with a comma in Portuguese. What goes into a file keeps its point.

**A list of files that is empty** has the sentence of the app, which says what to copy or where to make one, and Down says in which folder of the card. The title is the question of the app, and only a folder inside it has its own name there.

## Files

**They are those of Momentum's app,** in the same folder and with the same names, so a person can go back and forth. What an app reads there it reads here, also from older versions. What is new, such as the best of a game, goes in a file that Momentum's app never looks at. A setting that Momentum's app would not know never goes into a file of its own.

**A file is its whole path.** The list of files goes into the folders of the app's folder, as Momentum's does. So `Answer::File` is `shop/Book.txt`, and there may be another `Book.txt` outside. A path has at most 256 bytes. The card can have longer ones, and the list says how many it does not show for that reason. What acts on a file keeps the path as it came. The name without folder and ending is only for the person, and `file_named` puts a new one in the same folder.

**Files that come with an app are in `App::FILES`,** and are read at `/assets`, as in Momentum: `with.files.read("/assets/plants/rose.txt", ..)`. They are a part of the package, so they are there as long as the app is, take nothing of its memory, and are never old. Nobody changes them: that is `Trouble::Protected`. What the person may change is copied to the folder of the app, by the app, when they ask. A few hundred bytes that an app always needs are better a constant of it.

**Several files are one question.** `Ask::Several` lets the person tick up to 32 of them, in any folder, and the app hears of each by itself, in the order in which they were chosen, and may read it meanwhile. So no app needs room for all of their paths.

**What an older version left elsewhere is taken over once.** `About::old_folder` is for a whole folder, and `App::OLD_FILE` for one file, such as `apps/Games/game15.save`. The platform moves it before the app opens, and only when the app does not have the new one. It does so for the places in [`old.rs`](../../crates/sandbox/src/shelf/old.rs) and no others, because a package could name any: an app that needs a new place adds it there. When that goes wrong the app opens as a new one, and the old file is still there for the next time.

**Two files with the same app are one app.** The one that was saved last is in the list, and the other is as if it was not there. The version in a package says nothing here, because anybody can write any number.

**An app is deleted with its folder, or without.** Both go to the trash as one thing, and come back as one. Without its folder the files wait for the app to be put back.

**Nobody loses a file.** A save says whether it may take the place of something: `Over::Nothing` or `Over::Itself`. When it cannot be written whole, the one from before is still there, also when the card goes away in the middle. What is too large to be written at once has more calls, and `Files` says for each what is there after the card went away: `add` to the end, as a log does, `write` over a part, as a hex editor does, `lengthen`, which gives a file more room with zeros in it, a part for each call, for the image of a disk or for pieces that come in any order, and `replace`, which puts a file that was made piece by piece in the place of another. Only `write` can leave a file half new and half old, and it says where the one ends and the other begins. Whoever converts a file makes a new one with `add`, and gives it the name at the end.

**What takes many calls of the card is a value that goes in pieces.** `Walk` looks through a folder and those in it, and asks before it goes into each. `Copying` copies a file or a whole folder, `Erasing` deletes one, and `NewDisk` makes the image of an empty disk for a computer. An app does one `step` in each `wake`, so the screen says how far it is, Back stops it at any moment, and after a trouble the next `step` goes on where it was. A copy puts nothing in the place of anything: a folder that is there gets the new files beside its own, and a name that is taken gets a number. Until a copy or an image is whole it is a hidden file in the folder of the app, and `stop` takes that one away. When the power goes in the middle, [the device does](jobs.md#the-card). `Files::delete` never takes a folder that has something in it, so nobody deletes one by a slip.

**A new file has a good name before anybody types one.** `With::new_name` makes it as the person chose for the whole device: with the date or with two words, and with the word of the app before or after. It goes into `Ask::Name` to be changed, or through `free_file` when nobody is asked.

**An app has its own folder, and asks the person for the rest.** A name that starts with `/ext` is anywhere on the card. `Ask::Browse` is the list of the firmware for all of it, or for one folder such as `/ext/subghz`, with one ending or a few, and what the person chooses there may be read without any right, because they chose it. To look around by itself an app has `Right::AllFiles` in `App::RIGHTS`, and `Right::Write` to change what is not its own, or to put a file in the folder of another area. The person can say no to either, so `Trouble::NotAllowed` has its sentence as every other trouble. A converter that writes to `/ext/lfrfid` asks for the name with `Ask::Name` and that folder, so nothing there is lost to a name that was taken.

**Some things of the card are not for apps:**

- **Who the card is.** An app reads how much room it has and how much is free. The label, the maker and the serial number would tell one person from another, and the file system and the size of its blocks change nothing that an app can do. The person sees who the card is in the terminal of the device.
- **What is inside the image of a disk.** An app makes one and gives it to a computer, which opens it. To look into one on the device is for the area of the files, which has all kinds of files for it.
- **The cause below a trouble.** An app hears a `Trouble`, which has a sentence and something to do. Which command of the card failed, at which block and with which answer helps only whoever repairs the firmware or doubts the card, so it is in the log of the device, once for each cause and never with the name of a file. Diagnostics and a paired agent read it there. That the card or the file is in use is a `Trouble` of its own, because the person can do something about it. That the person did not allow it is a trouble of its own, `NotAllowed`, and never looks like a file that is not there.
- **The settings of the person,** also as one file. To save them and to bring them back is for the firmware.

## The log

**`with.log(LogLevel::Info, format_args!(..))` writes a line,** for whoever looks for a fault, and never for the person: what they need to know is on the screen. The firmware puts the time and the name of the app before it, and one line never looks like two. A line has at most 128 bytes, and the rest is cut. Bytes are `{:02x?}`.

**The person decides what is kept and where it goes,** with `sysctl log_level` and what they set for the log in Momentum, so an app has no call for it. A line below their level is not even put into words, so a `Trace` in a loop costs next to nothing. The firmware writes by itself why an app ended, with the place in its source. What apps say is in 4 KB of its own, so one that logs in a loop pushes out what apps said, and not what the firmware did.

**`Device::micros` measures work,** such as how long a picture takes to decode. It counts microseconds and goes round after 71 minutes. For all that happens on a screen there is `With::now`.

`Stage::log` has the lines in a test, and the clock of a test stands still while an app works.

## How we know that it works

- **Against Momentum, not against us.** What an app works out, from a code to a move, is compared with what Momentum's own source gives, recorded in `crates/golden/recorded/apps`. [`tools/codes`](../../tools/codes) has a program for each group of apps: it compiles the part of the source that has the rules, without the firmware, and asks it. [`tools/codes/arcade`](../../tools/codes/arcade/record.py) plays the whole app of a game, over stand-ins for the firmware, and [`tools/codes/air`](../../tools/codes/air/record.py) does it for the games that are tilted. [`tools/codes/chips`](../../tools/codes/chips/record.py) runs the drivers of sensors and radios, over registers that it plays, and [`tools/codes/weather`](../../tools/codes/weather/record.py) plays signals to the apps that listen to sensors. An app without a license is run whole and from outside, by [`apps.py`](../../tools/codes/apps.py), which presses its keys and reads what it draws, so nothing of its source is here. Where a program that others use can read the result, it does that as well.
- **Files and keys through `Stage`,** which presses keys as a person does. It is for what can be lost: a name that is taken, a full card, a card pulled out.
- **Pictures of every screen.** `App::SCENES` says how to get to each, and `cargo screens` draws them in both languages and both ways to hold the device in [`docs/screens/apps`](../screens/apps). It refuses words that do not fit. The scenes are of an app when it is empty, too full and gone wrong, too.

## Whose work it is

`About::origin` says how the app came to be, and there are two ways:

- **`Origin::Follows`:** Momentum's app has a license that goes with GPL 3.0, and ours follows its source closely. Its authors keep their notice: `NOTICE` beside `Cargo.toml` has who they are, and the whole text when the license asks for it. It is a part of the app, so it goes wherever the app goes.
- **`Origin::Behavior`:** the authors gave no license, so nobody may copy from it. Whoever writes ours does not open the source. They work from the README, the pictures, the lines of [the ledger](../product/parity/README.md) and the files that the app writes.

**An app from behavior begins with a record, by somebody who does not write it.** A README leaves things out: that of Counter does not say that OK counts too, nor how far it goes, and both were missing in ours. So before the first line of ours, somebody reads the source and writes lines in the ledger: on each screen what every key does, short and held, the limits and the first values, what is heard, felt and lit, and what is saved. They are facts in their own words, and no code. What the lines do not say is asked, and not guessed.

A picture, a font, a sound or a list of words has a license of its own. One that is not clear is made again.

## A new one

Begin with a copy of [`apps/counter`](../../apps/counter/src/lib.rs), which is the least there is. [`apps/tetris`](../../apps/tetris/src/lib.rs) is a game, [`apps/barcode`](../../apps/barcode/src/lib.rs) a tool with an editor and files, and [`apps/qrcode`](../../apps/qrcode/src/lib.rs) one that leans on a library. Its [icon](../design/app-icons.md) is drawn first, because `crates/apps` takes no app without one. Then it takes two lines there, and the pictures, the lint for the chip and the tests find it. `cargo apps` makes its package too, counts how much stack it needs, and says [when it takes too much memory](sandbox.md#how-much-memory-an-app-gets).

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
| `example_apps_assets`: files inside of the app, unpacked at the first start | A file that comes with an app is a part of its code: `include_bytes!`, as [`apps/flipbip`](../../apps/flipbip/src/phrase.rs) has for its list of words. Nothing is unpacked, so nothing takes room twice, is out of date or has a checksum beside it |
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
