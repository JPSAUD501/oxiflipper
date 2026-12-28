# Modules

A module is a part of our own firmware that lies on the SD card and is put in memory while someone uses it, because not all of our code fits in flash ([why](overview.md#decisions)). This page is about how it gets there and what may cross between it and the firmware.

It runs in the [emulator](emulator.md), and was never tried on a device. The firmware that a person gets loads nothing yet: the driver of the card is not there. The two modules that exist, infrared and BadUSB, are for the trial.

## How to use it

```sh
cargo modules                                   # makes them, and prints what each takes
cargo modules --example module_test             # also a firmware that can load these, and no others
scripts/module-test/run.py target/thumbv7em-none-eabihf/release/examples/module_test EMULATOR
```

A module is a file in [`firmware/modules/src/bin`](../../firmware/modules/src/bin) with one line, which names an area. The files for the card end up in `target/modules`.

## Only from the same build

**The firmware has the SHA-256 of each module in its flash,** and what is on the card is compared with that. So `cargo modules` makes the modules first and then the firmware, in one go. A firmware that was built in any other way knows no module and refuses them all. This is what allows plain Rust types to cross. Rust does not promise how a type lies in memory, but one compiler with the same source and settings always does it the same way (**Assumed**: nothing in Rust's own documents says so of two builds, and the trial would show the opposite). So a crate whose types cross has no optional features, because the two builds could choose them differently. A signature instead of a hash would let a module be newer than the firmware, and would cost a stable C interface for everything that crosses.

| The answer | When |
| --- | --- |
| `OtherBuild` | The file is a module, of another build. |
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

[`memory.x`](../../firmware/memory.x) gives the first 80 KB of RAM to what is always there, with the stack at their end. The other 112 KB are the arena, for modules and for what an open area holds, whether its code is in flash or not. Each thing gets the lowest gap that it fits in and stays there, because it has addresses of itself. Today what is always there takes 51 KB without the stack, and 22 of them are the shell with the first screen and room for the areas that are open. The deepest that the stack gets is while the shell is made, because it is there once more until it is in its place.

**The last 3 KB of the arena are the stack of who writes down a crash.** Nothing goes on after that, so it costs no memory of its own, and whatever was there is lost. An app can have closed that memory with the protection, and DMA can still write a signal there, so [`crash.rs`](../../firmware/src/crash.rs) turns off the protection and every channel of DMA before it puts anything on that stack.

The arena is where it is so that the memory protection of the chip can cover it to the byte with two of its eight regions. A region is a power of two in size, starts at a multiple of it, and can leave out any of its eighths (**Read** in the ARMv7-M Architecture Reference Manual, B3.5). An app gets [its own two pieces](sandbox.md#how-it-is-kept-in) of the arena that way, and a module goes without. Regions 6 and 7 are of [`crash.rs`](../../firmware/src/crash.rs).

| Region | Size | Eighths that are left out | What it covers |
| --- | --- | --- | --- |
| `0x20010000` | 64 KB | the first two | 48 KB, from `0x20014000` |
| `0x20020000` | 128 KB | the last four, which are the second core's | 64 KB, to `0x20030000` |

With three, the arena can start at any multiple of 2 KB from `0x2000C000` to `0x20010000`, and of 4 KB from there to `0x20018000`.

## How it is moved to where there is room

A module is linked as if it started at 0. The linker leaves a note for each address in it, and [`tools/modules`](../../tools/modules/src/lib.rs) turns these into a list of two bytes for most of them. While the list is read, the loader adds where the module is.

Nobody has to trust that this finds every address: the tool links each module a second time somewhere else, and the first one, moved there, has to be the same byte for byte. A kind of note or of section that it does not know, or a name that is not in the module, ends the build.

## What crosses

**Calls only go through pointers, and never to a name.** A module that uses a function of the firmware by its name does not get that function, but a copy of it. For plain code that only costs memory. For a `static` it is wrong: the waker of an interrupt, the count of who uses a clock, the queue of `embassy-time` or the logger would be there twice. So a module has no driver, no `embassy-time`, no `defmt` and no critical section of its own, and gets time, files and radios lent, as ports.

**A port is a trait that works behind `dyn`,** so what waits is a function that is asked again, `poll_*`. The author of an area never sees that, because beside each port are `async` functions that call it. The other ways were built once too, from the same two areas, and then thrown away (bytes on the card):

| | Infrared | BadUSB |
| --- | --- | --- |
| `dyn`, with `poll` | 25,592 | 16,838 |
| A table of C functions | 25,618 | 16,828 |
| Generic over its drivers, and these do almost nothing | 25,712 | 16,862 |
| Generic, with the files of `crates/storage` | 46,952 | 38,332 |

The call itself costs the same everywhere. A generic one carries its drivers with it, and the table is `unsafe` for no gain.

**A wait with a driver in it is begun by the firmware.** The pins of a contact key are waited for with a timer and DMA, and the curve of the security key gives way to the other tasks again and again. A part that made such a wait would have the driver, or the curve and its table, in it. So it asks [`KeyPins`](../../firmware/modules/src/key_pins.rs) or [`Curve`](../../firmware/modules/src/login_chip.rs) for one, and gets a wait that has begun. The firmware makes it in [a block of the arena](../../firmware/src/wait_room.rs) with room for the largest one, which it takes before the part is there, so that nobody finds out in the middle that there is no memory. A part that stops waiting drops it, and with it the pin is free.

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

- **In flash:** the loader takes 3,352 bytes. 642 of them are the SHA-256 of `crates/hash`, which others use too.
- **In time:** 2.5 million instructions for infrared, so at least 40 ms on the chip, and then the card, which nobody has measured.
- **In RAM:** infrared takes 25 KB for itself and 10 KB for what it holds while it is open. BadUSB takes 16 KB and less than 1.
- **To open it again** it is loaded again, because the first time changed its data.
