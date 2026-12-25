# Architecture

```mermaid
flowchart LR
  subgraph computer["Builds and is tested on a computer"]
    design["crates/design<br>every piece of the interface"]
    ui["crates/ui<br>screens, languages"]
    gallery["crates/gallery<br>the pieces at work"]
    sim["crates/simulator<br>draws the pictures"]
    parts["crates/parts<br>what to write to each chip on the board"]
    link["crates/link<br>who acts from outside"]
    protocol["crates/protocol<br>what they say"]
    client["crates/client<br>the same, on a computer"]
    gen["crates/protocol-gen<br>makes the types of both"]
    protocols["protocols/*<br>one crate per family"]
    signal["crates/signal<br>pulses, encoders, decoders"]
    files["crates/files<br>the text format of the files"]
  end
  fw["firmware<br>the chip and its peripherals"]
  ui --> design
  gallery --> ui
  sim --> ui
  sim --> gallery
  fw --> ui
  fw --> parts
  parts --> design
  fw --> link
  link --> protocol
  gen -.-> protocol
  gen -.-> client
  fw --> protocols
  protocols --> signal
  protocols --> files
```

The arrows point at what a crate depends on, and the dotted ones at what is generated. Nothing depends on `firmware`, which does not use `crates/link` yet.

## One boundary: hardware or not

Everything that can be decided without the hardware lives in a crate that builds on a computer. `firmware` reads the hardware, hands over values, and carries out what comes back. A decoder takes the lengths of pulses and returns what it recognized. The code that times those pulses is in `firmware`.

This is what makes the project testable. A protocol is checked against captures in milliseconds, a screen is checked by looking at an image, and the part that needs a device stays small.

## Decisions

**Embassy, with no operating system.** Each task is an `async` function, and waiting for a key, a timer or a transfer lets the others run. Upstream gives each task a thread with a stack of its own, which is where much of its RAM goes. The price is that a task that never waits holds up the rest. So timing that cannot slip, such as the edges of a signal, belongs to a timer, a DMA channel or an interrupt.

**Our tasks run inside an interrupt.** It is the lowest one, so every driver can cut in while a picture is drawn. Below it, where `main` ends up, there is nothing yet: that is where an app will run. An app that never waits then cannot keep the device from answering Back, and nobody has to count its instructions for that. Upstream gets the same from the priorities of its threads.

