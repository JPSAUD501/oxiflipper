# Architecture

```mermaid
flowchart LR
  subgraph computer["Builds and is tested on a computer"]
    design["crates/design<br>every piece of the interface"]
    ui["crates/ui<br>screens, languages"]
    gallery["crates/gallery<br>the pieces at work"]
    sim["crates/simulator<br>draws the pictures"]
    storage["crates/storage<br>the SD card and its files"]
    later["one crate per protocol family<br>or file format, as they come"]
  end
  fw["firmware<br>the chip and its peripherals"]
  ui --> design
  gallery --> ui
  sim --> ui
  sim --> gallery
  fw --> ui
  fw -. to come .-> storage
  fw --> later
```

The arrows point at what a crate depends on. Nothing depends on `firmware`.

## One boundary: hardware or not

Everything that can be decided without the hardware lives in a crate that builds on a computer. `firmware` reads the hardware, hands over values, and carries out what comes back. A decoder takes the lengths of pulses and returns what it recognized. The code that times those pulses is in `firmware`.

This is what makes the project testable. A protocol is checked against captures in milliseconds, a screen is checked by looking at an image, and the part that needs a device stays small.

## Decisions

**Embassy, with no operating system.** Each task is an `async` function, and waiting for a key, a timer or a transfer lets the others run. Upstream gives each task a thread with a stack of its own, which is where much of its RAM goes. The price is that a task that never waits holds up the rest. So timing that cannot slip, such as the edges of a signal, belongs to a timer, a DMA channel or an interrupt.

**One state, drawn whole.** What the person is looking at is one value. A key or the time changes it, and it is drawn as a full frame. A frame is 1 KB, so there is nothing to gain from tracking what changed, and a screen cannot be left half drawn.

**One shell around every screen.** [`Shell`](../../crates/ui/src/shell.rs) has the keys, the time, the quick panel, the lock and the signals. A screen says what it is like: whether it is at work or asks something, and when it goes on by itself. What a radio, a cable or a mod brings comes in by one door, `Shell::happened`. The shell does the rest: Back stops the work before it leaves, a held one does so before the panel opens, no key lands on a screen it was not meant for, nothing starts behind the lock, and the light ends with what it says. Whoever sends, whether by radio, to a reader or to a computer, only goes by `Shell::may_send`. An action that says it sends, `Action::sends`, has to start it, done by the person on the picture that shows it, and not a screen, an event or the answer to something else, and it is over as soon as anything covers the screen that sends, something else takes its place there, or the key is up when it was to be held. A key of a remote is one command, and `Shell::command` gives it once: only for a key that the picture shows, and never for an event. Whoever sends asks after every key and tick, because the next one takes it back. So who writes a screen does not have to remember any of it, and cannot forget. The gallery runs in the same shell.

**A screen says what, and `design` decides where.** A screen gives a `View`: a title, a content and what OK does. One place lays it out for each way to hold the device, so no screen handles portrait by itself. A mod will give the same `View` from its own side of the sandbox, as data, and will look and turn like the rest without being trusted with the display.

**No `.fap` apps.** Running apps made for other firmwares means offering their C interface, with thousands of functions and the memory model behind them, and that would decide our architecture for us. The apps that upstream ships are written again, on a platform of ours. What we keep compatible is the person's files, which are the part they cannot get back.

**Not all of our own code lives in flash.** Upstream fills the 860 KB that the radio stack leaves, and already keeps more than half a megabyte of its own code on the SD card (**Read** in its release `mntm-012`). We expect to have to do the same (**Assumed**: the size of our own code is not measured yet). So an area that is not needed to start the device, to use it without a card or to recover it can be built as a module that is loaded from the card. A module is ours, comes from the same commit as the firmware, and is refused when it does not. A table that can live on the card is not compiled in without need. How modules are loaded is still to be proven, so nothing may count on it yet. What it asks of the code today is that each area has a narrow door.

**Files stay compatible.** The formats are described in upstream's `documentation/file_formats`. They are part of our contract with the person.

