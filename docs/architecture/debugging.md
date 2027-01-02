# Debugging

How to look into the firmware while it runs, and after it crashed. No debug build exists: `cargo firmware` makes the one program there is, with all of its symbols beside it, so what is looked at is what people have. `cargo firmware-any-size` is only for whoever wants to know soon whether it links: it takes seconds after a change, where `cargo firmware` takes more than a minute, and what it makes is far larger than the flash and runs nowhere. Nothing on this page was tried on a device.

## Begin in the emulator

It needs no device, no probe and nobody's yes, and a debugger sees all of it. With the [emulator](emulator.md) running our firmware, in the emulator's folder:

```sh
./flipperemu gdb                 # gdb on it, with our symbols
./flipperemu gdb --serve 3333    # the same for an editor, on a port of this computer
./flipperemu run --coverage ...  # then `flipperemu coverage`: which functions and lines ran
```

It needs a gdb for ARM, such as `gdb-multiarch`. We tried this with gdb 15.1: a breakpoint, the stack with our files and lines, `compare-sections` to know that the program is the one on the computer, and the coverage by file.

- **Most functions are not there by name.** The whole firmware is optimized as one program, and what is called from one place is a part of its caller. So `break crates/ui/src/shell.rs:120` finds more than the name of a function does.
- **A crash is `break oxiflipper::crash::keep`,** which each of them goes through before the restart.
- **There is no list of threads,** because there are none. A task is a future that waits in memory. When all of them hang, the record of the crash says where.
- **To try one part alone,** make a program of it in [`firmware/examples`](../../firmware/examples), as the ones there. It runs in the emulator, or on a device, with nothing else in the way. It has to leave as much of the stack as the firmware counts for, or it does not link: with less it breaks where the firmware does not.

## What the device says by itself

- **`oxi console`** opens its command line, and in there `log debug` follows the log and `sysctl log_level debug` has it say more from then on. It is a person's way in, and asks on the device before it changes anything ([Agents](agents.md#the-command-line)). The log can also go out of a serial port of the header, as a setting of the device.
- **A crash is told after the restart,** in the log, with addresses: where it was at once, and all of it as soon as there is a card. [`cargo crash`](hardware.md#what-outlives-a-restart) says the function, the file and the line of each. It needs the programs of that very build, and refuses those of another one.
- **The drivers from Embassy say what they do only to a probe, or to the emulator,** and how much is chosen when it is built: `DEFMT_LOG=debug cargo firmware`. That made it 2 KB larger. No other switch turns on the talk of one part. Whoever needs more adds a line and takes it out again.

## With a probe

> Attaching to a device stops it, and most tools write its flash before they start. That is [a way to hurt someone](../../AGENTS.md#ways-to-hurt-someone): only on the device of a person who asked for it. Never use a command of the probe that erases the whole chip or writes option bytes.

- **Any probe for ARM chips fits,** on pin 10 (SWC), pin 12 (SIO) and a ground (**Read** in upstream). The chip is `STM32WB55RG` for [probe-rs](https://probe.rs) (**Read** in Embassy's example for it), which knows CMSIS-DAP, ST-Link and J-Link. A Black Magic Probe, as the Wi-Fi board of the Flipper is when it comes, is a gdb server of its own, by USB or by network, and needs no other program.
- **The Wi-Fi board is a product of its own.** How to set it up, connect it and update it is in its maker's documentation, and none of that asks which firmware the Flipper has (**Read** in upstream). It also carries what comes out of pins 13 and 14 to the computer, which is where the log goes when a person sets that.
- **Plug a board in while the Flipper is off.** Upstream warns that the SD card can lose data otherwise.
- **No mode has to be turned on first.** The two pins are the probe's from the start, unless a job of the person has them, and while a probe is attached the chip does not sleep deeply. Momentum has to be put in its debug mode, and forgets it with each update.
- **`probe-rs attach --chip STM32WB55RG ELF`** shows the log, with that of the drivers, and leaves the flash alone. `probe-rs run` and `probe-rs download` write it.
- **`cargo firmware` makes a program for the start of the flash.** Written by a probe it takes the place of [the resident part](update.md#what-is-in-the-flash), and with it the recovery. A package installed with `cargo bundle` brings that back.
- **A crash stops there instead of restarting,** and the chip's watchdog stands still, so `backtrace` shows how it came to be.
- **The registers have names** in the SVD file of the chip, which ST gives out and probe-rs' extension for editors asks for. It is not ours to keep here. In the code they are those of `stm32-metapac`.

## Reading the machine code

`arm-none-eabi-objdump --disassemble --source --demangle target/thumbv7em-none-eabihf/release/oxiflipper` has it beside the source, and that of an app is in `target/apps/at-0/thumbv7em-none-eabihf/release` after `cargo apps`. For how large a part is and how deep the stack goes, ask `cargo budget`.

## Editors

There are no files for one here. All that a task or a button of an editor would run is an alias of cargo, in [`.cargo/config.toml`](../../.cargo/config.toml), and rust-analyzer finds the rest in `Cargo.toml`. Turn on formatting when a file is saved, and it uses [`rustfmt.toml`](../../rustfmt.toml).
