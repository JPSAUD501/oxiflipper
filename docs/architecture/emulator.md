# Emulator

Our firmware runs whole, as the ELF that `cargo firmware` makes, on a computer that imitates a Flipper: [FlipperZeroEmu](https://github.com/KaraZajac/FlipperZeroEmu), which is QEMU with a model of the chip and of the board. It says whether the firmware starts, draws, hears its keys and does not crash. It does not say that it works on a device, so nothing here is **Verified** in the sense of our other pages.

## How to use it

```sh
scripts/emulator/setup.sh       # fetches, patches and builds it, once
cargo firmware --locked
scripts/emulator/boot.py target/thumbv7em-none-eabihf/release/oxiflipper \
  expect:docs/screens/home.landscape.en.png press:ok shot:/tmp/menu.png show
```

[`boot.py`](../../scripts/emulator/boot.py) lists its steps and what each exit code means at its top. The two things to know:

- **`expect` takes the pictures of `cargo screens`.** The display of the emulator has to be the same dot for dot, so a picture we already keep is also the test of the firmware that draws it.
- **A crash is an answer.** It ends with 1, and nothing else does: a wrong call, an emulator that stopped and a mistake in the script have codes of their own. It names the function and the line where the chip stopped. After a panic that is always the panic handler. Which line panicked, and why, is in the log, and reading that takes an ELF and `defmt-print` in the `PATH` (`cargo install --locked defmt-print`).

It also boots a release of Momentum, an update package as it is downloaded, and ends with 1 when that crashes too: Momentum halts, or starts again and shows a message. The next key wipes that message and the only trace of the crash, so `boot.py` looks for it before each key. A script that presses keys through `flipperemu` has to do the same. That is the way to ask whether a failure is ours or the emulator's, and to see how upstream behaves without a device. For more than keys and the screen, such as cards, radio signals, a serial port or GDB, call `flipperemu` in the emulator's folder. Its README is long and exact.

## What it tells, and what it cannot

| | |
| --- | --- |
| Starting, clocks, interrupts, display, keys, crashes | Yes. The firmware on `main` needs no patch for any of it. |
| A clock on LPTIM1 | Only with an assumption of ours, below. |
| The radio stack and the SD card | Momentum uses both there. Ours does not use them yet. |
| How fast something is, and what it draws from the battery | No. A computer that is busy makes the emulated chip slower against the wall clock, and access to a device costs it no time. |
| Limits in microseconds, noise, a radio in the air, contrast of the display | No. |

The model is one person's reading of the same documents and of the same upstream that we read. Where it agrees with us, we can both be wrong.

## Our patches are assumptions

They are in [`scripts/emulator/patches`](../../scripts/emulator/patches), each with its reason. `setup.sh --unpatched` builds a second emulator with the first one only, and `OXIFLIPPER_EMULATOR` picks which one `boot.py` uses. What passes only with a patch is not proven by it.

1. **Build only this board,** and ask no key server on the way. It changes how it is built, and not what the chip does.
2. **LPTIM raises its reload flag when the counter goes back to 0,** and not one tick before, at `ARR`. Embassy counts a whole period as soon as it sees the flag. In the emulator without this, its time jumps 2 s ahead for one tick, every 2 s. ST's words are that the counter "reached" `ARR` (**Read** in its register descriptions), which is closer to the model than to Embassy. **If the patch is wrong, a firmware that keeps time with Embassy on LPTIM1 has a wrong clock on every device**, so this is among the first things to look at on one: read the flag while the counter is at `0xFFFF`. A clock that gives the right time either way would not need the answer.
3. **A firmware that sleeps with interrupts on has not halted.** The emulator slows a chip that stopped for good down to a hundredth, and took our idle loop for that. If it is wrong, only the computer's time is lost.
4. **LPTIM does not lose a compare that comes while the model is at work.** That is a race inside the model, and no statement about the chip. Without it an alarm can come up to 2 s late.

## Somebody else's code

It is pinned to a revision that we read before the first build, looking for what reaches the network or files that are not its own. A change of the revision means reading what changed. At this one, `setup.sh` downloads QEMU and checks it against a hash in the repository, and QEMU's build clones `dtc` at a fixed revision. Running a firmware the way `boot.py` does opens sockets in the emulator's own folder and pseudo-terminals, and nothing on the network. It is young, and mostly the work of one person, so expect it to be wrong at times.

[dryflash-FZ](https://github.com/esposito-vincenzo/dryflash-FZ) is a second, independent one, in Rust. It is no replacement: it does not count time with TIM2, so the firmware on `main` goes to sleep in it and never wakes. It is worth asking about LPTIM1, where it reads the flag as Embassy does.

## In CI

Not there yet. It is worth having, as a job of its own that does not block a merge until it has been quiet for a while:

- **It finds what nothing else does.** The other checks prove that the firmware compiles and fits, and that the screens are right on a computer. None starts it.
- **It is cheap once built.** A build from nothing takes some minutes on four cores. What `boot.py` needs of it is one program and a folder of scripts, 45 MB, kept in the cache by the hash of `scripts/emulator`. A walk through five screens takes about five seconds.
- **It is steady.** Hundreds of walks in a row passed, also with fewer cores than emulators.
- **It needs `defmt-print` too,** kept in the same cache. Without it the job still fails on a panic, and does not say where that came from.
- **It runs somebody else's code**, so the job gets no secrets and only reads the repository.
