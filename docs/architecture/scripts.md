# Scripts

[`crates/script`](../../crates/script/src/lib.rs) is the language: it reads a file and runs it, a few steps at a time, in one block of memory. [`areas/scripts`](../../areas/scripts/src/lib.rs) is all that a person and a program do with it. Its [engine](../../areas/scripts/src/engine/mod.rs) does the work of the screens, and is the part that somebody has to run on the device. Nothing does yet but [a trial](modules.md#the-script-engine) and [the program that is only counted](overview.md#decisions), and the area says `begun` for as long as that is so.

## What was decided

- **The page of a script is where the yes is given.** It says what the script sends, types or switches on, and OK there is for the whole run. It is looked for in the text of the file and of what it loads by name. What nobody can see before, a module whose name is worked out, ends the script when it wants to send. Its page says it from then on, and the person can start it again.
- **A line of "Try code" goes the same way.** What a line before it got is still there, so the uses of all of them count.
- **An agent that runs a script has every use.** It is what the person paired it for, and its display says that it sends.
- **Back never reaches a script.** It pauses it. The script is then only its block, so it can lie on the card and come back to another place in memory. A block that is not byte for byte what went there does not come back, because nothing in the engine expects that.
- **To check a script runs nothing of it that anybody sees.** Some mistakes only come when a file is started, so it is started with nobody who answers its calls.
- **The command line reads from a [`Console`](../../areas/scripts/src/engine/console.rs),** and not from the screens, which only have the end of what was printed. A script that prints faster than somebody reads waits.
- **A script hears the language of the person** with `flipper.getLanguage()`: `"en"` or `"pt"`. Momentum has no such function, so a script that is for both asks whether it is there, as [the examples](../../assets/card/apps/Scripts/Examples) do.

## What runs it on the device

One task has an `Engine` for as long as the device is on, and gives it each work of the area with its `Ports`. The engine is plain functions on a stack of their own, and not futures: a script waits at many places that are deep in one another, and as a future that holds futures it took 21 KB of memory that was always taken, and more code at each of those places. Where it waits it calls a [`Stand`](../../crates/ports/src/here.rs), and [`stand.rs`](../../firmware/src/stand.rs) goes back to the executor there. What the one who runs it brings:

- **A stack of 6 KB,** and a task that waits for what runs on it. Below the stack are bytes that the memory protection keeps from everybody, so what goes too deep stops the device and spoils nothing. A job that is dropped goes on to its end at once, and everything that it waits for from then on says that it was stopped.
- **A `Machine`,** which has the block of the script and loads the half of the engine that is needed: the one that reads files, or the one that runs. Between two calls nothing of a script is anywhere but in its block, so the halves can take turns in one place. It also brings [the code that a script asked for](#what-a-script-asks-for-comes-with-it).
- **A [`Standing`](../../areas/scripts/src/engine/standing.rs),** which lies beside the engine and says which script is paused. What only looks at the card needs no engine: the list, the page of a script and its text are works of the part with those screens ([`looks.rs`](../../areas/scripts/src/looks.rs)), and they read what they have to know from there. `Work::looks` and `Work::runs` say who does a work, and `script.check` is done by both, one after the other.
- **The memory:** what the script prints has its own 4 KB, and its oldest lines go.
- **`put_away`,** which it calls between two works when something else wants the memory. It needs the card. Without one the script stays where it is, and the other has to do without.
- **The files of the engine,** in the folder of the card with the parts: its halves, its modules and its [library](../../crates/script/library). A package has to bring them. Without them, or without the card, a script that needs one ends and says to repair the files.
- **For the command line,** `Console::open` before the run and `Console::said` until it says `Done` or `Trace`. The run itself is what an agent asks for, so the screens of the script are on the display and Back stops it. When the job is dropped instead of ending, nobody tells the console, and whoever reads has to close it.

**Two parts of the area, and one of them stays in the flash.** While a script runs it has the memory, and so nothing may come from the card for what the display shows then. That is what it draws, what it asks, that it is paused, and that it did not fit. Those screens are [`running.rs`](../../areas/scripts/src/running.rs), and the list, the page of a script, its text and what it printed come from the card as the parts of any area do.

## What a script asks for comes with it

What is always in the flash loads the engine, goes on with a script until it waits, asks the person, hears Back, and says what went wrong. Everything else comes from the card, as [pieces](../../firmware/script/src/bin) that lie beside the script: what `require` itself does, the screens, the event loop, `print` with a format, the files, the pins. So a script can read a pin in a loop, and one that only draws has the memory of all that it did not ask for. What they call in turn, the drivers, the files and what makes a path, is behind a `dyn` in the flash.

**A piece can go and come again.** When there is no room for the next one, those that have nothing to do right now go, and a call to one that is not there waits for it. This works because nothing of a script is in a piece:

- What a script sees of a module, its names and how many values an object of it has, is a table in the flash. So an object is good whether its code is there or not.
- What the module remembers is in [`States`](../../areas/scripts/src/engine/devices.rs), beside the engine. `State::is_idle` says when its code can go: not while a pin moves or a port is open.

One that was asked for to do a call stays until that call is over, or two that do not fit beside each other would bring each other for ever. And what only tells of something, such as a screen that changed, waits until the script rests, or for 200 ms at most.

**A chore** takes the place of the runner until it is done, with a stack of its own behind it: to copy, to put a folder away, and to send a file. The script stands still meanwhile, and the runner comes again after it, which takes at least 184 ms. So only what takes longer than that by itself is one ([`chores.rs`](../../areas/scripts/src/engine/chores.rs)).

**A script gives way too.** It has all the memory that no piece has. When a piece comes, its block gets smaller, and when one goes it gets that back. A script that runs out of memory asks once more after the next piece that can go went, and ends with an error only when none is left.

Beside the runner there are 28.7 KB for a script and its pieces with the room of Home and of the area taken, and 11.9 KB while a program is connected. What has to be there at the same time decides what runs:

| A script with | Its largest pieces | with a program connected |
| --- | --- | --- |
| screens | 7.2 KB to make them, 5.8 to show them, 5.6 for the event loop, one after the other | runs, if it takes less than 4.6 KB itself |
| a widget or a button panel | 7.8 KB in the place of the 5.8 | runs, if it takes less than 3.9 KB |
| pins | 6.3 KB, and the event loop beside it once it listens to one | runs without the event loop |
| a serial port | 7.1 KB | runs |
| Sub-GHz | 5.6 KB | runs |
| files | 16.9 KB, or 9.3 for folders and paths | no room |

Of the code that the engine itself brings, regular expressions (18.6 KB), `script_seldom` (20.5 KB) and `script_curves` (17.6 KB) fit one at a time. Every script that Momentum brings runs in the larger of the two, also the one with all screens.

## What a module of the hardware brings

`spi` and `vgm` are not here yet: a script that asks for one stops and says so. In the table of [`devices.rs`](../../areas/scripts/src/engine/devices.rs) they are the ones without a type. Whoever writes one touches nothing of the others:

- **A file of its own** with a type that is a `Device`, and the functions of it in the macro of [`things.rs`](../../areas/scripts/src/engine/things.rs). [`signals.rs`](../../areas/scripts/src/engine/signals.rs) is the short example, and [`storage.rs`](../../areas/scripts/src/engine/storage.rs) the one that waits. The table gets its type, and [`firmware/script`](../../firmware/script/src/bin) a program of one line, which is the file on the card.
- **What it remembers of a script** in that type, which lies with the engine and not with the code. It may have no address of its own code in it, because after a pause the module can lie somewhere else. `State::begin` has nothing of the script before.
- **What it needs of the device,** as a field of `Drivers`. It is there for one job. When the script pauses, ends or goes to the card, `Device::rests` lets go of all of it: a key that is down, a carrier, a pin, the 5 V.
- **What a call waits for,** in a `Job` and not on the stack of its `does`, because the person can pause at any point and the next job begins that part again.
- **What it uses,** in `Use::of`. The page says it, and `Use::needs_yes` is for what somebody outside hears of. A script whose page did not say that ends at `require`. Where only one function of a module does such a thing, `Device::wants` names it, and the script ends there. So a script that listens with `subghz` does not say that it transmits, and one that has `transmitFile` does. 5 V is a use of its own, which `subghz` has with `setup`.
- **What a script can ask for by name,** in `FEATURES` of [`asks.rs`](../../areas/scripts/src/engine/asks.rs).
- **Its events,** as another source of the event loop.

**What a script sends, it sends as the screens do.** [`crates/transmit`](../../crates/transmit/src/lib.rs) reads the file, asks the region, finds the key of the maker on the card and has the counter in the file before the first pulse. The script hears of none of the keys, only that one is missing. A transmission that Back stopped is over: when the script goes on, `transmitFile` gives false, because nobody would expect a gate to open then.
