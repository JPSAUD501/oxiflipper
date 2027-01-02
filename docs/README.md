# Oxiflipper docs

Start with [AGENTS.md](../AGENTS.md), which has the rules, the checks and what to read before each area.

- [Installing](install.md): for the person with the Flipper. How to install it, how to go back, and what does not work yet. Each release has that last part in its notes, so a change that makes something work takes it out there.
- [Parity](product/parity.md): what there is to build, and when it counts as done. [Its ledger](product/parity/README.md) has every single thing, one per line.
- [Recordings](product/recordings.md): how to help with a remote or a card that is not recognized, and how a recording becomes a test.
- [Architecture](architecture/overview.md): the crates, the boundary between them, and the decisions behind it.
- [Areas](architecture/areas.md): how to add a thing that a person uses the device for, with its screens.
- [Scripts](architecture/scripts.md): what was decided about them, and what runs them on the device.
- [Hardware](architecture/hardware.md): pins, buses, memory, traps and recovery.
- [Pulses in and out](architecture/signals.md): what a job can count on when it hears and sends, what that rests on, and the first test on a device.
- [Jobs](architecture/jobs.md): how what takes time is started, stopped and given the hardware, and what it costs in RAM.
- [Modules](architecture/modules.md): the parts of our own code that are loaded from the card, and what may cross to them.
- [Pieces](architecture/pieces.md): what is cut out of the firmware after it was compiled, and comes from the card for one errand.
- [Calls of two bytes](architecture/short-calls.md): what makes the firmware smaller after it was compiled, who may not use them, and what they cost.
- [Asset packs](architecture/packs.md): the files that change how the device looks, which animation plays, and what a pack replaces.
- [Sandbox](architecture/sandbox.md): how an app that nobody trusts is kept in, what it can ask for, and what its package has.
- [Emulator](architecture/emulator.md): running the firmware without a device, and what that proves.
- [Debugging](architecture/debugging.md): how to look into the firmware while it runs, and after it crashed.
- [Agents](architecture/agents.md): how agents, phones and computers talk to the device, and what they may do.
- [External apps](architecture/apps.md): how one is built, tested and licensed, and how to begin another.
- [The `.sub` file](formats/sub.md): every field of a remote, a recording, a sensor and a page, for who writes such a file with another program.
- [A BadUSB script](formats/badusb.md): every command, its limits, and what differs from upstream.
- [Interface](design/interface.md): how a screen looks, behaves and speaks.
- [App icons](design/app-icons.md): how the picture of an app is drawn.
- [oxi](../tools/oxi/README.md): how the program for a computer is installed, built and released.
- [Brand](design/brand.md): the name, the mark, the colors.

`screens/` is drawn by `cargo screens`, `design/gallery/` by `cargo gallery`, `../assets/brand/` by `cargo brand`, and `../themes/Oxi` by `cargo dolphin`. Change the code, not the files.
