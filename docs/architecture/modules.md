# Modules

A module is a part of our own firmware that lies on the SD card and is put in memory while someone uses it, because not all of our code fits in flash ([why](overview.md#decisions)). This page is about how it gets there and what may cross between it and the firmware.

The module of an area is one of its [parts](areas.md#parts). Loading them runs in the [emulator](emulator.md), and was never tried on a device. The firmware loads the parts of every area that is begun from the card ([`list`](../../firmware/modules/src/lib.rs)), and the [pieces of the script engine](#the-script-engine) are made the same way. The dolphin and the tabs of home, one page of the settings and whatever helps after a failure stay in the flash, so a device without a card always has those. [That page](../../areas/settings/src/plain.rs) has the light, the sound, the lock with its passcode, Bluetooth, the language and the recovery mode, and says what the card is for. It opens in the place of the large pages when their code does not come.

## How to use it

```sh
cargo modules                                   # makes all of them, and prints what each takes
cargo modules ibutton nfc                       # only those of these areas, to see that while you work on them
cargo modules --example module_test             # also a firmware that can load these, and no others
scripts/module-test/run.py target/thumbv7em-none-eabihf/release/examples/module_test EMULATOR
cargo modules --example rooms_test --features oxiflipper-firmware/begun   # the shell, with all of them on a card
scripts/rooms-test/run.py target/thumbv7em-none-eabihf/release/examples/rooms_test EMULATOR target/modules
cargo budget badusb                             # which crates one is made of
cargo bundle                                    # the whole update, with them in the files for the card
OXIFLIPPER_NO_STORE=1 cargo modules --example script_test   # the same for the script engine
scripts/script-test/run.py target/thumbv7em-none-eabihf/release/examples/script_test EMULATOR
```

## To add a part

Their one list is `parts!` in [`firmware/modules`](../../firmware/modules/src/lib.rs). An area says there once its name and what its works are done with, and has a line for each of its parts: the number that `Area::code` knows it by, its file, and what does its works. An area in several parts gives all of them the same [ports](../../firmware/modules/src/ports), and each takes its own of it:

```rust
"badusb", badusb::Badusb, for<'p> BadusbPorts<'p> {
    0, "badusb.mod", |job| badusb::work(job.work, job.ports.files, job.ports.random, job.stop, &job.tell);
    1, "badusb-script.mod", |job| badusb::work_script(job.work, job.permit, job.ports.script(), job.held, job.stop, &mut job.change, &job.tell);
}
```

A new area also has a file in `ports`, a line in the `Cargo.toml` beside the list, and a package in [`firmware/parts`](../../firmware/parts) with the same name: that is one `Cargo.toml`, which names what the file in `ports` uses. What is forgotten there does not compile, or `cargo modules` says which part nobody makes. Nothing else has to know. The lines are checked against `Area::PARTS`. The tool, the budget and the update find the parts by themselves, and the firmware asks with `Listed::file_of`, which has nothing for an area whose code is in flash.

- **What the works are done with is behind `dyn`.** A part that is generic over a driver has that driver in it.
- **Each part names a function of its own,** which knows only the works of its own scenes. One function for all of them brings the code of all of them into each part, and the cut saved nothing.
- **An `if` around an `.await` cuts nothing.** The compiler keeps the code of every future that an `async` function may wait for, also where the condition is known to be false. The same `if` in a plain function does cut. So [`only!`](../../areas/nfc/src/part.rs) asks the future from a plain function, and what a part of NFC does not know stays out of it.
- **A job makes each long step where it stays.** `stage(..).await` makes the future of that stage on the stack, as large as it is, and copies it to its place, once more in each function around it. [`apart`](../../crates/ports/src/apart.rs) makes it in its place, and what made it is off the stack before the first poll. Its closure should hold one thing, such as `&mut self`, because what a future takes with it by value is copied all the same. Six jobs took 20 to 31 KB of the stack before, and now none takes more than 14 KB. `cargo budget --stack target/modules/at-0/PART` shows the deepest ways through a part.
- **What goes on without its screens is not in a part.** The beacon of Find works after a restart and with nothing open, so what sends it is in flash, with the next keys in the store of the device. What reads and writes its files is in the part, [and only there for a moment](areas.md#what-goes-on-without-its-area).
- **Memory that a work needs only for a moment is lent,** and as an `Option`: the 34 KB behind which an archive is unpacked, or a package checked, are more than a part could keep to itself. A part that has them beside it has to be smaller by as much, and the budget does not count that.

## A job that needs two parts

NFC has more families of cards than fit in one part, so its parts are cut twice: by what is done, and by the family of the card. Then what one person or program asked for once can take more than one of them. To be the card of a file, one part opens the file and says what is in it, and only then is it known which part can be that card. They cannot both be in memory.

So a job goes on in a second work. The area says with `Nature::is_one_job` that the screen that is on wants nothing but what was asked for, and the shell keeps who asked, where, and [how strong an effect](../../crates/ui/src/shell/job.rs) that was let have. Between the two it loads the part of the next one, as for any screen.

- **It is one job for whoever asked.** When a program asked by name, the next work has the number of the first. After `Told::Over`, whoever runs jobs asks `Shell::is_unfinished`, and answers with `Shell::found` once that is false. That is also after the part of the last screen came, because that part gives the answer.
- **Nobody is asked again, and nothing more is let.** The next work gets a permit for what the touch or the request was for, or for less. One that is stronger does not begin.
- **It ends with its screen.** Back, another screen, a problem and a part that does not come all end the job, and what is left of it never begins later. While the display shows `Opening`, nothing goes out.
- **Without its part the program hears that nothing was found,** and not why. The screen says why.

An area in which each thing fits in one part leaves `is_one_job` alone.

## The commands of the cable

The code of the commands of a radio would be in the flash a second time, beside what the screens load, and it is needed only while someone types. So [each family of them is a part](../../firmware/modules/src/commands.rs) too, with its words and its job: infrared and NFC in three each, 125 kHz in four, Sub-GHz in five, the copies of the settings that `update` makes, iButton, Bluetooth, the speaker and the pins. Their list is there and not in `parts!`, because no screen waits for them, and [one package](../../firmware/parts/commands/Cargo.toml) makes all of them. In the flash stay the names and the help, which need no card, and a [small door](../../crates/operations/src/calls.rs): start, next line, stop.

- **It is there only for its command.** A part comes when a line needs it. What it works with is free again before the next prompt, and its code goes as soon as anybody needs the memory. What the driver needs is with it, such as the rings of the DMA, so a cable that nobody types on costs nothing.
- **It is placed twice when the person is asked.** First it only reads the line, so that nobody is asked about something that makes no sense, and it has no driver yet. Then it goes, and the question gets the memory. After the yes it comes back and does it.
- **It takes nothing away.** When what is open leaves no room, the command says so, and asks to close that first. It never closes something itself, because the person has it open. Without a card, or without the file, the command says which of the two it is. The other commands go on without a card.
- **What works on a whole card leaves while it is worked on.** `nfc scanner`, `nfc dump` and `nfc emulate` take the drivers of the NFC screens, and even [one of those works](../../firmware/modules/src/card_works.rs) for one family of cards has no room beside a command. So they take turns. The command leaves what it knows on its [desk](../../crates/operations/src/nfc/files.rs) and goes, the part with the work comes, and the command comes back to say how that was. Ctrl+C and Back are heard meanwhile.
- **Who puts the drivers together for them comes from the card too.** Nobody needs that without the card that the commands are on. In the finished firmware it is a [piece](pieces.md) for [each radio](../../firmware/src/platform/commands/in_parts.rs), and not one for all, because the largest of these parts has no room beside the drivers of every radio.
- **What takes an archive apart is a part too.** It is no command: `storage extract` and the message of a program ask the same [`Unpacking`](../../crates/operations/src/unpacking.rs) for it, so it goes on beside one. Its code, its state and the 37 KB behind it are there for as long as an archive is open.
- **`update install` is no part.** As one it would bring all that reads a package a second time. Its job is in [`crates/operations`](../../crates/operations/src/updates.rs) like the others, and in the finished firmware it is a [piece](pieces.md), which has nothing twice that the flash has. With its stack and the 34 KB to read a package it takes about 80 KB, and while a cable is in use the arena had 94 KB free in the emulator.
- **`storage` and what else is asked about the device are no parts, and come and go in the same way.** They ask the firmware for too much to be lent it by name, so each is a [piece](pieces.md). Nobody else can have what they need, so the line is read and carried out without bringing them twice, and they stay for 300 ms, because a script sends one line after the other.
- **What has to work without a card is always there:** `help`, `!` and `device_info`, `info`, `log`, `power` with its restart, and `storage format`, which is for a card that nobody can read.
- **What stays set needs no part.** A pin that `gpio` set to an output is held by the firmware, and stays after its command.

A future that is given to an `async` function and pinned in it is in memory twice. The commands wait for the job and for Ctrl+C at the same time, and with `select` of `embassy-futures`, which takes them where they are, infrared went from 36,816 to 16,896 bytes of work, and 125 kHz from 24,400 to 8,512.

A future must also be built where it stays, because the arena has room for it and the stack may not. The compiler does that only when what the future captures is as aligned as the future: with four bytes less it puts the whole of it together on the stack and copies it, which was 14 KB for Sub-GHz, and it went over the end. So what a part's future captures is a reference, or a type that is aligned to eight, and [the door of the parts](../../firmware/modules/src/entry.rs) does not compile with less.

## How they are made

Each area is compiled into a static library of its own, and the linker takes each part out of that by its name. So another part costs the time to link it, a part has nothing of the others but what it uses too, and a change to one area makes only the parts of that one again. The packages in [`firmware/parts`](../../firmware/parts) have no source. All of them compile the one of `firmware/modules`, in which everything about an area is behind a feature with its name, and the firmware has that same crate with every area. They are packages and not only features of one, because cargo compiles the packages of one call beside each other, and features one after the other.

One rustc makes a library, on one processor, with up to 1 GB of memory for the largest. As many run beside each other as `CARGO_BUILD_JOBS` says, so set that on a computer with little memory. What all areas share, such as `design`, makes all of them again when it changes. [`tools/modules`](../../tools/modules/src/parts.rs) does not write again what is the same as before, so nothing that depends on it is built again. When it is asked for some areas only, it writes nothing that a firmware is made with: the number of a build comes from all parts.

The parts are made for size (`opt-level = "z"`), because they share the RAM with what is open and wait for a person. So is the firmware, which does not fit any other way.

**What each part would have once more is lent to it.** That is [what the compiler calls by itself](#the-script-engine), such as copying memory and a long division, and [what draws a screen](#what-may-cross). The end of a panic is one of the firmware too: a part is told whom to call before anything else in it runs.

## The script engine

Its modules are in [`firmware/script/src/bin`](../../firmware/script/src/bin), each compiled into a library of its own, so that it has nothing of another one. Each is one line that says what it brings: one of the two halves of the engine, what only some scripts use, or the [host of what a script asks for](scripts.md#what-a-script-asks-for-comes-with-it). No area is behind them, so they have a head of their own, and [`engine.rs`](../../firmware/src/engine.rs) puts them in memory. The JavaScript of its library goes in files of the same form, with code for the engine and not for the chip.

**What the compiler calls by itself is lent to them,** and to the parts of areas. These are copying, and arithmetic that the chip does not have, such as an `f64`. They have no state, so one of each is enough, and it is in flash. In a module there is a jump of 8 bytes in the place of each ([`lent.rs`](../../crates/modules/src/lent.rs)). The file has only the number of the function there, and the loader writes the address. `cargo modules` finds out which functions the modules want, and makes the firmware's list from that. Their names in that order are a part of the build that a module names in its header, so one that was made with another list is `OtherBuild`, and a number that is not in the list is `Changed`.

## Only from the same build

**The firmware has the first half of the SHA-256 of each module in its flash,** and what is on the card is compared with that. Two hundred parts make the other half 3 KB, and 128 bits are as many as the number of a build has. So `cargo modules` and `cargo bundle` make the modules first and then the firmware, in one go. A firmware that was built in any other way knows no module and refuses them all. This is what allows plain Rust types to cross. Rust does not promise how a type lies in memory, but one compiler with the same source always does it the same way, also when it optimizes for something else (**Assumed**: nothing in Rust's own documents says so of two builds, and the trial would show the opposite). So a crate whose types cross has no optional feature that changes one of them, because the two builds could choose differently. A signature instead of a hash would let a module be newer than the firmware, and would cost a stable C interface for everything that crosses.

A file begins with a mark, the number of its build and the version of the firmware that it was made with. The number comes from the hashes of all parts, so two builds that gave the same parts have the same one. On the card they are in `oxiflipper/parts`, with a list for whoever looks at a package: name, version, length and SHA-256.

| The answer | When |
| --- | --- |
| `OtherBuild` | The file is a module of another build. Its version comes with it, so that a screen can say which. |
| `Cut` | It ends too early. |
| `Changed` | Anything else about it is not as it was made, down to one bit. |
| `NoRoom` | What is open leaves too little memory. An area can also say so when it opens, because only then it is known what it holds. |
| `Unread` | The card gave an error, which comes with it. |
| `Unknown` | This firmware has no module of that name. |

What a person sees then, and how the files come back, is in [Update and recovery](update.md#the-parts-on-the-card).

Until every byte is right, nothing of the file runs, and after a refusal its memory is free. The hash is also there to find a mistake of a card. It does not keep out someone who can write to flash.

**While a module loads, everything else goes on.** The loader gives way after each 512 bytes, also when the file never makes it wait. To hash that many takes 20,000 instructions, so other work waits for well under a millisecond, however large the module is. Back can stop it there, and then its memory is free too.

**A module is not an app.** It is ours, so it is trusted, and runs with every right that the firmware has. An app of anybody runs in the [sandbox](sandbox.md).

## Memory

[`memory.x`](../../firmware/memory.x) gives the first 56 KB of RAM to what is always there, with the stack at their end. The other 136 KB are the arena, for modules and for what an open area holds, whether its code is in flash or not. Each thing stays where it is, because it has addresses of itself. What the person opens gets the lowest gap that it fits in. What works beside it, such as a serial port or the session of a program, gets the highest, so that what they leave free stays in one piece. Code that nobody uses any more stays for the next time, until other code comes, and the arena lets go of it by itself before it says to anybody that there is no gap. What the device does by itself, such as reading the settings of a card that came, waits until there is a gap for it, because a task would keep that memory for as long as the device is on. [What the border rests on](overview.md#decisions) says why it is there and not elsewhere.

**Nothing stays in the middle.** One small block there makes two rooms of one, and then nothing large opens until it goes. So what goes on while the person opens one thing after another is at neither of the two ends:

- What lasts and cannot move, because others have addresses of it, has the first 1,224 bytes to itself: the role at the cable, the 5 V and the beacon. The large ones start at the one end of that and the small ones at the other, so that no small one cuts the place of a large one. Of whatever joins them, `cargo budget --arena` says when it does not fit.
- What lasts and nobody has addresses of, such as the role of Bluetooth, is a [`Movable`](../../firmware/src/arena.rs). It goes up as soon as there is room over it. So do the rooms of the open areas, while no work has them.
- Code never comes above code that nobody uses, which would leave a hole.
- Whoever does a work cannot make room for it, and the shell can. So it keeps 48 KB in one piece for the works of what it opens: what is open under that makes room, and a work that still ends is waited for. The next work begins once all that closed has given its memory back.
- An app, a mod and a script take all that there is. So everything under them makes room, whatever is left.

**The last 3 KB of the arena are the stack of who writes down a crash.** Nothing goes on after that, so it costs no memory of its own, and whatever was there is lost. An app can have closed that memory with the protection, and DMA can still write a signal there, so [`crash.rs`](../../firmware/src/crash.rs) turns off the protection and every channel of DMA before it puts anything on that stack.

The arena is where it is so that the memory protection of the chip can cover it to the byte with two of its eight regions. A region is a power of two in size, starts at a multiple of it, and can leave out any of its eighths (**Read** in the ARMv7-M Architecture Reference Manual, B3.5). An app gets [its own two pieces](sandbox.md#how-it-is-kept-in) of the arena that way, and a module goes without. Regions 6 and 7 are of [`crash.rs`](../../firmware/src/crash.rs).

| Region | Size | Eighths that are left out | What it covers |
| --- | --- | --- | --- |
| `0x2000C000` | 16 KB | the first four | 8 KB, from `0x2000E000` |
| `0x20010000` | 64 KB | none | 64 KB, from `0x20010000` |
| `0x20020000` | 128 KB | the last four, which are the second core's | 64 KB, to `0x20030000` |

With three, the arena can start at any multiple of 2 KB from `0x2000C000` to `0x20010000`, and of 4 KB from there to `0x20018000`.

### The script engine takes turns

One half of [`crates/script`](../../crates/script/src/lib.rs) reads files, and the other runs what was read. Together they take more than 100 KB, so only one is in memory at a time. What stays is the block of the script, which is plain words without an address.

The half that reads is there twice, made from one source: for files in JavaScript, and for those in TypeScript, where it also has to know types to skip them. The one without types is 11.6 KB smaller, and a script gets that memory. Which one reads a file is in the end of its name, `.ts`, `.mts` or `.cts`. The language is a type parameter of the reader and not a feature of its crate, for the reason [above](#only-from-the-same-build). The place for the halves is as large as the first file of a script needs it, and a script in JavaScript can still load a file with types, which then has less memory to be read in.

If each half were loaded where there is room, the first one would leave two gaps when it goes, and none large enough for the other. So [`engine.rs`](../../firmware/src/engine.rs) takes one place for both and keeps it, and a module can be loaded into a place that is held already:

```text
| area | block of the script ................ | reader, and what it works in |    while files are read
| area | block | what the script needs ...... | runner                       |    while it runs
```

At first the block takes all that is left, because nobody knows how large the files are. When they are read, it gets smaller, and what the script needs beside it goes into the gap. That is the only thing here that changes its size, and it never moves.

When a script loads a file while it runs, the reader comes and the runner after it. If a half cannot be loaded, the block is as it was.

Most of what a list, a text or a typed array can do, all that `Object` has, iterators, promises, `RegExp`, `Date`, much of `Math`, and what writes JSON or makes texts of bytes are JavaScript of ours, in [files](../../crates/script/library) beside the engine. `cargo modules` compiles each of them with the reader of the engine, and the manifest has them like the modules. The runner does not know the names in them. When a script asks a list for something that it does not have, the code for lists is copied from the card into the block of the script, and the step begins again. No reader has to come for that, because the code has no address in it. This is for what calls a function of the script, where our JavaScript is as fast as a loop in the script. For a search in a list or a text it is not: each item takes about 5,000 instructions, so such a method belongs in the runner as soon as it has room.

The runner has to leave room for the script, so it may take 85 KB and no more, and what most scripts do without is in modules of its own. `script_regexp` reads and runs regular expressions, `script_curves` has the sine, the logarithms, the square root and the powers with a fraction, `script_tables` what finds a key in a `Map` or a `Set`, and `script_seldom` reads JSON and goes over the bytes of texts and buffers. Such a module comes when a script first uses it, and stands in the gap beside the block. When there is no gap for it, the block gets smaller by so much, and [what has nothing to do goes](scripts.md#what-a-script-asks-for-comes-with-it). Three of them work on the script itself, with the same code as the runner, so each also has a copy of the small functions that it needs: moving a part out only pays when it is large.

What the engine asks of the device by itself is chance, the time, and how far the clock of the place is ahead of UTC. The clock of the chip knows no zone, so today a host has to answer 0 there.

## How it is moved to where there is room

A module is linked as if it started at 0. The linker leaves a note for each address in it, and [`tools/modules`](../../tools/modules/src/lib.rs) turns these into a list of two bytes for most of them. While the list is read, the loader adds where the module is.

Nobody has to trust that this finds every address: the tool links each module a second time somewhere else, and the first one, moved there, has to be the same byte for byte. A kind of note or of section that it does not know, or a name that is not in the module, ends the build.

## What crosses

**Calls only go through pointers, and never to a name.** A module that uses a function of the firmware by its name does not get that function, but a copy of it. For plain code that only costs memory. For a `static` it is wrong: the waker of an interrupt, the count of who uses a clock, the queue of `embassy-time` or the logger would be there twice. So a module has no driver, no `embassy-time` and no `defmt`, and gets time, files and radios lent, as ports. A critical section it may have: on one core that is a register of the processor and no `static`, so two copies of the code keep out the same interrupts.

**A port is a trait that works behind `dyn`,** so what waits is a function that is asked again, `poll_*`. The author of an area never sees that, because beside each port are `async` functions that call it. The other ways were built once too, from two small modules that are gone, and then thrown away (bytes on the card):

| | Infrared | BadUSB |
| --- | --- | --- |
| `dyn`, with `poll` | 25,592 | 16,838 |
| A table of C functions | 25,618 | 16,828 |
| Generic over its drivers, and these do almost nothing | 25,712 | 16,862 |
| Generic, with the files of `crates/storage` | 46,952 | 38,332 |

The call itself costs the same everywhere. A generic one carries its drivers with it, and the table is `unsafe` for no gain.

**A wait with a driver in it is begun by the firmware.** The pins of a contact key are waited for with a timer and DMA, and the curve of the security key gives way to the other tasks again and again. A part that made such a wait would have the driver, or the curve and its table, in it. So it asks [`KeyPins`](../../firmware/modules/src/key_pins.rs) or [`Curve`](../../firmware/modules/src/login_chip.rs) for one, and gets a wait that has begun. The firmware makes it in [a block of the arena](../../firmware/src/wait_room.rs) with room for the largest one, which it takes before the part is there, so that nobody finds out in the middle that there is no memory. A part that stops waiting drops it, and with it the pin is free.

**The same goes for the antenna of NFC.** The driver of [`Near`](../../crates/ports/src/near.rs) does what is due in microseconds inside of its two waits, so a part that made one would have the driver in it. A part asks an [`Antenna`](../../firmware/modules/src/antenna.rs) for one instead, and gets a wait that has begun. The firmware [makes it](../../firmware/src/ports/antenna.rs) in a block of the arena with room for the larger of the two, 568 bytes, which it takes before the card is there. A part that stops waiting drops it, and the field is off. The tests of Bluetooth are lent to the commands of the cable in the same way. While the device is a card, the driver runs in its interrupt from the flash, and of the part only what the card says to a question is in the time of an answer.

**Code that more than one part needs can be a port too.** The fifty protocols of Sub-GHz are the largest piece of its area, and whatever listens, sends, opens a file or makes a remote needs them. So they stay in the firmware once, behind [`Codes`](../../crates/codes/src/codes.rs). What goes through it are values, and they and the files of the area are in the same crate, so an area cannot bring the protocols along by mistake. [`protocols/subghz`](../../protocols/subghz/src/engine.rs) is the port itself and not something behind it, so the recorded answers of Momentum go through the very code that the device has.

| With `opt-level = "z"` (December 2026) | Before | After |
| --- | --- | --- |
| The whole area, if it were one module | 346,692 | 303,116 |
| What it does while it listens | 100,856 | 78,940 |
| What it does to send what is saved | 83,896 | 62,816 |
| The protocols, in the flash of the firmware | | 50,944 |

To hear a pulse takes 2,503 instructions with the protocols at hand and 2,501 through the port. What they remember while they listen, 1,104 bytes, is made by whoever starts the job, so it is no `static`. A screen never asks them: what a protocol says about a code comes along with the code, from the work that found it.

What hears weather sensors, tires and pages is behind [`Ears`](../../crates/ears/src/lib.rs) for the same reason. It is 14,896 bytes in the flash of the firmware and 848 bytes beside the job, and what the area does while it listens went from 115,288 to 105,464 bytes with it. It is a port of its own because these are never sent, and few works listen for them.

**What hears and what writes it down are apart.** Each of them takes about half of what a part may. So a part of Sub-GHz that has another screen over the list only hears, and says to its state what the card does not have yet. The part of the list writes each code as it comes, and another one the sensors, the pages and what is saved by itself. That one is loaded when the listening ends, or after a quiet moment, because nobody listens while a part is loaded ([`settle.rs`](../../areas/subghz/src/job/settle.rs)). What waits is lost with the battery, and never for longer than ten minutes.

**A screen crosses as a [`View`](../../crates/design/src/view.rs),** lent to whoever draws it. What lays it out, and what draws letters, is large and always in the flash, so a part [borrows it](../../crates/design/src/lent.rs) through the canvas that it draws on. `design` has a feature for each side, `lends` and `borrows`, and neither changes a type.

**An area opens with its `Default`, and not from a constant.** A constant is in the file whole, with every zero of a list that is still empty. It was 4 KB of infrared.

**A module that panics restarts the device,** as any other code of ours. The report of the crash has its name and the address from its start, and `cargo crash` links it once more from the library of that build to say the function and the line: see [Hardware](hardware.md#what-outlives-a-restart). The module itself has none of that, because the paths of its files took up to 6 KB of the memory of each. What is only called when something is wrong comes first in a module, and the firmware knows how long that is, so it can tell who called it.

## What it costs

- **In flash:** the loader takes 3.3 KB, and what the firmware knows of a part some 55 bytes. 560 of them are the SHA-256 of `crates/hash`, which others use too. What it lends to the parts and to the script engine is 35 functions, and 4.9 KB of them are for `f64`, which nothing else in the firmware uses today. The list of their addresses is 140 bytes.
- **In time:** from OK to the first picture, 17 to 88 ms in the emulator: 44 for the computer, 75 for Bad USB, 88 for Pins, whose file has 99 KB. Two thirds of that is the hash, 38 instructions for each byte, and most of the rest is the way through the file system. An area that is not saved goes to the card first in 13 ms more. The emulator takes 16 ns for each instruction and no time for the card. **Assumed:** a real card adds about 25 ms for 99 KB at 32 MHz, and the chip some more for the wait states of its flash, so Pins would be close to the 150 ms after which the display says "Opening". Nobody has measured that.
- **In RAM:** Find takes 29,048 bytes, the list of Bad USB 71,920, and the largest one 94,824, which copies to and from a disk image. A work takes at most 1 to 11 KB more while it goes on, and those of the mods and of the lists of home 11,584 and 10,144, for all rows of a list at once. A part may take 96,000 of the arena, less when more is open beside it, and `cargo budget` stops at one that takes more. What each may take is in [`parts.rs`](../../tools/budget/src/parts.rs).
- **On the card:** the 34 parts of NFC take 2.8 MB, because the picture of a screen and the reader of a file are in each. Fewer and larger ones do not fit in memory.
- **To open it again** nothing is loaded while the part is still there, and its state is not in it but in the room of the area. Once it is gone it comes from the card anew, with nothing of before.
- **The script engine:** the reader takes 55.9 KB for JavaScript and 66.9 for TypeScript, with 16 more to work in, and the runner 79.8. In an arena of 136 KB a script has some 51 KB for its files while they are read, or 50 if it is in TypeScript. In a script that uses them, regular expressions take 18.6 KB more, the curves 17.6, `Map` and `Set` 8.3, and JSON with what else is there 20.5. For one file that a running script loads, both are loaded, which takes at least 184 ms, and then the card. A part of the library takes 6 ms at most, and then the card. It stays in the block of the script: 3.9 KB for lists, 2.3 for texts, 3.8 for `Object`, 2.7 for iterators, 4.5 for promises, 3.4 more for `async` generators and `for await`, and 5.6 for `RegExp`. What holds the place of the halves takes 1.5 KB of flash.
