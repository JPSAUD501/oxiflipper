# Modules

A module is a part of our own firmware that lies on the SD card and is put in memory while someone uses it, because not all of our code fits in flash ([why](overview.md#decisions)). This page is about how it gets there and what may cross between it and the firmware.

The module of an area is one of its [parts](areas.md#parts). Loading them runs in the [emulator](emulator.md), and was never tried on a device. The firmware loads the parts of every area that is begun from the card ([`list`](../../firmware/modules/src/lib.rs)). Home, settings and whatever helps after a failure stay in the flash, so a device without a card always has those.

## How to use it

```sh
cargo modules                                   # makes all of them, and prints what each takes
cargo modules --example module_test             # also a firmware that can load these, and no others
scripts/module-test/run.py target/thumbv7em-none-eabihf/release/examples/module_test EMULATOR
cargo modules --example rooms_test --features oxiflipper-firmware/begun   # the shell, with all of them on a card
scripts/rooms-test/run.py target/thumbv7em-none-eabihf/release/examples/rooms_test EMULATOR target/modules
cargo budget badusb                             # which crates one is made of
cargo bundle                                    # the whole update, with them in the files for the card
```

## To add a part

Their one list is `parts!` in [`firmware/modules`](../../firmware/modules/src/lib.rs). An area says there once what its works are done with, and has a line for each of its parts: the number that `Area::code` knows it by, its file, and what does its works. With Pins in two parts it would be this:

```rust
Pins, for<'p> pins::Parts<'p> {
    0, "pins.mod", |job| pins::work(job.work, job.ports, job.held, job.stop, &job.tell);
    1, "pins-bus.mod", |job| pins::work_bus(job.work, job.ports, job.held, job.stop, &job.tell);
}
```

A new area also goes in the `Cargo.toml` beside it, and nothing else has to know. The lines are checked against `Area::PARTS`. The tool, the budget and the update find the parts by themselves, and the firmware asks with `Listed::of`, which has nothing for an area whose code is in flash.

- **What the works are done with is behind `dyn`.** A part that is generic over a driver has that driver in it.
- **Each part names a function of its own,** which knows only the works of its own scenes. One function for all of them brings the code of all of them into each part, and the cut saved nothing.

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

Until every byte is right, nothing of the file runs, and after a refusal its memory is free. The hash is also there to find a mistake of a card. It does not keep out someone who can write to flash.

**While a module loads, everything else goes on.** The loader gives way after each 512 bytes, also when the file never makes it wait. To hash that many takes 20,000 instructions, so other work waits for well under a millisecond, however large the module is. Back can stop it there, and then its memory is free too.

**A module is not an app.** It is ours, so it is trusted, and runs with every right that the firmware has. An app of anybody runs in the [sandbox](sandbox.md).

## Memory

[`memory.x`](../../firmware/memory.x) gives the first 80 KB of RAM to what is always there, with the stack at their end. The other 112 KB are the arena, for modules and for what an open area holds, whether its code is in flash or not. Each thing gets the lowest gap that it fits in and stays there, because it has addresses of itself. Today what is always there takes 46 KB without the stack, and 22 of them are the shell with the first screen and room for the areas that show today. The deepest that the stack gets is while the shell is made, because it is there once more until it is in its place. When the shell holds only the areas that are open, the arena gets 24 KB of this back.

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

**A port is a trait that works behind `dyn`,** so what waits is a function that is asked again, `poll_*`. The author of an area never sees that, because beside each port are `async` functions that call it. The other ways were built once too, from two small modules that are gone, and then thrown away (bytes on the card):

| | Infrared | BadUSB |
| --- | --- | --- |
| `dyn`, with `poll` | 25,592 | 16,838 |
| A table of C functions | 25,618 | 16,828 |
| Generic over its drivers, and these do almost nothing | 25,712 | 16,862 |
| Generic, with the files of `crates/storage` | 46,952 | 38,332 |

The call itself costs the same everywhere. A generic one carries its drivers with it, and the table is `unsafe` for no gain.

**A screen crosses as a [`View`](../../crates/design/src/view.rs),** lent to whoever draws it. A module that draws by itself has a copy of all that `design` can draw: 70,000 bytes more.

**An area opens with its `Default`, and not from a constant.** A constant is in the file whole, with every zero of a list that is still empty. It was 4 KB of infrared.

**A module that panics restarts the device,** as any other code of ours. The report of the crash has the file and the line in the module, without the message: the code that puts one together would be in each module.

## What it costs

- **In flash:** the loader takes 3.3 KB, and what the firmware knows of a part some 90 bytes. 560 of them are the SHA-256 of `crates/hash`, which others use too.
- **In time:** from OK to the first picture, 17 to 88 ms in the emulator: 44 for the computer, 75 for Bad USB, 88 for Pins, whose file has 99 KB. Two thirds of that is the hash, 38 instructions for each byte, and most of the rest is the way through the file system. An area that is not saved goes to the card first in 13 ms more. The emulator takes 16 ns for each instruction and no time for the card. **Assumed:** a real card adds about 25 ms for 99 KB at 32 MHz, and the chip some more for the wait states of its flash, so Pins would be close to the 150 ms after which the display says "Opening". Nobody has measured that.
- **In RAM:** Bad USB takes 84,488 bytes and Pins 95,096. A work takes 3,136 and 2,080 more while it goes on. With 112 KB of arena, `cargo budget` finds both too large: a part may take 71,424.
- **To open it again** nothing is loaded while the part is still there, and its state is not in it but in the room of the area. Once it is gone it comes from the card anew, with nothing of before.
