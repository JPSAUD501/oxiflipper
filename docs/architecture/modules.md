# Modules

A module is a part of our own firmware that lies on the SD card and is put in memory while someone uses it, because not all of our code fits in flash ([why](overview.md#decisions)). This page is about how it gets there and what may cross between it and the firmware.

It runs in the [emulator](emulator.md), and was never tried on a device. The firmware that a person gets loads nothing yet: the driver of the card is not there. The modules that exist, infrared, BadUSB and those of the script engine, are for trials.

## How to use it

```sh
cargo modules                                   # makes them, and prints what each takes
cargo modules --example module_test             # also a firmware that can load these, and no others
scripts/module-test/run.py target/thumbv7em-none-eabihf/release/examples/module_test EMULATOR
cargo modules --example script_test             # the same for the script engine
scripts/script-test/run.py target/thumbv7em-none-eabihf/release/examples/script_test EMULATOR
```

A module is a file in [`firmware/modules/src/bin`](../../firmware/modules/src/bin) with one line, which says what it brings: an area, or a piece of the script engine. The files for the card end up in `target/modules`.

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

The runner has to leave room for the script, so it may take 85 KB and no more, and what most scripts do without is in modules of its own. `script_regexp` reads and runs regular expressions, `script_curves` has the sine, the logarithms, the square root and the powers with a fraction, `script_tables` what finds a key in a `Map` or a `Set`, and `script_seldom` reads JSON and goes over the bytes of texts and buffers. Such a module comes when a script first uses it, and stands in the gap beside the block until the script ends. When there is no gap for it, the block gets smaller by so much, and a script that uses all of its memory ends with an error instead. Three of them work on the script itself, with the same code as the runner, so each also has a copy of the small functions that it needs: moving a part out only pays when it is large.

What the engine asks of the device by itself is chance, the time, and how far the clock of the place is ahead of UTC. The clock of the chip knows no zone, so today a host has to answer 0 there.

## How it is moved to where there is room

A module is linked as if it started at 0. The linker leaves a note for each address in it, and [`tools/modules`](../../tools/modules/src/lib.rs) turns these into a list of two bytes for most of them. While the list is read, the loader adds where the module is.

Nobody has to trust that this finds every address: the tool links each module a second time somewhere else, and the first one, moved there, has to be the same byte for byte. A kind of note or of section that it does not know, or a name that is not in the module, ends the build.

## What crosses

**Calls only go through pointers, and never to a name.** A module that uses a function of the firmware by its name does not get that function, but a copy of it. For plain code that only costs memory. For a `static` it is wrong: the waker of an interrupt, the count of who uses a clock, the queue of `embassy-time` or the logger would be there twice. So a module has no driver, no `embassy-time`, no `defmt` and no critical section of its own, and gets time, files and radios lent, as ports.

**What the compiler calls by itself is lent.** These are copying, and arithmetic that the chip does not have, such as an `f64`. They have no state, so one of each is enough, and it is in flash. In a module there is a jump of 8 bytes in the place of each ([`lent.rs`](../../firmware/modules/src/lent.rs)). The file has only the number of the function there, and the loader writes the address. `cargo modules` finds out which functions the modules want, and makes the firmware's list from that. Their names in that order are a part of the build that a module names in its header, so one that was made with another list is `OtherBuild`, and a number that is not in the list is `Changed`.

**A port is a trait that works behind `dyn`,** so what waits is a function that is asked again, `poll_*`. The author of an area never sees that, because beside each port are `async` functions that call it. The other ways were built once too, from the same two areas, and then thrown away (bytes on the card):

| | Infrared | BadUSB |
| --- | --- | --- |
| `dyn`, with `poll` | 25,592 | 16,838 |
| A table of C functions | 25,618 | 16,828 |
| Generic over its drivers, and these do almost nothing | 25,712 | 16,862 |
| Generic, with the files of `crates/storage` | 46,952 | 38,332 |

The call itself costs the same everywhere. A generic one carries its drivers with it, and the table is `unsafe` for no gain.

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

- **In flash:** the loader takes 3,352 bytes. 642 of them are the SHA-256 of `crates/hash`, which others use too. What it lends is 31 functions, and 4.9 KB of them are for `f64`, which nothing else in the firmware uses today. The list of their addresses is 124 bytes.
- **In time:** 2.5 million instructions for infrared, so at least 40 ms on the chip, and then the card, which nobody has measured.
- **In RAM:** infrared takes 25 KB for itself and 10 KB for what it holds while it is open. BadUSB takes 16 KB and less than 1.
- **To open it again** it is loaded again, because the first time changed its data.
- **The script engine:** the reader takes 58.8 KB for JavaScript and 70.2 for TypeScript, with 16 more to work in, and the runner 84.8. In an arena of 136 KB a script has 48.5 KB for its files while they are read, or 47.0 if it is in TypeScript. In a script that uses them, regular expressions take 19.6 KB more, the curves 14.6, `Map` and `Set` 8.6, and JSON with what else is there 21.7. For one file that a running script loads, both are loaded, which takes at least 184 ms, and then the card. A part of the library takes 6 ms at most, and then the card. It stays in the block of the script: 3.9 KB for lists, 2.3 for texts, 3.8 for `Object`, 2.7 for iterators, 4.5 for promises, 3.4 more for `async` generators and `for await`, and 5.6 for `RegExp`. What holds the place of the halves takes 1.5 KB of flash.
