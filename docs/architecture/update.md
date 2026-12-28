# Update and recovery

How a firmware takes the place of another one, and what the device does when that goes wrong. Nothing here ran on a device yet. What is **Read** comes from Momentum at `mntm-012`, unless it names another source.

## What is in the flash

| Pages | What | Who writes it |
| --- | --- | --- |
| 0 to 5, 24 KB | The **resident part**. It runs first, every time, and starts the firmware, the updater of the card or the recovery | Only an installation that comes from another firmware |
| 6 and 7 | The **journal**: what was being done to the firmware | The resident part and the updater |
| 8 to 203, 784 KB | The firmware | The updater |
| 204 to 208, 20 KB | The letters and icons that the person chose | Nobody yet |
| 209 to 214, 24 KB | The [store](#the-store), with what has to outlive a restart and an update | The firmware, and no update of ours |
| 215 and up | ST's radio stack, and what ST keeps there | Nobody here |

**The resident part is why an update cannot leave the device without a way on.** Momentum's firmware fills all of its 860 KB and writes over itself from RAM, so a loss of power on the way leaves nothing that starts, and a computer has to help. Ours costs 32 KB, and as long as it is there the device goes on by itself. An update of ours never erases it, so what is wrong in it stays wrong until somebody installs all of the flash. That is the reason to keep it small and to put nothing in it that can wait.

**It only reads the card.** We measured what it could be made of, with the settings for size, before it was written:

| | Flash |
| --- | --- |
| The driver of the card alone | 7 KB |
| The driver and all of `crates/storage`, which can write | 37 KB |
| The driver and a reader of its own, for FAT12, FAT16, FAT32 and exFAT | 15 KB |
| The same, with what finds and checks the updater | 18 KB |

So it has the reader of its own, [`disk.rs`](../../crates/rescue/src/disk.rs), and all of it takes 23.6 KB with the journal, the keys, the light and the radios. The updater runs from RAM and has the real crate, because it writes.

**It has no pictures.** It says what it does with the light, which costs 1 KB and works when the display does not.

**First it holds the wires that do something by themselves.** A restart lets go of all pins. So weak pulls of the power controller keep the motor, the speaker, the infrared light and the RFID coil low, and the display out of its reset, until somebody drives them. They outlive a restart (**Read** in upstream), so they also hold in ST's bootloader and under any firmware that this one starts, and nobody else has to set them. It takes 88 bytes.

**Then it stops both radio chips.** A restart of the processor does not reach them, so one that was sending when a firmware hung goes on with that (**Read** in the wiring, not seen on a device). It tells them over plain pins, in 0.5 KB, and the updater does the same, because another firmware can have started it. A start gets 3 to 4 ms longer by it, or 28 to 45 with a CC1101 that never says that it is ready, by the instructions that ran in the emulator and what the manual of the core says of each.

## The store

**The settings are in the flash and not on the card,** because the lock, the alarms and the pairings have to be there without one. [`oxiflipper-kept`](../../crates/kept/src/lib.rs) keeps small values there, each under its name, and says how they lie in the pages. [`store.rs`](../../firmware/src/ports/store.rs) of the firmware is the way there for everything else, and [its table](../../firmware/src/ports/store/table.rs) has a line for each value. The firmware keeps the settings of the shell and the beacon there.

- **The store and the [theme](packs.md#prepared-once-and-kept-in-the-flash) have the last pages that are ours,** and [`Page`](../../crates/rescue/src/flash.rs) has their numbers. A place right behind the firmware would move with each build, and a larger one would write over it.
- **An update writes only the pages that its package has.** So the store stays as long as no firmware of ours has any of these pages, and one that would does not link: `memory.x` ends the firmware before them. The updater refuses a package that says it is ours and reaches them.
- **What changes counts at once, and is written later.** An erase stops the processor for some 22 ms, so nothing is erased until no key was pressed for a while, and nothing is written while something goes on whose time counts. Of a value that changes many times meanwhile, only the last one is written. Whoever turns the device off or starts it again waits until all of it is there, so only a battery that is taken out can lose the last change.
- **A piece that lost its power raises an interrupt that cannot be masked** when it is read. Embassy's driver of the flash has the one handler for it, and hands an error to whoever reads through that driver. So nothing reads these pages in another way, and for the store it is a place without a value.
- **All settings have room, also when each one is changed to its longest value.** The limit of their line in the table is counted from the settings themselves when the firmware compiles, so an area whose settings go over what the store or the memory has does not build. A setting takes 4 bytes and its value, because the store has [a number for its name](../../crates/choices/src/form.rs) and not the name, and only those that are not as on a new device are there. Two names with the same number do not compile either.
- **What cannot be kept has one answer for all.** With every value at its longest the store still has room, so only a worn or failing flash refuses one. That value counts until the device turns off, and [one notice](../../areas/settings/src/unkept.rs) says so, whatever it was. A value that has no room yet in the memory where it waits is given again a moment later, and nobody hears of it.
- **It outlives the device in normal use.** The datasheet promises 10,000 erases of a page (**Read**, DS11929). A day with 30 changed settings, 20 changes, 50 times locked and opened, 20 connections, 3 changes to who paired and 10 logins erases each page about 0.7 times, so it lasts 37 years; [a test](../../crates/kept/tests/power.rs) has those numbers. What makes it shorter is a store that is nearly full, because all that counts is written again each time that a half is. With 600 bytes of settings, eight programs and a full list of phones it is about 18 years at the same pace, and 3 with every value at its longest.
- **A value that cannot be used is left out alone.** The log says which one, that area starts as if the person had never set anything there, and the others are as they were. Only the lock does not take a value that is damaged or missing for none: then [nothing opens the device](../design/shell.md#behind-the-panel-and-the-lock).
- **Every store begins with the record of the lock,** of a device that is open, whoever keeps something first. `Store::begin` asks for that value and there is no store without, so nobody has to remember the order. The number of a half is written last. So a store that was cut before it is no store yet, and nothing of a person was in it. With the number, a lock that is missing was lost.
- **Numbers that are damaged do not make a store a new one.** Its values still count, and so does the passcode. Only when its first page has nothing left that can be read, it looks like that of a new device.
- **A reset is one step, too.** It fills the half that does not count with what the next start has to find: a lock that is open and says what was deleted, and the settings after a reset. The number of that half is what deletes everything, and until then all is as it was. After it the other half is erased, and each start does that again until nothing is left there.
- **Another firmware takes them.** Momentum fills all of its 860 KB, and whoever comes back from it finds an empty store, or one from before if its pages were not written. Then the copy of the settings on the card is what brings them back.
- **What lies there is not locked.** The passcode, the pairings of phones, the secrets of paired programs and the one that [the keys of the apps](sandbox.md#the-key-of-an-app) come from are there as plain bytes. Whoever opens the device, or reads its flash over the pins for debugging or with ST's bootloader, has all of them. The lock keeps out someone who picks the device up, and not someone who takes it to a computer.

## What a card brings

[`crates/choices`](../../crates/choices/src/lib.rs) stands between the shell, the store and the card, and [`settings.rs`](../../firmware/src/platform/settings.rs) reads each card with it.

- **The settings of Momentum are taken over once.** What a person chose there counts here, and a number that is no choice here becomes the closest one. A setting that is as on a new Momentum was no choice, and neither is one here that is as on a new device. What was chosen here stays. The files stay as they are, for the day when the person goes back.
- **That it was done is in the same value as the settings,** so a lost battery cannot leave one without the other. After that no card is asked again, whoever had it. After a reset of the settings the mark has to be there too, or the next start would bring the old ones back. The store writes it with the reset.
- **A restore counts more than what was chosen here,** because the person asked for it. But an update puts the same files back each time, so what was taken over before is known by its sum and not taken again.
- **Two files are of both firmwares,** the options of BadUSB and the name of the remote, because a person can use both. The side that changed since they were the same counts, and when both did, the one here. A layout that is not on the card is the usual one, as in Momentum.
- **Anybody can write a file,** so a setting that only the person may change is not taken from one. The device asks them, once for all of them, and a restart in between does not lose the question. A locked device takes nothing at all until it is open.
- **A file that is damaged gets another name beside its own,** `.old1` to `.old9`, and the person hears of it. One of another kind or version may be right for another firmware, so it stays, and only the log says so.
- **Files under the names of older firmwares get those of today,** also from Xtreme and Unleashed. When both are there, the old one stays where it is.

What this build has no setting for is left out and not asked for again. The two screens, for the question and for a damaged file, are not here yet.

## The updater

It is loaded to the start of the RAM and started there, in the way that Momentum starts its own (**Read** in `targets/f7/src/update.c`). So a Momentum can install Oxiflipper with nothing but a package on the card. It takes 120 KB, and Momentum's takes 118 KB. The place has room for 128 KB, and the stack and 54 KB of work have to fit behind it.

**The updater of another firmware is never started.** Its last part would write the option bytes and ST's radio stack. Our updater reads the package of the other firmware and writes its flash itself. What comes after that is up to the other firmware, which does it when it starts: it brings back the settings that we saved for it and puts its files on the card. A copy of our updater stays in `update/.updater`, because the package of another firmware has none that could go on after a cut.

**Its code does not wait.** `async` functions as large as an installation cost 14 KB of flash and 50 KB of stack more here, where nothing else runs. What the firmware calls too is still `async`: the check of a package, the files and the settings. It reaches the card through the trait [`Files`](../../crates/update/src/card.rs), because the updater has the card for itself and an area of the firmware shares it with everything else.

## What is never written

**The only name for a place in the flash is a [`Page`](../../crates/rescue/src/flash.rs),** and there is none after the last one that is ours. The driver looks once more where the radio stack of this device starts, in the option bytes (`SFSA`). So no package, however it is made, reaches the radio stack, the keys that ST keeps there, the one-time memory or the option bytes. They are compared with what the package expects, and that is told. A package with a piece for any of them is refused before the first write, where Momentum skips the piece without a word.

**An update of ours leaves the theme and the store alone.** `Page` has their borders from [`memory.x`](../../firmware/memory.x), where the linker keeps the firmware out of them, and a package of ours that reaches them is refused. Another firmware takes those pages as its own. So when ours comes after it, they can have anything in them.

ST's radio stack in a package is checked with the rest of it, and left where it is. Whoever knows which one the second core has gets told whether the package has another. The updater does not start that core, so only the firmware can ask it.

## A cut at any moment

The updater notes in the journal that the firmware is not whole, writes page after page, reads all of them back, and notes that it is. After a cut, the resident part finds the note and starts the updater again, which leaves alone every page that is right already.

| The way | What a cut leaves |
| --- | --- |
| From one Oxiflipper to the next | The old one, or an update that goes on by itself when the card is there. Without the card, the recovery |
| From another firmware to ours | The same, except while the first six pages change. Then only ST's bootloader starts |
| From ours to another firmware | The same, except while its first eight pages are written, which come last |

- **The two exceptions need a computer,** and nothing can be done about it: the other firmware needs those pages for itself. It is 1% of the time. The first page is erased before the others and written last, so that the chip finds no program and starts ST's bootloader instead of half a one (**Read** in RM0434, 2.3, the check for an empty flash).
- **A page that lost its power can read as right and lose that later.** So when an update goes on, the last page that looks right is written again.
- **Reading such a page can stop the core** with an error that cannot be masked. Both programs listen for it and take the page as unread.
- **A package with files alone** notes that they come next, so a cut goes on there as well. When they cannot be put in at all, the firmware starts without them, because it is whole.

**A new firmware is on trial.** It says that it works 5 s after its first picture, in a word beside the clock ([`trial.rs`](../../firmware/src/trial.rs)). The [store](#the-store) was opened by then. A missing or broken card does not count against it. One that was started three times and never said so leads to the recovery. The word does not need power to be safe: without a battery the trial begins again.

## Files

Files are unpacked to `update/.new`, compared with their list, and moved into place, and the list comes last. Files that came with the version before and are not in the new one are taken away. If the person changed one, it goes to `.trash`, and no other file of theirs is touched.

The settings are saved to `backup.tar` beside the package, in the shape that Momentum has. `update/.last` says how the last update ended: the package, whether it worked, the step, the reason and the file that it is about, and the number that Momentum shows for the same. It also says how many files of the person went to the trash.

## How a firmware asks for an update

It writes the path of the package to `.fupdate` in the root of the card, puts the mode for an update into the words beside the clock, and restarts. The file, the place and the numbers are Momentum's (**Read** in `lib/update_util/update_operation.c` and `targets/f7/furi_hal/furi_hal_rtc.h`), so each firmware can start what the other one left. [`Mode`](../../crates/rescue/src/boot.rs) has them.

**All that speaks against a package is known before anything is written.** [`oxiflipper-packages`](../../crates/packages/src/install.rs) reads the package to its last byte and gives everything at once, so nobody plugs in a cable to hear then that the card is full:

| What it finds | What happens |
| --- | --- |
| It cannot be read, is not whole, is damaged, or is for another model | Refused |
| It would go where nothing of ours may be written, or has a radio stack and nothing else | Refused |
| Its files need more room than the card has | Refused. Another firmware puts in its files by itself, and looks for the room then |
| Less than 30% in the battery, and no cable | Refused, and looked at once more right before the updater starts |
| It is of another firmware, and no updater of ours is on the card | Refused, because the resident part would find nothing to start. Any package of ours in `update` is enough |
| It expects other option bytes | Only after a yes to that. They stay as they are |
| Nobody we know signed it | Only after a yes to that. Nothing is signed yet, so that is every package |
| It has another radio stack than the one that is there | The rest is installed, and the person is told that the stack stays. That is safe, because no package reaches the pages of the stack, and a Momentum that does not know the one it finds starts without Bluetooth (**Read** in `targets/f7/furi_hal/furi_hal_bt.c`) |

**The updater reads all of it again.** What the firmware found only counts until the restart, because the card can be another one by then.

**The port only starts the updater with a `Permit`,** which the yes on the device makes. [`ports/update.rs`](../../firmware/src/ports/update.rs) lends the 37 KB to unpack an archive from the arena while a package is read, and says so when they are not free. The word for the updater is written after the last picture, and the device ends as it always does.

**The person is told once how it ended,** by whichever of the two firmwares starts then. The updater writes `update/.last` anew each time, before the note in the journal after which the new firmware can start, and `update/.untold` beside it, which goes away when the person has seen it. When the power went between the yes and the updater, there is no word of the updater: `.fupdate` still waits and `update/.asked` says that it was asked for here. Then the firmware writes itself that it failed, takes `.fupdate` away and tells that. So no update waits that nobody remembers.

**A firmware has all of itself in the flash today.** Once some of its parts are on the card, [`Parts`](../../crates/packages/src/install.rs) gets a second value, and what is weighed and told has to say something about them.

[`areas/update`](../../areas/update/src/doing.rs) does that, and holds to more than the updater asks for:

- **It reads the whole package before it restarts,** so what is wrong is said on a screen, while the version of before is in use.
- **It does not begin below 30 percent without a cable.** A cut does no harm, but a device that is empty in the middle cannot go on.
- **It asks before every package whether the person trusts it,** because none has a signature yet. A program has to say `may_be_unsigned`.
- **It writes `update/.asked`:** which package, from which version, when, and whether a person or a program wanted it. The updater does not know these and `update/.last` does not have them, so the screen after the restart reads both. When they are not about the same folder, as after an installation from the recovery, only `.last` counts.
- **It takes `.fupdate` away** when the device is still there five seconds after it was told to restart, so that no update begins later that nobody expects.

What is new in a version is in `news.en.txt` and `news.pt.txt` beside the description. They are plain text, and a package without them has no such screen. `cargo bundle` does not write them yet.

**Files can be put back** from the package of the version in use, for as long as it is on the card. What is missing comes back at once. What is different asks first, because it may be the person's, and then theirs goes to `.trash`.

## The recovery

It comes when there is no firmware to start, when one never says that it works, when Left is held while the device starts, and when the firmware was told to go there.

| Light | What it does |
| --- | --- |
| Blue | Waits. OK installs the package that is on the card, Left starts ST's bootloader for a computer, and Back turns the device off |
| Purple | Reads or checks |
| White | Writes the flash |
| Red | It did not work. Then it waits again |

It turns itself off after ten minutes. If an update was cut, a card that is put in is enough, and nobody has to press a key.

## The package

A package is a folder, as Momentum's is. `cargo bundle` makes one in `target/bundle`:

- `updater.bin`, which any firmware for the Flipper can start.
- `firmware.dfu`, with the resident part, an empty journal and the firmware in one piece. A computer that writes it to a device with no way on brings everything back.
- `update.fuf`, which describes the others.
- `resources.tar.gz`, the files for the card: what is in [`assets/card`](../../assets/card), such as the examples of scripts, and with `--files FOLDER` also what is in there. `cargo libraries` puts the universal remotes and an example of a remote in `target/card`, so `cargo bundle --files target/card` has them.

With `--example NAME` it has one of the examples in the place of the firmware, for a trial.

`cargo firmware` still makes a program for the start of the flash, which a debug probe can write and which has no recovery. A package has no signature yet, so it says that it is whole and not who made it.

## How it is tested

- **On the computer,** against a pretend chip and a pretend card. The power goes at every write and at every erase, with the piece untouched, torn or weak, and after each the device has to start something. The packages of the tests were made by Momentum's scripts and by ours.
- **In the emulator,** [`run.py`](../../scripts/update-test/run.py) goes through whole updates with the battery taken out on the way, through the recovery with its keys and its light, and to a release of Momentum and back. It hears what both programs tell the radio chips before anything else, bit by bit, with a CC1101 that answers and with one that never does. With the bundle of [an example](../../firmware/examples/update_test.rs) it also goes the way of a person: a card with a package for each reason to refuse one, OK on the device, the updater, and what is told after it, also when the package gets damaged in between or the battery comes out. A step that fails says what it waited for, what the light did meanwhile, and where the firmware stopped. [Another one](../../scripts/store-test/run.py) takes the battery out while the store is written, and puts torn pieces in it. [`lock-test`](../../scripts/lock-test/run.py) does both to the lock, between wrong passcodes and while everything is deleted.

**What the emulator cannot say:** it takes a write whole or not at all, so a torn piece is only there where a test puts one, and the error that comes with it is as the manual says and not as a chip did it. Its radio chips sleep after what they were told, but none was sending, and the way that they hear plain pins is ours ([patch 30](emulator.md#what-our-patches-assume)). It does not look for an empty flash, so what the chip does then was not seen. ST's bootloader is only a place where it stops. It says nothing of how long a flash takes to erase, and nothing of a real card. Assumed until a device says so are the wait of 20 ms for the keys, and that the words beside the clock can be read before the slow crystal runs.
