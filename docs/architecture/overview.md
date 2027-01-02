# Architecture

```mermaid
flowchart LR
  subgraph computer["Builds and is tested on a computer"]
    design["crates/design<br>every piece of the interface"]
    quick["crates/quick<br>its innermost loops"]
    areas["areas/*<br>one crate for each thing to use it for"]
    catalog["crates/catalog<br>one line for each area"]
    ui["crates/ui<br>the shell, and what an area is"]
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
    storage["crates/storage<br>the SD card and its files"]
    card["crates/card<br>who keeps the card of the device"]
    app["crates/app<br>runs the jobs"]
    foreman["crates/foreman<br>joins the shell and the jobs"]
    ports["crates/ports<br>what a job may ask of the device"]
    whole["crates/whole<br>how the device ends"]
    pretend["crates/pretend<br>a device in memory, for tests"]
    theme["crates/theme<br>the letters and icons that were chosen"]
    apps["apps/*<br>one crate per external app"]
    kit["crates/kit<br>what an app is written with"]
    stage["crates/stage<br>runs an app on a computer"]
  end
  fw["firmware<br>the chip and its peripherals"]
  catalog --> areas
  areas --> ui
  areas --> protocols
  ui --> design
  design --> quick
  ui --> protocol
  gallery --> ui
  sim --> catalog
  sim --> gallery
  fw --> catalog
  sim --> apps
  sim --> stage
  stage --> ui
  stage --> kit
  apps --> kit
  kit --> design
  kit --> files
  fw --> parts
  parts --> design
  fw --> link
  link --> protocol
  gen -.-> protocol
  gen -.-> client
  fw --> protocols
  protocols --> signal
  protocols --> files
  fw --> card
  fw --> ports
  fw --> whole
  whole --> ports
  fw --> theme
  theme --> design
  theme --> ports
  card --> storage
  app --> ports
  pretend --> ports
  ports --> storage
  ports --> signal
  ports --> files
  fw --> foreman
  foreman --> app
  foreman --> ui
```

The arrows point at what a crate depends on, and the dotted ones at what is generated. Nothing depends on `firmware`, which does not use `crates/link` yet and knows nothing of the [apps](apps.md).

## One boundary: hardware or not

Everything that can be decided without the hardware lives in a crate that builds on a computer. `firmware` reads the hardware, hands over values, and carries out what comes back. A decoder takes the lengths of pulses and returns what it recognized. The code that times those pulses is in `firmware`.

This is what makes the project testable. A protocol is checked against captures in milliseconds, a screen is checked by looking at an image, and the part that needs a device stays small.

## Decisions

**Embassy, with no operating system.** Each task is an `async` function, and waiting for a key, a timer or a transfer lets the others run. Upstream gives each task a thread with a stack of its own, which is where much of its RAM goes. The price is that a task that never waits holds up the rest. So timing that cannot slip, such as the edges of a signal, belongs to a timer, a DMA channel or an interrupt.

**What goes step after step is plain code, and the card was the first of it.** [Waiting](waiting.md) says what is a future and what is not. Every `async` function is a machine with its states, and `crates/storage` is many that hold one another. As plain functions that come back when the card is done, the firmware is 25,500 bytes smaller (January 2027). So [`fiber.rs`](../../firmware/src/fiber.rs) has one stack for them. Where the driver waits, for DMA, for a card that is busy or for a time, it changes back to the task that asked, and the other tasks run. When that task is polled again, the call goes on where it was. `Storage` runs one call there and waits for it, so whoever asks for a file sees nothing of this, and on a computer the same calls just run.

- **There is one door,** [`Volume::act`](../../crates/storage/src/volume.rs), and an `Act` is one thing to do. Inside, a function gives `None` when it failed, and the reason stays in the volume, as does all that an act finds on its way. Written like this in January 2027, the file system takes half of the code that it took with a type for each step, and does the same for two million random calls. A job asks in the same way: every question at a desk is [one flat record](../../crates/ports/src/card/ask.rs), and one future waits for all of them.
- **One call at a time is on that stack,** and it belongs to whoever has the card. A disk image is asked on it too, and reads its blocks from the card right there. That is the deepest way: 5.6 KB, and the interrupts on top. `cargo budget` knows by name where an image goes on to the card, because it cannot see that in the instructions.
- **Giving up is a value.** Plain code cannot be dropped halfway. When whoever asked goes away, the call goes on at once with nobody waiting: each wait in it says `Fault::Stopped`, and it goes back up from there and leaves behind what a dropped one would. It is over before what it borrowed is gone.
- **Two are always there,** this one and the one of [`errand`](../../firmware/src/errand.rs), which all other work in one line shares. They are not the same one, because an errand asks the card.

