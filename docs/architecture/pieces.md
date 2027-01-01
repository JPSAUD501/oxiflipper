# Pieces of the firmware that come from the card

A [part](modules.md) is a library of its own: the works of one area, compiled apart, and what it needs of the firmware is lent to it by name. That is right for an area, which has a clear edge. Much of the rest of the firmware is seldom needed too, and has no such edge: it calls the store, the card, the lock of the flash.

A **piece** is for that. It is compiled with the firmware, as the same program, and cut out after that. It is a file on the card, comes into the [arena](overview.md) for one errand, calls the functions in the flash directly where they are, and its memory is free again when the errand is over.

```sh
cargo cut --example theme_test      # the program and the files of its pieces, in target/cut/theme_test
cargo cut --whole                   # the finished firmware, only to count
```

The first one is the theme: reading one from the card and writing it into the flash. What is always there only waits for somebody who chooses another.

**No firmware for a person has one yet.** `cargo firmware`, `cargo bundle` and the package for an update know nothing of pieces. A program with a piece that was built by them has the gate and not the file: it says that the code cannot be used, and goes on.

## To make one

```rust
struct Theme;

piece!(Theme, "theme.piece", owns "crates/theme/src/old.rs" "crates/theme/src/wardrobe/take.rs");

// SAFETY: what stays is in the wardrobe: a name, numbers and wakers, which are of the executor.
unsafe impl Piece for Theme {
    type Job<'j> = Job<'j>;
    type Done = Result<(), Unused>;

    async fn perform(job: Self::Job<'_>) -> Self::Done { .. }
}

let code = load::<Theme>(arena, keeper).await?;
code.perform(job).await
```

The task keeps the waiting and the errand keeps the work. [`load`](../../firmware/src/piece.rs) is the only one that gives a `Loaded<Theme>`, and only that runs it, so nobody can call it without having it. What an errand takes while it goes on, its future, is in the same block of the arena, right behind its code, and not in the task.

What it asks of whoever writes it:

- **Nothing that it leaves behind leads into it.** A text between quotes, a table, a function and a `dyn` of a type that only the piece has are all in the piece. `Done` has to be [`Stays`](../../crates/stays/src/lib.rs), so a reason is an `enum`, and its words are in the flash. What goes out through a reference in the job the compiler cannot see, which is why the `impl` is `unsafe`: its comment says what stays.
- **No `static` of its own.** It would be gone with the piece. What an interrupt writes to is in the firmware. `cargo cut` refuses one that only the piece knows.
- **There may be no room, and no card.** `load` says which it was. An errand that nobody waits for tries again later, and one that a person waits for says it on the screen.
- **When the card goes, it goes on.** It is in memory whole before it starts, and was compared with its SHA-256. What it does with the card fails as it always did.
- **Dropping it is fine at any moment,** as for any future. The errand goes first and its code after it.

What a screen, a key, the lock or a radio needs at once stays in the flash, and so does what has to work without a card: to find a card, to say that a part is missing, and to repair that.

### What a piece owns

`owns` names the files whose code is for the piece alone. This is what keeps it out. Without it, one call from somewhere else would bring all of it back into the flash, and nothing would look wrong: everything works, and the firmware is larger.

Name files that do things. One with types that others have too is no good, because comparing two of them is code of that file, and so is one that only mostly belongs to it. Then put what is only for the piece in a file of its own, as `take.rs` is. A piece whose code somebody else still has in the flash owns nothing, and is small for as long as that is so.

## What `cargo cut` refuses

- **A way past the gate:** the firmware has code of a file that a piece owns. It says which function, and who calls it. Also what the compiler wrote into another function is found, by the lines that it has for a debugger.
- **A `static` that is written to,** with its name.
- **A piece in a piece:** it has code of a file that another one owns. Whoever needs both asks for one after the other.
- **A piece that is not the same wherever it is:** each is linked at two addresses, and one moved to the other has to be the other, to the byte.
- **A firmware that is not the one that the pieces were linked against.** The last link has to be the first, but for the places that were filled in.

After that it prints, for each piece, its size, how many functions of the flash it calls, and **who in the firmware asks for it**. Read that list: a piece that is asked for on each key belongs in the flash.

## How they are made

`cargo` compiles the program once, into one object, and calls `cargo cut` as the linker. The head of a piece is a `static` that nobody leads to, so the linker leaves out all that only the piece needs, by its own rules. No list says what is in a piece.

Then each piece is linked from the same object, in which everything that the firmware has is an address. What is left to link is what the firmware does not have. So a piece never has something twice that is in the flash, and a function that two pieces need and the firmware does not is in both files.

The files are as those of the [parts](modules.md), and the same loader reads them. Their build is the SHA-256 of the firmware and of all pieces together. The flash has for each its name, its size and its SHA-256, 60 bytes, and the build once. So a piece of another build is refused before it is read to its end. One that is damaged or cut is refused after that, and does not run.

## Drivers that only one area uses

The coil of 125 kHz, the contact of a key, what reads doors, chips and serial ports on the header, and the hardware tests are in [`sets.rs`](../../firmware/src/platform/sets.rs) and [`commands.rs`](../../firmware/src/platform/commands.rs). Each set comes beside the part of its area for one work and goes with it. What is done with a set comes as a `dyn`, so a screen and a command of the cable have the same piece.

- **An interrupt stays in the flash, and what it runs does not.** The flash has the handler and a [`Slot`](../../firmware/src/interrupts.rs): which function, and on what. The driver fills it, and its `Drop` empties it with the interrupts off. An errand is dropped before its code, so this holds for Back, an error and a card that was pulled out alike, and so do the pins, the coil and the timers, which give themselves back when they are dropped.
- **What counts in microseconds is done by timers and DMA,** or is short. The coil has 32 ms in its rings. The slots of 1-Wire are made by a timer when we are the reader. When we are the key an interrupt answers each slot: in the emulator 1.6 µs after the line fell, and at overdrive the reader looks after 2. How much slower the chip is with code in the arena only a device can show.
- **What the device is on the cable now and then,** such as a disk or a keyboard, is a piece too: [`AtCable`](../../firmware/src/platform/at_cable.rs) brings it each time that the cable begins with it. While there is no room it says so, and tries again each second.

## What was seen

In the emulator, with [`theme_test.rs`](../../firmware/examples/theme_test.rs) and its [script](../../scripts/theme-test/run.py), and not on a device:

- The theme is written by code at two different addresses, and after each time the arena has as much free as before.
- The card is pulled out before its code is read, while it is, and while it runs. The screens have our letters until the card is back, and then the chosen theme.
- Of a file of another build, one with one bit that is another one, one that ends too early and one that is missing, nothing runs.
- A key that goes down while a piece is read gets its picture as fast as any other: [`look-test`](../../scripts/look-test/run.py).

An emulator has no caches and no wait for the flash as the chip has, so how fast code is that lies in memory is **Assumed** here. The chip fetches it over the system bus, without the cache of the flash (**Read** in the reference manual). After the code is written the loader waits for the writes to end, as it does for a part.

## What is not done

- The update does not bring the files, so `cargo bundle` and the updater have to learn of them before a firmware for a person has a piece.
- `cargo crash` names a function in the flash. An address in the arena is of a part or of a piece, and the record of a crash says which one and where it was. The piece with its names is in `target/cut/NAME/made`, and nobody looks there yet.
- A probe sees no messages of a piece that the firmware does not have too. Such a piece fails to link.