**The file system is our own.** Every key can stop what is going on, and in `async` code that means dropping a call wherever it waits. We ran the crates that write files without a heap on images of cards, cut the power before each write, and dropped the call at each wait where the crate has any (December 2026). With `deluge-embedded-fatfs`, `exfat-slim` and `sdmmc-async`, a dropped call could lose a file, or leave it under no name or cut short, and with `sdmmc-async` one could lose the whole card. `hadris-fat` recovers from a dropped call on FAT, but not from a power cut in a rename, and it cannot write exFAT without a heap, which is what cards over 32 GB come with. `file_allocation_table` has no `async`, no exFAT, and leaves two names after the same cut. So [`crates/storage`](../../crates/storage) makes one promise for FAT12, FAT16, FAT32 and exFAT: dropping any call at any point leaves the card as if the call was done or was never made.

It holds because a change is first prepared where nobody sees it, in clusters that belong to no file and entries that are not in use. Then it is decided at once, with no wait in between, as a short list of bytes to write. The next call, whatever it is, completes a decided list and gives back what belongs to an undecided one.

A power cut leaves nobody to complete the list, so most lists are in an order that can stop after any block: the block that makes the others count goes last. A few cannot. In a rename, a file has its new name and still the old one for a moment. Such a list is first saved in a hidden file, `OXIFLIP.LOG`, and the next mount completes it. It does so only if the block that makes the change was written, and if nobody touched those same files since. That is a block that comes out different, or nobody could tell. Until it is written nothing had changed for anyone, and a computer may have given the clusters to a file of its own, or deleted the folder. A card can have no room for the hidden file, or something else with its name, or a block that no longer works. Then a change that needs it is refused with the reason, and everything else still works. What has the name is a file like any other: it can be read and deleted, but nothing can be saved over it.

The table of FAT12 gets by without the hidden file, although one of its numbers can lie across two blocks. Such a number never goes from one cluster to another, only between the end of a file and a cluster, and we choose a cluster that keeps every half-written number an end too, for any system that reads it. Half of the free clusters fit, or one in 32, by which half comes first.

`unmount` is the call before a card is taken out or given to a computer: it completes what is pending. A mount trusts only the card, never what was in memory, because the card may have been changed elsewhere in between. So a mount without an unmount is the same as a power cut. For the same reason, a card that lost its power is gone until the next mount, even if it is back at once.

These limits are known:

- A power cut, or a mount after a dropped call with nothing in between, can leave clusters marked as in use that no file has, or parts of a name that every system skips. It costs space, and a computer can check the card to get it back.
- If the card goes to another device right after a cut, before we mount it again, a file that was being renamed, moved or put in the place of another can show under both names. Whoever deletes one of them there also takes the bytes of the other, and a mount cannot undo that.
- On exFAT, the entry of a file can lie across two blocks. If a change to it is cut between them and the card goes to another device before we mount it, FatFs cannot list that folder, and `fsck.exfat -y` deletes the file, with what it had before too. A mount of ours that comes first repairs it. FatFs leaves the same when its own write is cut there (**Verified** on a computer).
- If a block of a folder can still be read but takes no write again, and a rename was cut there, every mount tries to complete it, and every change after that gives `Damaged`. From then on the card can only be read. To give up instead would leave two names for the same bytes, and nobody would know that deleting one takes the other.
- On FAT12, a card that is nearly full can say so for a file or a folder that cannot grow into the few clusters that are left. A new file or a `Save` still takes them. For the same reason a file that was cut shorter can keep more clusters than it needs, until it grows again.
- Writing over the middle of a file is only whole for each block of 512 bytes, so a file that must never be half new is replaced with a `Save`.
- A file whose size or first cluster cannot be true is refused as damaged, and deleting it frees nothing. A wrong size on exFAT that still fits on the card cannot be told from a right one, so deleting that file can free clusters of another.
- Upstream cannot read the root of an exFAT card once it has more files than fit in one cluster (**Verified** with its code on a computer). Ours can make such a root. It does read other folders that we made longer than that.

**The radio stack stays as it is.** It is a closed binary from ST that already comes on the device. We talk to it and never replace it. The Embassy crate for it, `embassy-stm32-wpan`, has only an empty release on crates.io (**Verified**, December 2026), so Bluetooth will mean pinning a revision of Embassy's repository.

**An agent is a person's hands, not a guest.** Once a person pairs an agent on the device, it can do what the person can, without a question each time. A question that comes every time gets a yes without being read, and stops the work that the agent was asked to do alone. What protects the person is the pairing itself, which happens on the device, a display that says who is acting, and Back, which stops it. The rules of `Shell::may_send` above are for keys pressed on the device. A paired agent needs a way of its own through the shell, which does not exist yet.