**Our tasks run inside an interrupt.** It is the lowest one, so every driver can cut in while a picture is drawn. The task that brings pictures to the display has one of its own just above it, so the next picture can be drawn while the last one is on its way. Below it, where `main` ends up, there is nothing yet: that is where an app will run. An app that never waits then cannot keep the device from answering Back, and nobody has to count its instructions for that. Upstream gets the same from the priorities of its threads.

**One owner for each peripheral.** `Board::take` takes the chip apart once and hands each driver what is its own. What several radios need goes to the bench, and a driver borrows from it only the parts that it names ([Hardware](hardware.md#who-takes-turns)). Two radios fighting over a timer is a mistake that does not compile, and a radio beside a GPS on the header is not. A pin that sends when it is high goes back to rest by itself.

**One revision of Embassy's repository.** All its crates come from the same commit, named in [`Cargo.toml`](../../Cargo.toml), and change together. It was chosen for `embassy-stm32-wpan`, which has only an empty release on crates.io (**Verified**, December 2026). Our driver of the second core takes nothing of that crate, only the mailbox of `embassy-stm32`, so the released versions may serve now. Nobody has tried. The price is a first download of several hundred megabytes, and that whoever moves the revision reads what changed. Release versions come back when there is one of each. What keeps the time is ours and not Embassy's, for [what that one does wrong on this chip](hardware.md#lptim1-keeps-the-time). It costs less to avoid in about 130 lines than in a fork of the whole repository. When Embassy does it right, ours goes.

**One state, drawn whole.** What the person is looking at is one value. A key or the time changes it, and it is drawn as a full frame. A frame is 1 KB, so no screen has to say what changed, and none can be left half drawn. The driver of the display compares the new one with what is on the glass and sends only the columns that are different, by DMA.

**A picture is drawn when it can be another one, and not before.** A piece that moves says when it will look different, with [`Canvas::moves`](../../crates/design/src/pace.rs), and the shell tells whoever runs it how long it can rest. While a key is down, and right after something changed, it looks every 80 ms anyway, and once a second at rest. What moves is worked out from the time and not from the number of pictures. So a picture that comes late, or not at all, makes a motion coarser and never slower.

**One shell around every screen.** [`Shell`](../../crates/ui/src/shell.rs) has the keys, the time, the quick panel, the lock and the signals. A screen says what it is like: whether it is at work or asks something, and when it goes on by itself. What a radio, a cable or a mod brings comes in by one door, `Shell::happened`. The shell does the rest: Back stops the work before it leaves, a held one does so before the panel opens, no key lands on a screen it was not meant for, nothing starts behind the lock, and the light ends with what it says. A screen only says what is to be done, as a value, and `Shell::order` gives it to whoever has the hardware. What sends, writes or erases comes with a `Permit`, and nothing can do it without one. An action that says so, `Action::sends` or one that `commits`, has to start it, done by the person on the picture that shows it, and not a screen, an event or the answer to something else. What sends is over as soon as anything covers the screen that sends, something else takes its place there, or the key is up when it was to be held. A key of a remote is one command, and is given once: only for a key that the picture shows, and never for an event. Whoever has the hardware asks after every key and tick, because the next key takes it back. So who writes a screen does not have to remember any of it, and cannot forget. The gallery runs in the same shell.

**An area is one definition.** What a person uses the device for, such as remotes or badges, is a crate that knows no other one, and [`Area`](../../crates/ui/src/area.rs) is all that the rest of the device knows of it. The keys, a paired agent, a shortcut and a script all go through it, to the same screen and the same work. With a list for each of them, one would always be missing. The registry makes an enum of all areas, with no heap, and each open one is in memory of its own size, which the platform gives. Its code is apart from that, and can go and come back. Three can be open at once. One that needs something of another, such as a file that the person picks, says what it wants and hears what came of it, and neither learns which one it was. [Areas](areas.md) says how to add one.

**A screen says what, and `design` decides where.** A screen gives a `View`: a title, a content and what OK does. One place lays it out for each way to hold the device, so no screen handles portrait by itself. A mod will give the same `View` from its own side of the sandbox, as data, and will look and turn like the rest without being trusted with the display.

**No `.fap` apps.** Running apps made for other firmwares means offering their C interface, with thousands of functions and the memory model behind them, and that would decide our architecture for us. The apps that upstream ships are written again, on a platform of ours. What we keep compatible is the person's files, which are the part they cannot get back.

**Not all of our own code lives in flash.** Upstream fills the 860 KB that the radio stack leaves, and already keeps more than half a megabyte of its own code on the SD card (**Read** in its release `mntm-012`). We expect to have to do the same (**Assumed**, from what the areas take one by one). So the parts of an area that is not needed to start the device, to use it without a card or to recover it can be built as modules that are loaded from the card. A module is ours, comes from the same build as the firmware, and is refused when it does not. A table that can live on the card is not compiled in without need. [Modules](modules.md) has how they are loaded, which is proven in the emulator and not on a device, and the narrow door that this asks of each area. What is no area and is seldom needed is cut out of the firmware after it was compiled, as a [piece](pieces.md): the compiler then knows all that it calls, and nobody writes a list of it.

**What is too large does not get in.** `cargo budget` reads the firmware and the parts from the card as they are linked. The firmware may take 806,912 bytes of flash, which is all that is before the pages where a theme and the settings are kept. Its stack has to fit in the memory that nothing static takes. A part may take what the arena has left beside all that is open with it, which is less for some: [`parts.rs`](../../tools/budget/src/parts.rs) says which and why. What is always there has to leave 14 KB for the stack, whatever is worked out for it. Whatever is too large fails in CI, and so does a panic that [brings its place in the source](hardware.md#what-outlives-a-restart) with it, because then all of them do. The stack is worked out from the instructions, as the deepest way through the calls whether it is ever taken or not, and without what is called through a pointer, so it is no proof. On paper it is 15 KB. In the emulator the walk through the screens takes 8 KB, and the trial of the card took 11.4 before the card had its own stack (December 2026). That one is counted the same way, with the interrupts, and has to fit in what [`fiber.rs`](../../firmware/src/fiber.rs) gives it. So is the one of the [errands](waiting.md#which-stack), in [`errand.rs`](../../firmware/src/errand.rs).

**The finished firmware is counted before it is finished.** [`whole.rs`](../../firmware/examples/whole.rs) is a program with all areas and their jobs over the ports, the link, the console, the updater, the beacon, and what runs apps and scripts. Nobody can run it: it is too large for the chip, and what the firmware does not join yet stands there as something handed over from nowhere. But the linker keeps it all, so what is decided about the flash rests on a sum and not on a guess. `cargo budget --whole` says what it takes. The last numbers are in [`whole.json`](../../firmware/whole.json), for the flash and for each region of the memory, and CI fails when one is larger. A change that has to make it larger writes the file again with `--keep`, and its pull request says why. What starts to exist, such as a new port or a task, joins `whole.rs` in the same change.

**What is in the arena at the same moment is counted too.** A part, a driver and a program that is connected can each pass their own trial and still not fit together. `cargo budget --arena` puts every block of the finished firmware where the device would, with the same code, and takes the sizes out of the program itself. It does that for each part with its largest work, for each app and for a script, alone and with a program connected. Then it opens all that has room one after the other, in any order, 20 times each, while a program comes and goes and other things last. Each has to find the room again that it has alone, because one block in the middle makes two rooms of one. Which blocks are there at once is said in [`recipes.rs`](../../tools/budget/src/arena/recipes.rs): a work that takes another driver changes its line there, and a block that no line has is an error. What does not fit yet is in [`known.rs`](../../tools/budget/src/arena/known.rs) with its reason, and that list only gets shorter. It does not count an area that stays open under another one: that [makes room](modules.md#memory) as soon as it is in the way.

**The stack is shared, so its deepest way is everybody's.** All tasks but the one of the display run in one interrupt, one at a time, on what `main` has there. So the stack takes the deepest task and not the sum of them, and on top of it each interrupt that can come in between, and a panic. The start is over before the first task runs, and counts apart. `cargo budget --stack` lists the deepest ways, function by function, also for an example. What holds them down:

- A large value is made where it stays, in a `static`, the arena or the future of a task, by a closure or a `const fn`. Given by value it is on the stack once in each function that it goes through. The future of a long step is such a value too, and [`apart`](modules.md#to-add-a-part) makes it in its place.
- The compiler only makes an empty value in place when it can write all of it as bytes that it knows. So a long list is empty as `[const { None }; N]`, what it is a list of has a tag of one byte (`#[repr(u8)]`), and nothing in it is filled by a call. What is there already is cleared by a method that goes through it, and not by putting a new one over it. An area changes what is open with `*place = `, in each arm of a `match`, instead of giving a new one back.
- The compiler merges a function into the only one that calls it, and the caller then has the room of all of them for as long as it runs. Two things that never happen at the same time, such as the pieces of a view or the first and the last step of a job, stay apart with `#[inline(never)]`.
- A picture is 1 KB, and there is one, lent to who draws. A number or a word is a `Text` of its size, and not a `Line`, which has room for the longest one.
- Whoever waits holds a buffer all that time, in memory that is taken from the stack for good. So one that is only needed now and then is a `Block` of the arena, lent by who asks.

**What is always there gets 56 KB, and what the person opens 136.** A part from the card may take 96,000 bytes, and with the largest one open there are 43,264 left for what works beside it: the role of the cable, the session of a program, a serial port. With 68 KB for what is always there, it would be 30,976, and a program that is connected would not fit. It takes 39 KB, of which 6.9 are the stack of the card, with the other stack in what is left, because each thing is where its life says:

- **What only works now and then is in the arena while it does:** what an open serial port hears and sends, the session of a module on the header, and the 3.1 KB of a role of Bluetooth. The task of such a thing is a [`Placed`](../../firmware/src/placed.rs) future. When there is no room, its owner says so, or tries again.
- **What only goes step after step has one stack for all of it.** Such work, of any task, is plain code that runs there one after the other, in 4 KB, and no task keeps room for its own. [Waiting](waiting.md) says what goes there and what has a stack in the arena.
- **What everybody waits for is there once.** All desks of the card pass on [one sheet](../../crates/ports/src/card/desk.rs) of 512 bytes, because the card answers one at a time. So one more desk costs 168 bytes. An asker that does not fetch its answer in 100 ms loses it, and the next one gets the sheet.
- **What nobody else reaches is [beside the second core](../../firmware/src/beside.rs):** the shell and what the person chose, 12,208 bytes with 1,296 to spare, and in the second half of that memory the keeper of the card, the store, whoever has the radio and whoever runs the jobs, 11,000 bytes with 264 to spare. The picture of a program that has the display is with the open areas, for as long as it has it. That is what the light radio stack leaves. With another radio stack they are in the arena, for good, and a part from the card gets as much less. The DMA of the card reads and writes the blocks of its keeper there, which works in the emulator. That the chip lets it is **Assumed**, so it is one of the first things to try on a device.
- **The log stays,** in 2 KB that no start clears, because its last lines are what explains a crash. In the arena the stack of who writes the crash down could be on top of them, and a reset erases what is beside the second core.

**Little of these 56 KB is left:** with 14 KB for the stack it is less than 3 KB, before what comes next. These parts are not started yet. They were counted one by one on branches of their own (December 2026):

| What | Always there | In the arena, while it works |
| --- | ---: | ---: |
| The link to a program, and what it leaves for the store | 3,680 | 21 KB, with the console |
| The themes | 60 | 3.4 KB, the task that changes one |
| The keyboard and the iButton port | 1,550 | |
| The rings of a signal | | 4 KB, or 8 for 125 kHz |
| The card as a disk of the computer | | 1.5 KB, and its role |

So they do not fit yet: they take 5.2 KB, and that and 1 KB more has to leave this memory first, or the deepest calls have to get shorter. The last column has to stay in the arena too: with the tasks of the theme, the disk and the machine in a `static`, the parts would not fit. The host of apps is not in the table, because it was not linked yet. An app itself is a part from the card. The areas do not count either: an open one is in the arena.

**A job asks through ports, and gives everything back however it ends.** What takes time, such as learning a signal, is an `async` function that knows no driver. One place starts it, stops it and numbers it, for a person and for a program alike ([Jobs](jobs.md)).

**A protocol never waits.** It is given pulses, or pieces of a file, and gives back what it found, so the same code runs against a capture and against a radio. Waiting for a card or a timer is up to whoever has it. Nothing has to fit in memory as a whole: a signal is sent a piece at a time from a `Source`, and a line of a file can be longer than the room there is for it.

**Files stay compatible.** The formats are described in upstream's `documentation/file_formats`. They are part of our contract with the person.

**A save copies what it does not change.** A new file is made of ranges of the old one, byte by byte, and of the lines that are new. So a comment, and a field that only another firmware knows, are still there after a change here. Upstream writes some files again from what it understood of them, and loses the rest.

**The file system is our own.** Every key can stop what is going on, and that means ending a call wherever it waits. We ran the crates that write files without a heap on images of cards, cut the power before each write, and dropped the call at each wait where the crate has any (December 2026). With `deluge-embedded-fatfs`, `exfat-slim` and `sdmmc-async`, a dropped call could lose a file, or leave it under no name or cut short, and with `sdmmc-async` one could lose the whole card. `hadris-fat` recovers from a dropped call on FAT, but not from a power cut in a rename, and it cannot write exFAT without a heap, which is what cards over 32 GB come with. `file_allocation_table` has no `async`, no exFAT, and leaves two names after the same cut. So [`crates/storage`](../../crates/storage) makes one promise for FAT12, FAT16, FAT32 and exFAT: stopping any call at any point leaves the card as if the call was done or was never made.

It holds because a change is first prepared where nobody sees it, in clusters that belong to no file and entries that are not in use. Then it is decided at once, with no wait in between, as a short list of bytes to write. The next call, whatever it is, completes a decided list and gives back what belongs to an undecided one.

A power cut leaves nobody to complete the list, so most lists are in an order that can stop after any block: the block that makes the others count goes last. A few cannot. In a rename, a file has its new name and still the old one for a moment. Such a list is first saved in a hidden file, `OXIFLIP.LOG`, and the next mount completes it. It does so only if the block that makes the change was written, and if nobody touched those same files since. That is a block that comes out different, or nobody could tell. Until it is written nothing had changed for anyone, and a computer may have given the clusters to a file of its own, or deleted the folder. A card can have no room for the hidden file, or something else with its name, or a block that no longer works. Then a change that needs it is refused with the reason, and everything else still works. What has the name is a file like any other: it can be read and deleted, but nothing can be saved over it.

The table of FAT12 gets by without the hidden file, although one of its numbers can lie across two blocks. Such a number never goes from one cluster to another, only between the end of a file and a cluster, and we choose a cluster that keeps every half-written number an end too, for any system that reads it. Half of the free clusters fit, or one in 32, by which half comes first.

`unmount` is the call before a card is taken out or given to a computer: it completes what is pending. A mount trusts only the card, never what was in memory, because the card may have been changed elsewhere in between. So a mount without an unmount is the same as a power cut. For the same reason, a card that lost its power is gone until the next mount, even if it is back at once.

These limits are known:

- A power cut, or a mount after a call that was stopped with nothing in between, can leave clusters marked as in use that no file has, or parts of a name that every system skips. It costs space, and a computer can check the card to get it back. A long copy becomes a file of what there is so far every 64 KB, in a folder that the next job empties, so it cannot lose more than that.
- If the card goes to another device right after a cut, before we mount it again, a file that was being renamed, moved or put in the place of another can show under both names. Whoever deletes one of them there also takes the bytes of the other, and a mount cannot undo that.
- On exFAT, the entry of a file can lie across two blocks. If a change to it is cut between them and the card goes to another device before we mount it, FatFs cannot list that folder, and `fsck.exfat -y` deletes the file, with what it had before too. A mount of ours that comes first repairs it. FatFs leaves the same when its own write is cut there (**Verified** on a computer).
- If a block of a folder can still be read but takes no write again, and a rename was cut there, every mount tries to complete it, and every change after that gives `Damaged`. From then on the card can only be read. To give up instead would leave two names for the same bytes, and nobody would know that deleting one takes the other.
- On FAT12, a file or a folder can be told that the card is full while there is still room, when its last cluster is one of the few whose number lies across two blocks and none of the clusters that fit is free. On cards of 1 and 2 MB this happened with up to 14% free. A new file or a `Save` still takes that room. For the same reason a file that was cut shorter can keep more clusters than it needs, until it grows again.
- Writing over the middle of a file is only whole for each block of 512 bytes, so a file that must never be half new is replaced with a `Save`.
- A file whose size or first cluster cannot be true is refused as damaged, and deleting it frees nothing. A wrong size on exFAT that still fits on the card cannot be told from a right one, so deleting that file can free clusters of another.
- Upstream cannot read the root of an exFAT card once it has more files than fit in one cluster (**Verified** with its code on a computer). Ours can make such a root. It does read other folders that we made longer than that.

**Numbers in a file are read strictly.** Upstream takes the `38000` of `38000Hz`, ignores values that are left over, and reads any word that is not `true` as `false`. Here each of these is an error with its line, because a signal that is sent wrong is worse than one that is not sent. What is between two values is space, a comma, or a comma and then space, because Momentum has recordings with commas and reads them. Two commas with no value between them are an error. A `nan` in a number with a point is no value, and not an error: Momentum writes it when it does not know the number.

**The radio stack is ST's.** It is a closed binary from ST that already comes on the device. We talk to it. Only an update that the person confirmed on that screen may replace it, and nothing does before the first tests on a device.

**An agent is a person's hands, not a guest.** Once a person pairs an agent on the device, it can do what the person can, without a question each time. A question that comes every time gets a yes without being read, and stops the work that the agent was asked to do alone. What protects the person is the pairing itself, which happens on the device, a display that says who is acting, and Back, which stops it. It goes through the shell as a key does, to what the picture says that OK does, and its `Permit` says that it was the agent. [Agents](agents.md) has the protocol, the pairing and what is still missing.
