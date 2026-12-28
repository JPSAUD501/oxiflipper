# Scripts

[`crates/script`](../../crates/script/src/lib.rs) is the language: it reads a file and runs it, a few steps at a time, in one block of memory. [`areas/scripts`](../../areas/scripts/src/lib.rs) is all that a person and a program do with it. Its [engine](../../areas/scripts/src/engine/mod.rs) does the work of the screens, and is the part that somebody has to run on the device. Nothing does yet, and the area says `begun` for as long as that is so.

## What was decided

- **The page of a script is where the yes is given.** It says what the script sends, types or switches on, and OK there is for the whole run. It is looked for in the text of the file and of what it loads by name. What nobody can see before, a module whose name is worked out, ends the script when it wants to send. Its page says it from then on, and the person can start it again.
- **A line of "Try code" goes the same way.** What a line before it got is still there, so the uses of all of them count.
- **An agent that runs a script has every use.** It is what the person paired it for, and its display says that it sends.
- **Back never reaches a script.** It pauses it. The script is then only its block, so it can lie on the card and come back to another place in memory. A block that is not byte for byte what went there does not come back, because nothing in the engine expects that.
- **To check a script runs nothing of it that anybody sees.** Some mistakes only come when a file is started, so it is started with nobody who answers its calls.
- **The command line reads from a [`Console`](../../areas/scripts/src/engine/console.rs),** and not from the screens, which only have the end of what was printed. A script that prints faster than somebody reads waits.
- **A script hears the language of the person** with `flipper.getLanguage()`: `"en"` or `"pt"`. Momentum has no such function, so a script that is for both asks whether it is there, as [the examples](../../assets/card/apps/Scripts/Examples) do.

## What runs it on the device

One task has an `Engine` for as long as the device is on, and gives it each work of the area with its `Ports`. What it brings:

- **A `Machine`,** which has the block of the script and loads the half of the engine that is needed: the one that reads files, or the one that runs. Between two calls nothing of a script is anywhere but in its block, so the halves can take turns in one place. A call that is dropped has to put the script down too, as [`AtHand`](../../areas/scripts/src/engine/machine.rs) does for a computer.
- **The memory:** the script gets its 16 KB first. What it prints gets what is left, from 2 KB to 8 KB, and its oldest lines go.
- **`put_away`,** which it calls between two works when something else wants the memory. It needs the card. Without one the script stays where it is, and the other has to do without.
- **The files of the engine that are scripts themselves,** those in [`library`](../../crates/script/library), in the folder of the card that `Ports::library` names. A package has to bring them. Without them a script that needs one stops and says to repair the files.
- **For the command line,** `Console::open` before the run and `Console::said` until it says `Done` or `Trace`. The run itself is what an agent asks for, so the screens of the script are on the display and Back stops it. When the job is dropped instead of ending, nobody tells the console, and whoever reads has to close it.

## What a module of the hardware brings

`spi` and `vgm` are not here yet: a script that asks for one stops and says so. In the table of [`devices.rs`](../../areas/scripts/src/engine/devices.rs) each of them is `Later`. Whoever writes one touches nothing of the others:

- **A file of its own** with a type that is a `Device`, and the functions of it in the macro of [`things.rs`](../../areas/scripts/src/engine/things.rs). [`signals.rs`](../../areas/scripts/src/engine/signals.rs) is the short example, and [`storage.rs`](../../areas/scripts/src/engine/storage.rs) the one that waits. The type takes the place of `Later`.
- **What it needs of the device,** as a field of `Ports`. What it has of the hardware is its `Held`, which lives as long as one job. When the script pauses, ends or goes to the card, it is dropped, and lets go of all of it: a key that is down, a carrier, a pin, the 5 V.
- **What a call waits for,** in the `Device` itself and not in its `does`, because the job can be dropped at any point and the next one begins that part again.
- **What it uses,** in `Use::of`. The page says it, and `Use::needs_yes` is for what somebody outside hears of. A script whose page did not say that ends at `require`. Where only one function of a module does such a thing, `Device::wants` names it, and the script ends there. So a script that listens with `subghz` does not say that it transmits, and one that has `transmitFile` does. 5 V is a use of its own, which `subghz` has with `setup`.
- **What a script can ask for by name,** in `FEATURES` of [`host.rs`](../../areas/scripts/src/engine/host.rs).
- **Its events,** as another source of the event loop.

**What a script sends, it sends as the screens do.** [`crates/transmit`](../../crates/transmit/src/lib.rs) reads the file, asks the region, finds the key of the maker on the card and has the counter in the file before the first pulse. The script hears of none of the keys, only that one is missing. A transmission that Back stopped is over: when the script goes on, `transmitFile` gives false, because nobody would expect a gate to open then.