**One owner for each peripheral.** `Board::take` takes the chip apart once and hands each driver what is its own. What several radios need goes to the bench, and a driver borrows from it only the parts that it names ([Hardware](hardware.md#who-takes-turns)). Two radios fighting over a timer is a mistake that does not compile, and a radio beside a GPS on the header is not. A pin that sends when it is high goes back to rest by itself.

**One revision of Embassy's repository.** All its crates come from the same commit, named in [`Cargo.toml`](../../Cargo.toml), and change together. Bluetooth needs `embassy-stm32-wpan`, which has only an empty release on crates.io (**Verified**, December 2026), and it does not work with the released versions of the others. The price is a first download of several hundred megabytes, and that whoever moves the revision reads what changed. Release versions come back when there is one of each. What keeps the time is ours and not Embassy's, for [what that one does wrong on this chip](hardware.md#lptim1-keeps-the-time). It costs less to avoid in about 130 lines than in a fork of the whole repository. When Embassy does it right, ours goes.

**One state, drawn whole.** What the person is looking at is one value. A key or the time changes it, and it is drawn as a full frame. A frame is 1 KB, so there is nothing to gain from tracking what changed, and a screen cannot be left half drawn.

**One shell around every screen.** [`Shell`](../../crates/ui/src/shell.rs) has the keys, the time, the quick panel, the lock and the signals. A screen says what it is like: whether it is at work or asks something, and when it goes on by itself. What a radio, a cable or a mod brings comes in by one door, `Shell::happened`. The shell does the rest: Back stops the work before it leaves, a held one does so before the panel opens, no key lands on a screen it was not meant for, nothing starts behind the lock, and the light ends with what it says. Whoever sends, whether by radio, to a reader or to a computer, only goes by `Shell::may_send`. An action that says it sends, `Action::sends`, has to start it, done by the person on the picture that shows it, and not a screen, an event or the answer to something else, and it is over as soon as anything covers the screen that sends, something else takes its place there, or the key is up when it was to be held. A key of a remote is one command, and `Shell::command` gives it once: only for a key that the picture shows, and never for an event. Whoever sends asks after every key and tick, because the next one takes it back. So who writes a screen does not have to remember any of it, and cannot forget. The gallery runs in the same shell.

**A screen says what, and `design` decides where.** A screen gives a `View`: a title, a content and what OK does. One place lays it out for each way to hold the device, so no screen handles portrait by itself. A mod will give the same `View` from its own side of the sandbox, as data, and will look and turn like the rest without being trusted with the display.

**No `.fap` apps.** Running apps made for other firmwares means offering their C interface, with thousands of functions and the memory model behind them, and that would decide our architecture for us. The apps that upstream ships are written again, on a platform of ours. What we keep compatible is the person's files, which are the part they cannot get back.

**Not all of our own code lives in flash.** Upstream fills the 860 KB that the radio stack leaves, and already keeps more than half a megabyte of its own code on the SD card (**Read** in its release `mntm-012`). We expect to have to do the same (**Assumed**, from the sizes that `cargo budget` measures and what is still missing). So an area that is not needed to start the device, to use it without a card or to recover it can be built as a module that is loaded from the card. A module is ours, comes from the same commit as the firmware, and is refused when it does not. A table that can live on the card is not compiled in without need. How modules are loaded is still to be proven, so nothing may count on it yet. What it asks of the code today is that each area has a narrow door.

**What a crate takes is measured, also before the firmware uses it.** [`crates/everything`](../../crates/everything/src/lib.rs) calls all that each crate offers, and `cargo budget` links that alone and together with the firmware. Its limits are 800 KB of flash, so that 60 of the 860 KB are left for what is not written yet, and 52 KB of memory for what is static and for the stack, so that 140 of the 192 KB stay for the areas and modules that come and go. Until modules exist, all crates count as if they were in flash. The stack is the least that it can be: what is called through a pointer is not in it.

**A protocol never waits.** It is given pulses, or pieces of a file, and gives back what it found, so the same code runs against a capture and against a radio. Waiting for a card or a timer is up to whoever has it. Nothing has to fit in memory as a whole: a signal is sent a piece at a time from a `Source`, and a line of a file can be longer than the room there is for it.

**Files stay compatible.** The formats are described in upstream's `documentation/file_formats`. They are part of our contract with the person.

**A save copies what it does not change.** A new file is made of ranges of the old one, byte by byte, and of the lines that are new. So a comment, and a field that only another firmware knows, are still there after a change here. Upstream writes some files again from what it understood of them, and loses the rest.

**Numbers in a file are read strictly.** Upstream takes the `38000` of `38000Hz`, ignores values that are left over, and reads any word that is not `true` as `false`. Here each of these is an error with its line, because a signal that is sent wrong is worse than one that is not sent. What is between two values is space, a comma, or a comma and then space, because Momentum has recordings with commas and reads them. Two commas with no value between them are an error. A `nan` in a number with a point is no value, and not an error: Momentum writes it when it does not know the number.

**The radio stack stays as it is.** It is a closed binary from ST that already comes on the device. We talk to it and never replace it.

**An agent is a person's hands, not a guest.** Once a person pairs an agent on the device, it can do what the person can, without a question each time. A question that comes every time gets a yes without being read, and stops the work that the agent was asked to do alone. What protects the person is the pairing itself, which happens on the device, a display that says who is acting, and Back, which stops it. The rules of `Shell::may_send` above are for keys pressed on the device. A paired agent needs a way of its own through the shell, which does not exist yet. [Agents](agents.md) has the protocol, the pairing and what the shell has to offer.
