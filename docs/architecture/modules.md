# Modules

A module is a part of our own firmware that lies on the SD card and is put in memory while someone uses it, because not all of our code fits in flash ([why](overview.md#decisions)). This page is about how it gets there and what may cross between it and the firmware.

The module of an area is one of its [parts](areas.md#parts). Loading them runs in the [emulator](emulator.md), and was never tried on a device. The firmware that a person gets loads none yet, because nobody joined the loader and the card in it. Bad USB and Pins are made as modules, each in two parts, and NFC in 34.

## How to use it

```sh
cargo modules                                   # makes all of them, and prints what each takes
cargo modules --example module_test             # also a firmware that can load these, and no others
scripts/module-test/run.py target/thumbv7em-none-eabihf/release/examples/module_test EMULATOR
cargo budget badusb                             # which crates one is made of
cargo bundle                                    # the whole update, with them in the files for the card
```

## To add a part

Their one list is `parts!` in [`firmware/modules`](../../firmware/modules/src/lib.rs). An area says there once what its works are done with, and has a line for each of its parts: the number that `Area::code` knows it by, its file, and what does its works. An area in several parts gives all of them the same [ports](../../firmware/modules/src/ports.rs), and each takes its own of it:

```rust
Badusb, for<'p> BadusbPorts<'p> {
    0, "badusb.mod", |job| badusb::work(job.work, job.ports.files, job.ports.random, job.stop, &job.tell);
    1, "badusb-script.mod", |job| badusb::work_script(job.work, job.permit, job.ports.script(), job.held, job.stop, &mut || (job.change)(), &job.tell);
}
```

A new area also goes in the `Cargo.toml` beside it, and nothing else has to know. The lines are checked against `Area::PARTS`. The tool, the budget and the update find the parts by themselves, and the firmware asks with `Listed::of`, which has nothing for an area whose code is in flash.

- **What the works are done with is behind `dyn`.** A part that is generic over a driver has that driver in it.
- **Each part names a function of its own,** which knows only the works of its own scenes. One function for all of them brings the code of all of them into each part, and the cut saved nothing.
- **An `if` around an `.await` cuts nothing.** The compiler keeps the code of every future that an `async` function may wait for, also where the condition is known to be false. The same `if` in a plain function does cut. So [`only!`](../../areas/nfc/src/part.rs) asks the future from a plain function, and what a part of NFC does not know stays out of it.

## A job that needs two parts

NFC has more families of cards than fit in one part, so its parts are cut twice: by what is done, and by the family of the card. Then what one person or program asked for once can take more than one of them. To be the card of a file, one part opens the file and says what is in it, and only then is it known which part can be that card. They cannot both be in memory.

So a job goes on in a second work. The area says with `Nature::is_one_job` that the screen that is on wants nothing but what was asked for, and the shell keeps who asked, where, and [how strong an effect](../../crates/ui/src/shell/job.rs) that was let have. Between the two it loads the part of the next one, as for any screen.

- **It is one job for whoever asked.** When a program asked by name, the next work has the number of the first. After `Told::Over`, whoever runs jobs asks `Shell::is_unfinished`, and answers with `Shell::found` once that is false. That is also after the part of the last screen came, because that part gives the answer.
- **Nobody is asked again, and nothing more is let.** The next work gets a permit for what the touch or the request was for, or for less. One that is stronger does not begin.
- **It ends with its screen.** Back, another screen, a problem and a part that does not come all end the job, and what is left of it never begins later. While the display shows `Opening`, nothing goes out.
- **Without its part the program hears that nothing was found,** and not why. The screen says why.

An area in which each thing fits in one part leaves `is_one_job` alone.

## How they are made

All parts are compiled once, into one static library, and the linker takes each out of it by its name. So another part costs the time to link it, and a part has nothing of the others but what it uses too. [`tools/modules`](../../tools/modules/src/parts.rs) links them at the same time, and does not write again what is the same as before, so nothing that depends on it is built again. They are made smaller than the firmware (`opt-level = "z"`), because they share the RAM with what is open and wait for a person.

## Only from the same build

**The firmware has the SHA-256 of each module in its flash,** and what is on the card is compared with that. So `cargo modules` and `cargo bundle` make the modules first and then the firmware, in one go. A firmware that was built in any other way knows no module and refuses them all. This is what allows plain Rust types to cross. Rust does not promise how a type lies in memory, but one compiler with the same source always does it the same way, also when it optimizes for something else (**Assumed**: nothing in Rust's own documents says so of two builds, and the trial would show the opposite). So a crate whose types cross has no optional features, because the two builds could choose them differently. A signature instead of a hash would let a module be newer than the firmware, and would cost a stable C interface for everything that crosses.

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

**While a module loads, everything else goes on.** The loader gives way after each 512 bytes, also when the file never makes it wait. To hash that many takes 50,000 instructions, so other work waits for about a millisecond at most, however large the module is. Back can stop it there, and then its memory is free too.

**A module is not an app.** It is ours, so it is trusted, and runs with every right that the firmware has. An app of anybody runs in the [sandbox](sandbox.md).

## Memory

[`memory.x`](../../firmware/memory.x) gives the first 56 KB of RAM to what is always there, with the stack at their end. The other 136 KB are the arena, for modules and for what an open area holds, whether its code is in flash or not. Each thing stays where it is, because it has addresses of itself. What the person opens gets the lowest gap that it fits in. What works beside it, such as a serial port or the session of a program, gets the highest, so that what they leave free stays in one piece. [What the border rests on](overview.md#decisions) says why it is there and not elsewhere.

**The last 3 KB of the arena are the stack of who writes down a crash.** Nothing goes on after that, so it costs no memory of its own, and whatever was there is lost. An app can have closed that memory with the protection, and DMA can still write a signal there, so [`crash.rs`](../../firmware/src/crash.rs) turns off the protection and every channel of DMA before it puts anything on that stack.

The arena is where it is so that the memory protection of the chip can cover it to the byte with two of its eight regions. A region is a power of two in size, starts at a multiple of it, and can leave out any of its eighths (**Read** in the ARMv7-M Architecture Reference Manual, B3.5). An app gets [its own two pieces](sandbox.md#how-it-is-kept-in) of the arena that way, and a module goes without. Regions 6 and 7 are of [`crash.rs`](../../firmware/src/crash.rs).

| Region | Size | Eighths that are left out | What it covers |
| --- | --- | --- | --- |
| `0x2000C000` | 16 KB | the first four | 8 KB, from `0x2000E000` |
| `0x20010000` | 64 KB | none | 64 KB, from `0x20010000` |
| `0x20020000` | 128 KB | the last four, which are the second core's | 64 KB, to `0x20030000` |

With three, the arena can start at any multiple of 2 KB from `0x2000C000` to `0x20010000`, and of 4 KB from there to `0x20018000`.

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

**The same goes for the antenna of NFC.** The driver of [`Near`](../../crates/ports/src/near.rs) does what is due in microseconds inside of its two waits, so a part that made one would have the driver in it. A part asks an [`Antenna`](../../firmware/modules/src/ports.rs) for one instead, and gets a wait that has begun. The firmware [makes it](../../firmware/src/ports/antenna.rs) in a block of the arena with room for the larger of the two, 568 bytes, which it takes before the card is there. A part that stops waiting drops it, and the field is off. While the device is a card, the driver runs in its interrupt from the flash, and of the part only what the card says to a question is in the time of an answer.

**Code that more than one part needs can be a port too.** The fifty protocols of Sub-GHz are the largest piece of its area, and whatever listens, sends, opens a file or makes a remote needs them. So they stay in the firmware once, behind [`Codes`](../../crates/codes/src/codes.rs). What goes through it are values, and they and the files of the area are in the same crate, so an area cannot bring the protocols along by mistake. [`protocols/subghz`](../../protocols/subghz/src/engine.rs) is the port itself and not something behind it, so the recorded answers of Momentum go through the very code that the device has.

| With `opt-level = "z"` (December 2026) | Before | After |
| --- | --- | --- |
| The whole area, if it were one module | 346,692 | 303,116 |
| What it does while it listens | 100,856 | 78,940 |
| What it does to send what is saved | 83,896 | 62,816 |
| The protocols, in the flash of the firmware | | 50,944 |

To hear a pulse takes 2,503 instructions with the protocols at hand and 2,501 through the port. What they remember while they listen, 1,104 bytes, is made by whoever starts the job, so it is no `static`. A screen never asks them: what a protocol says about a code comes along with the code, from the work that found it.

What hears weather sensors, tires and pages is behind [`Ears`](../../crates/ears/src/lib.rs) for the same reason. It is 14,896 bytes in the flash of the firmware and 848 bytes beside the job, and what the area does while it listens went from 115,288 to 105,464 bytes with it. It is a port of its own because these are never sent, and few works listen for them.

**A screen crosses as a [`View`](../../crates/design/src/view.rs),** lent to whoever draws it. A module that draws by itself has a copy of all that `design` can draw: 70,000 bytes more.

**An area opens with its `Default`, and not from a constant.** A constant is in the file whole, with every zero of a list that is still empty. It was 4 KB of infrared.

**A module that panics restarts the device,** as any other code of ours. The report of the crash has the file and the line in the module, without the message: the code that puts one together would be in each module.

## What it costs

- **In flash:** the loader takes 3.3 KB, and what the firmware knows of a part some 90 bytes. 560 of them are the SHA-256 of `crates/hash`, which others use too.
- **In time:** 100 instructions for each byte, so at least 130 ms on the chip for Bad USB, and then the card, which nobody has measured.
- **In RAM:** the list of Bad USB takes 69,160 bytes and a script 74,240, the pins alone 60,288 and what is wired to them 85,840. Those of NFC take from 36,088 to 93,968. A work takes at most 4,312 more while it goes on. A part may take 96,000 of the arena, and `cargo budget` stops at one that takes more.
- **On the card:** the 34 parts of NFC take 2.8 MB, because the picture of a screen and the reader of a file are in each. Fewer and larger ones do not fit in memory.
- **To open it again** nothing is loaded while the part is still there, and its state is not in it but in the room of the area. Once it is gone it comes from the card anew, with nothing of before.
