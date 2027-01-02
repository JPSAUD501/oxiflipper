# Update and recovery

How a firmware takes the place of another one, and what the device does when that goes wrong. Nothing here ran on a device yet. What is **Read** comes from Momentum at `mntm-012`, unless it names another source.

## What is in the flash

| Pages | What | Who writes it |
| --- | --- | --- |
| 0 to 3, 16 KB | The **resident part**. It runs first, every time, and starts the firmware, the updater of the card or the recovery | Only an installation that comes from another firmware |
| 4 and 5, 8 KB | The **journal**: what was being done to the firmware | The resident part and the updater |
| 6 to 207, 808 KB | The firmware | The updater |
| 208 and 209, 8 KB | The letters and icons that the person chose | The firmware, once the person [chose some](packs.md#prepared-once-and-kept-in-the-flash), and no update of ours |
| 210 to 214, 20 KB | The [store](#the-store), with what has to outlive a restart and an update | The firmware, and no update of ours |
| 215 and up | ST's radio stack, and what ST keeps there | Nobody here |

[`memory.x`](../../firmware/memory.x) is the one place that says this. The build, the programs that install and the trials all read it from there.

**The resident part is why an update cannot leave the device without a way on.** Momentum's firmware fills all of its 860 KB and writes over itself from RAM, so a loss of power on the way leaves nothing that starts, and a computer has to help. Ours costs 24 KB, and as long as it is there the device goes on by itself. An update of ours never erases it, so what is wrong in it stays wrong until somebody installs all of the flash. That is the reason to keep it small and to put nothing in it that can wait.

**It only reads the card.** We measured what it could be made of, with the settings for size, before it was written:

| | Flash |
| --- | --- |
| The driver of the card alone | 7 KB |
| The driver and all of `crates/storage`, which can write | 37 KB |
| The driver and a reader of its own, for FAT12, FAT16, FAT32 and exFAT | 15 KB |
| The same, with what finds and checks the updater | 18 KB |

So it has the reader of its own, [`disk.rs`](../../crates/rescue/src/disk.rs), and nothing of what the driver has for writing is linked. All of it takes 14.6 KB with the journal, the keys, the light and the radios, because it also looks for names and lines byte by byte: what Rust brings for searching a text takes more than that code. The updater runs from RAM and has the real crate, because it writes.

**It has no pictures.** It says what it does with the [light](../design/interface.md#while-the-device-starts), which costs 1.2 KB and works when the display does not. A start gets 0.1 s longer by the three colors at its beginning, as upstream's does. The letters alone would take 8 KB, and it has little more than 1 left.

**First it holds the wires that do something by themselves.** A restart lets go of all pins. So weak pulls of the power controller keep the motor, the speaker, the infrared light and the RFID coil low, and the display out of its reset, until somebody drives them. They outlive a restart (**Read** in upstream), so they also hold in ST's bootloader and under any firmware that this one starts, and nobody else has to set them. It takes 88 bytes.

**Then it stops both radio chips.** A restart of the processor does not reach them, so one that was sending when a firmware hung goes on with that (**Read** in the wiring, not seen on a device). It tells them over plain pins, in 0.5 KB, and the updater does the same, because another firmware can have started it. A start gets 3 to 4 ms longer by it, or 28 to 45 with a CC1101 that never says that it is ready, by the instructions that ran in the emulator and what the manual of the core says of each.

## The store

**The settings are in the flash and not on the card,** because the lock, the alarms and the pairings have to be there without one. [`oxiflipper-kept`](../../crates/kept/src/lib.rs) keeps small values there, each under a number, and says how they lie in the pages. [`store.rs`](../../firmware/src/ports/store.rs) of the firmware is the way there for everything else, and [its table](../../firmware/src/ports/store/table.rs) has a line for each value. The firmware keeps the settings of the shell and the beacon there.

- **The store and the [theme](packs.md#prepared-once-and-kept-in-the-flash) have the last pages that are ours,** and [`Page`](../../crates/rescue/src/flash.rs) has their numbers. A place right behind the firmware would move with each build, and a larger one would write over it.
- **The pages are a ring, and one of them is always free.** What is kept goes behind everything else. When a page is full, the free one gets what still counts of the oldest page, and its own number last, which is what makes it count. Then the oldest is the free one. So a loss of power at any moment leaves each value as it was or as it is now, and a page that was cut is written again. Two halves, of which one waits for the other to be full, would take a page more for the same values.
- **Who judges a passcode counts the try first.** The record of the lock is there twice, one behind the other, so one damaged place does not bring back the one from before, with fewer wrong tries. What was written right before a loss of power can read as right once and be lost later, so the next start writes that part again before it relies on it.
- **An update writes only the pages that its package has.** So the store stays as long as no firmware of ours has any of these pages, and one that would does not link: `memory.x` ends the firmware before them. The updater refuses a package that says it is ours and reaches them.
- **What changes counts at once, and is written later.** An erase stops the processor for some 22 ms, so nothing is erased until no key was pressed for a while, and nothing is written while something goes on whose time counts. Of a value that changes many times meanwhile, only the last one is written. Whoever turns the device off or starts it again waits until all of it is there, so only a battery that is taken out can lose the last change.
- **A piece that lost its power raises an interrupt that cannot be masked** when it is read. Embassy's driver of the flash has the one handler for it, and hands an error to whoever reads through that driver. So nothing reads these pages in another way, and for the store it is a place without a value.
- **All settings have room, also when each one is changed to its longest value.** The limit of their line in the table is counted from the settings themselves when the firmware compiles, so an area whose settings go over what the store or the memory has does not build. A setting takes 4 bytes and its value, because the store has [a number for its name](../../crates/choices/src/form.rs) and not the name, and only those that are not as on a new device are there. Two names with the same number do not compile either.
- **What cannot be kept has one answer for all.** With every value at its longest the store still has room, so only a worn or failing flash refuses one. That value counts until the device turns off, and [one notice](../../areas/settings/src/guests.rs) says so, whatever it was. A value that has no room yet in the memory where it waits is given again a moment later, and nobody hears of it.
- **It outlives the device in normal use.** The datasheet promises 10,000 erases of a page (**Read**, DS11929). A day with 30 changed settings, 20 changes, 50 times locked and opened, 20 connections, 3 changes to who paired and 10 logins erases each page about 0.8 times, so it lasts 35 years; [a test](../../crates/kept/tests/power.rs) has those numbers. What makes it shorter is a store that is nearly full, because all that counts in the oldest page is written again each time. With 600 bytes of settings, eight programs and a full list of phones it is about 16 years at the same pace, and 6 with every value at its longest.
- **A value that cannot be used is left out alone.** The log says which one, that area starts as if the person had never set anything there, and the others are as they were. Only the lock does not take a value that is damaged or missing for none: then [nothing opens the device](../design/shell.md#behind-the-panel-and-the-lock).
- **Every store begins with the record of the lock,** of a device that is open, whoever keeps something first. `Store::begin` asks for that value and there is no store without, so nobody has to remember the order. The number of a page is written last. So a store that was cut before it is no store yet, and nothing of a person was in it. With the number, a lock that is missing was lost.
- **Numbers that are damaged do not make a store a new one.** Its values still count, and so does the passcode. Only when its first page has nothing left that can be read, it looks like that of a new device.
- **A reset is one step, too.** It fills the free page with what the next start has to find: a lock that is open and says what was deleted, and the settings after a reset. The number of that page says that none before it counts, which deletes everything, and until then all is as it was. After it the other pages are erased, and each start does that again until nothing is left there.
- **Another firmware takes them.** Momentum fills all of its 860 KB, and whoever comes back from it finds an empty store, or one from before if its pages were not written. Then the [copy of the settings](#what-is-in-a-copy-of-the-settings) on the card is what brings them back.
- **What lies there is not locked.** The passcode, the pairings of phones, the secrets of paired programs and the one that [the keys of the apps](sandbox.md#the-key-of-an-app) come from are there as plain bytes. Whoever opens the device, or reads its flash over the pins for debugging or with ST's bootloader, has all of them. The lock keeps out someone who picks the device up, and not someone who takes it to a computer.

## What a card brings

[`crates/choices`](../../crates/choices/src/lib.rs) stands between the shell, the store and the card, and [`settings.rs`](../../firmware/src/platform/settings.rs) reads each card with it. Only names and values go between the card and the shell. So all that knows the files is a [piece](pieces.md) that comes from the same card, and the device keeps no memory for it. When that piece does not come, nothing of the card counts: the settings stay as they are, and the country is the one of the factory or of the last card that was read.

- **The settings of Momentum are taken over once.** What a person chose there counts here, and a number that is no choice here becomes the closest one. A setting that is as on a new Momentum was no choice, and neither is one here that is as on a new device. What was chosen here stays. The files stay as they are, for the day when the person goes back.
- **That it was done is in the same value as the settings,** so a lost battery cannot leave one without the other. After that no card is asked again, whoever had it. After a reset of the settings the mark has to be there too, or the next start would bring the old ones back. The store writes it with the reset.
- **A restore counts more than what was chosen here,** because the person asked for it. What the copy has of [our own settings](#what-is-in-a-copy-of-the-settings) replaces all that were set here, and those that only the person may change are asked for as below. A copy without them only has what was chosen in Momentum. But an update puts the same files back each time, so what was taken over before is known by its sum and not taken again.
- **Two files are of both firmwares,** the options of BadUSB and the name of the remote, because a person can use both. The side that changed since they were the same counts, and when both did, the one here. A layout that is not on the card is the usual one, as in Momentum.
- **Anybody can write a file,** so a setting that only the person may change is not taken from one without a yes. The other settings count at once, because a program may change them too.
- **An answer is for what the question showed.** One question has room for eight settings, or for less when their values are long. The rest comes as the next one, for which the card is read again, so the device keeps only how many were answered. A card that goes takes its question with it, and asks again when it comes back or after a restart. Another card begins anew.
- **A locked device takes nothing at all** until it is open.
- **A file that is damaged gets another name beside its own,** `.old1` to `.old9`, and the person hears of it. One of another kind or version may be right for another firmware, so it stays, and only the log says so.
- **Files under the names of older firmwares get those of today,** also from Xtreme and Unleashed. When both are there, the old one stays where it is.

What this build has no setting for is left out and not asked for again. The screens are of [the settings](../../areas/settings/src/guests.rs), and [a test](../../crates/catalog/tests/taken.rs) has them with cards of Momentum.

**The order of a start** is part of this. The shell gets what the store has before it starts up, or it would begin with the wrong language and without its lock. Only then is a card read, because what is as on a new device counts as no choice. What is to be said of the start comes after both. In each round of the shell the lists of the card go first, and then the settings, which are also kept there. Before the device turns off they get one more round, and then the store writes.

## The updater

It is loaded to the start of the RAM and started there, in the way that Momentum starts its own (**Read** in `targets/f7/src/update.c`). So a Momentum can install Oxiflipper with nothing but a package on the card. It has a place of 140 KB, and one that is larger does not link. Behind it are 39 KB of work and a stack of 23 KB, of which the deepest way through the program takes 19, counted in what the compiler made.

**It takes 100 KB of them (January 2027), and stays small.** Momentum first takes as much memory from its heap as the file is long, in one piece. It does so before its scheduler and any thread of it run, from a heap that is all of its 192 KB of RAM after its own variables (**Read** in `targets/f7/src/main.c` and `stm32wb55xx_flash.ld`). That those variables take less than 45 KB is **Assumed**, and its own updater takes 118. So the program has only one copy of what reads files, packages and compressed data, no formatter for texts, no zeros that lie in it, no table of all the letters that there are, a table of 64 bytes for the sums of a package, a [copy of memory](../../firmware/rescue/src/memory.rs) that is short and not fast, and nothing of how a card is shared, of themes or of what a picture says beside its dots.

**It shows what it does,** because the person has nothing else to look at for minutes. The picture goes on with the one of the firmware, with every line in the same place: a dolphin over a sea that fills up, how long it still takes, and that the device stays on. Which step runs is only said when one fails, because a name for each would look like many things to wait for. The pictures cost about 14 KB, and 3 of them are the letters. [`oxiflipper-updating`](../../crates/updating/src/lib.rs) draws all of it with the pieces of `crates/design`, so `cargo screens` shows it too.

- **There is one bar for the whole update, and it never goes back,** not even when the installation begins again after a failure. It counts time and not bytes: the area of the firmware knows what a package has to read and to write, and how fast this card gave the last one, and [`pace.rs`](../../crates/updating/src/pace.rs) makes the share of the check and the time that is left out of both. The updater goes on from the two numbers in `update/.asked`. Another firmware leaves nothing, so then the bar begins at 0 and no time is said. How long a page takes to write, how long the restarts take and the 400 KB in a second of a card that nobody measured yet are **Assumed** until a device gives them. After a cut the bar begins again where the updater does.
- **A picture never stands between a write and its end.** It is sent between two things that are done, takes about 2 ms on the wire, and comes when a percent is full or five times a second, so that nobody takes a long step for one that stopped.
- **Nothing waits for the display.** It gets its picture over the bus that it shares with the card and never answers. When it does not work the update goes on, and the light says all that it said before.
- **A failure says what happened and what to do.** When there is a firmware, the picture stays for ten seconds or until a key, and then the version of before starts. When there is none, it stays, with OK to try again and Back to turn the device off, and it does so by itself after ten minutes. A card that came out has its own picture, and the update goes on when it is back. Which file it was is only told by the firmware afterwards: a name is wider than portrait, and what writes it is what the updater has no room for.

**The updater of another firmware is never started.** Its last part would write the option bytes and ST's radio stack. Our updater reads the package of the other firmware and writes its flash itself. What comes after that is up to the other firmware, which does it when it starts: it brings back the settings that we saved for it and puts its files on the card. A copy of our updater stays in `update/.updater`, because the package of another firmware has none that could go on after a cut.

**Its code does not wait.** `async` functions as large as an installation cost 14 KB of flash and 50 KB of stack more here, where nothing else runs. In the firmware the same code [waits on a stack](waiting.md). It reaches the card through the trait [`Files`](../../crates/update/src/card.rs), because the updater has the card for itself and an area of the firmware shares it with everything else.

## What is never written

**The only name for a place in the flash is a [`Page`](../../crates/rescue/src/flash.rs),** and there is none after the last one that is ours. The driver looks once more where the radio stack of this device starts, in the option bytes (`SFSA`). So no package, however it is made, reaches the radio stack, the keys that ST keeps there, the one-time memory or the option bytes. They are compared with what the package expects, and the person reads before the update that theirs stay as they are. A package with a piece for any of them is refused before the first write, where Momentum skips the piece without a word.

**An update of ours leaves the theme and the store alone.** `Page` has their borders from [`memory.x`](../../firmware/memory.x), where the linker keeps the firmware out of them, and a package of ours that reaches them is refused. Another firmware takes those pages as its own. So when ours comes after it, they can have anything in them.

ST's radio stack in a package is checked with the rest of it, and left where it is. Whoever knows which one the second core has gets told whether the package has another. The updater does not start that core, so only the firmware can ask it.

## A cut at any moment

The updater notes in the journal that the firmware is not whole, writes page after page, reads all of them back, and notes that it is. After a cut, the resident part finds the note and starts the updater again, which leaves alone every page that is right already.

| The way | What a cut leaves |
| --- | --- |
| From one Oxiflipper to the next | The old one, or an update that goes on by itself when the card is there. Without the card, the recovery |
| From another firmware to ours | The same, except while the first four pages change. Then only ST's bootloader starts |
| From ours to another firmware | The same, except while its first six pages are written, which come last |

- **The two exceptions need a computer,** and nothing can be done about it: the other firmware needs those pages for itself. It is 1% of the time. The first page is erased before the others and written last, so that the chip finds no program and starts ST's bootloader instead of half a one (**Read** in RM0434, 2.3, the check for an empty flash).
- **A page that lost its power can read as right and lose that later.** So when an update goes on, the last page that looks right is written again.
- **Reading such a page can stop the core** with an error that cannot be masked. Both programs listen for it and take the page as unread.
- **A package with files alone** notes that they come next, so a cut goes on there as well. When they cannot be put in at all, the firmware starts without them, because it is whole.

**A new firmware is on trial.** It says that it works 5 s after its first picture, in a word beside the clock ([`trial.rs`](../../firmware/src/trial.rs)). The [store](#the-store) was opened by then. A missing or broken card does not count against it. One that was started three times and never said so leads to the recovery. The word does not need power to be safe: without a battery the trial begins again.

## Files

Files are unpacked to `update/.new`, compared with their list, and moved into place, and the list comes last. Files that came with the version before and are not in the new one are taken away. If the person changed one, it goes to the trash of the card, from where the files area puts it back, and no other file of theirs is touched. The [parts](modules.md) and the [pieces](pieces.md) of the firmware in `oxiflipper/parts` are no files of anybody, so an old one just goes. All of this comes after the firmware is whole in the flash, so the one from before never starts without its own.

`update/.last` says how the last update ended: the package, whether it worked, the step, the reason and the file that it is about, and the number that Momentum shows for the same. It also says how many files of the person went to the trash. `update/.untold` is beside it until the person was told, and the firmware takes it away.

### What is in a copy of the settings

The settings are saved to `backup.tar` beside the package, in the shape that Momentum has, and to a file that the person chooses when they ask for a copy. Those of Momentum are files of the card. Ours are in the flash, so the firmware writes them to `.int/.oxi.settings` right before each copy, also before it hands over to the updater, which has no room to read the store. Momentum leaves that file alone. It has a mark, a version, the settings as the store has them, and a sum: a damaged one restores nothing, and one of a newer version says so.

**A copy has no secrets of ours,** and the screen says so. The passcode, the pairings of phones, the secrets of paired programs, and those of the login lie [plain in the flash](#the-store) and would be plain on a card that anybody can read. What is kept on the card with a key of the device, as for U2F, is no part of a copy either and stays where it is.

**The updater never puts any back.** An update of ours leaves them where they are, and another firmware brings back its own when it starts, as Momentum does.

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

**The port only starts the updater with a `Permit`,** which the yes on the device makes. [`ports/update.rs`](../../firmware/src/ports/update.rs) lends the 34 KB to unpack an archive from the arena while a package is read, and says so when they are not free. The word for the updater is written after the last picture, and the device ends as it always does.

**The person is told once how it ended,** by whichever of the two firmwares starts then. The updater writes `update/.last` anew each time, before the note in the journal after which the new firmware can start, and `update/.untold` beside it, which goes away when the person has seen it. When there is no word of the updater, `.fupdate` still waits and `update/.asked` says that it was asked for here. Either the power went before the updater began, or the card was gone when it had something to say. The journal knows which, so the firmware writes itself that the update failed, or that only its files are missing, takes `.fupdate` away and tells that. The new firmware adds what only it can know: that some settings of the version before cannot be read any more. [`untold`](../../crates/packages/src/after.rs) does all of that before the first screen looks, so no update waits that nobody remembers.

**A firmware without its files starts all the same,** because what it needs to show a screen and to repair itself is in the flash. [`Parts`](../../crates/packages/src/install.rs) has one value for that, and nobody is asked about it.

**The person gets the package that they asked for, or none.** When `.fupdate` is there and cannot be read, or names nothing, the updater says so and the version of before starts. Only a device without any firmware gets another package of the card then. A firmware from before there was that file leaves a number among the words beside the clock: which one of the things in `update/` it is, in the order that the card lists them (**Read** in `lib/update_util/update_operation.c`). It counts only when another firmware started the updater and there is no `.fupdate`.

Two areas ask for one: `areas/update`, and `areas/parts` for [what is missing on the card](#the-parts-on-the-card). What they share is in [`crates/packages`](../../crates/packages/src/lib.rs): it finds the packages, leaves the word for the updater, restarts, and reads afterwards how it went. `areas/update` holds to more than the updater asks for:

- **It reads the whole package before it restarts,** so what is wrong is said on a screen, while the version of before is in use.
- **It does not begin below 30 percent without a cable.** A cut does no harm, but a device that is empty in the middle cannot go on.
- **One press begins an update of ours,** on a page that says from which version to which, that nothing is lost, how long it takes and what is new. Whoever copied it to the card and opened its page has said yes by that, and a question before each update teaches to say yes without reading. The page ends with that no package is signed yet. The package of another firmware asks first, because it takes the place of this one. A program has to say `may_be_unsigned`.
- **It writes `update/.asked`:** which package, from which version, when, whether a person or a program wanted it, and for a repair which screen the person was on their way to (`For`). It also has the language, the way the device is held, the bar and the time that is left, for the updater, and how fast the card is, for the next update. `update/.last` has none of it, so the screen after the restart reads both. When they are not about the same folder, as after an installation from the recovery, only `.last` counts.
- **It takes `.fupdate` away** when the device cannot restart, or is still there a minute and a half after it was told to, so that no update begins later that nobody expects.

## What the person sees after it

`Shell::welcome` opens it at the first start after an update, over the first screen, which stays as it is while the card is looked at.

- **What is new** is in `news.en.txt` and `news.pt.txt` beside the description. They are plain text of at most 1024 bytes, with one thing in each line, and `cargo bundle` takes them from `assets/news`. Without them the person only reads that the update is there.
- **An update that did not work** says so there, and OK opens the whole story in `update.done`.
- **The pictures of a package** come after that, when it has any. They are in the format of Momentum, under the name in `Splashscreen`, or in `firstboot.bin` for a device that comes from another firmware. The updater copies them to `.int/.slideshow`, where Momentum has them too (**Read** in `applications/system/updater/util/update_task_worker_backup.c`), so pictures that one firmware leaves can be shown by the other. Our packages have none, because words can be read in both languages and in portrait.
- **Each comes once.** Both files are deleted when the person is at the end or leaves with Back. A file that is broken is deleted too, and nothing is said about it.
- **After the very first start** an update that worked is not told again, because the pages of the first start just said what this is.

`areas/update` has more room for the same, and is not in the firmware yet. The page of a version has all its lines under what it says first. `update.done`, and "What is new" under More, give each line a page of its own, with the picture of the same number out of the package beside it, at half its size. A picture with no line has all of the display.

**Files can be put back** from the package of the version in use, for as long as it is on the card. What is missing comes back at once, and so does a part or a piece of the firmware that is not as it should be. What is different asks first, because it may be the person's, and then theirs goes to the trash.

**The area comes in four parts,** because only one is in memory at a time: looking, installing, restoring and repairing. Checking a package and unpacking it are two steps for the same reason, and the second one unpacks with 32 KB behind it, which is as far back as an archive may point. The largest part is the one that installs. With the 34 KB to unpack in, its stack and the state of the area, it takes 109 KB, and the one that repairs 103. The [arena](modules.md#memory) has 136 KB, and the session of a program and the first screen hold 20 of them, so a program that is connected can ask for both (January 2027, counted and not tried on a device). There are about 7 KB to spare, so the installing part has only what checks and installs. Why an update did not work is said by the part that looks, and the ways into the recovery are in the one that repairs. No firmware shows the area yet, because none loads a part from the card.

## The parts on the card

Most areas are [modules](modules.md) on the SD card, and a card that is new, was formatted or comes from another version does not have them. [`areas/parts`](../../areas/parts/src/lib.rs) is what the person gets then instead of NFC. Its screens that say exactly what is wrong are such a module too. What puts the parts back has to work with nothing on the card, so that is always in the flash ([`bare.rs`](../../areas/parts/src/bare.rs), [`mend.rs`](../../areas/parts/src/mend.rs)). When not even the screens of this area are there, it shows its own, which say less and lead to the same place.

- **What is in the flash looks no further than it has to.** It stops at the first part that is not there, and only the module goes through all of them and tells a program how each one is.
- **It installs the package of the version in use once more.** The updater puts files on the card already, and it goes on after a cut. A second way to unpack them would have to be in the flash too.
- **It does not read the whole package first,** as `areas/update` does. The updater checks it before it changes anything, and the code for the check would have to be in the flash as well. So a package that is damaged is only found after the restart, and the screen says it then.
- **The package of this version goes before any other.** With only another version on the card it offers that one, and says that the Flipper changes to it.
- **After the restart** it looks at the parts again, and trusts that more than what the updater wrote. When all are there, one key opens the screen that the person wanted. It does not open by itself, because nothing opens over what the person sees without a key.
- **It never says "part".** The title is the area that the person wanted, and the sentence is about the SD card.
- **No code to scan for where the package is.** It is copied to the card with a computer, which does not read a code from this display, and what draws one costs flash. The steps say the address, and stay to be read while the card is out.
- **A paired agent** has the same with `parts.list` and `parts.repair`. A repair needs what an installation needs.

`update/.asked` tells the first start after a restart which of the two areas to open.

## The recovery

It comes when there is no firmware to start, when one never says that it works, when Left is held while the device starts, and when a paired agent sends the device there with `device.recovery`.

| Light | What it does |
| --- | --- |
| White and blue, by turns | Waits. OK installs the package that is on the card, Left starts ST's bootloader for a computer, and Back turns the device off |
| Purple | Reads or checks |
| White | Writes the flash |
| Red | It did not work. Then it waits again, or the firmware starts when there is one |

ST's bootloader has the same light. No program of ours runs then, so the part of the lights does it alone: it runs the small program that it was given before (`RECOVERY` in [`light.rs`](../../crates/parts/src/light.rs), **Read** in upstream's driver of the part). The trial of updates sees it go in the emulator, and nobody saw it on a device yet.

It turns itself off after ten minutes, and so does the updater when it has to wait. If an update was cut, a card that is put in is enough, and nobody has to press a key.

## The package

A package is a folder, as Momentum's is. `cargo bundle` makes one in `target/bundle`:

- `updater.bin`, which any firmware for the Flipper can start.
- `firmware.dfu`, with the resident part, an empty journal and the firmware in one piece. A computer that writes it to a device with no way on brings everything back.
- `update.fuf`, which describes the others.
- `resources.tar.gz`, the files for the card: the [parts](modules.md) and the [pieces](pieces.md) of the firmware, which are not in its flash, what is in [`assets/card`](../../assets/card), such as the examples of scripts, [our theme](packs.md#the-one-that-is-ours), and with `--files FOLDER` also what is in there. `cargo libraries` puts the rest in `target/card`, so `cargo bundle --files target/card` has it: the universal remotes, the lists of names that NFC and 125 kHz read, and examples of a remote, a tag, recordings and settings. `oxiflipper/origins.txt` goes with them and says whose work they are.
- `news.en.txt` and `news.pt.txt`, from `assets/news`, and `splash.bin` with `--pictures FILE`.

With `--example NAME` it has one of the examples in the place of the firmware, for a trial.

Beside it is a folder with the same name and `-programs`: the firmware, the resident part, the updater, the library of the parts, the pieces and the script engine, with what the compiler wrote for a debugger. It is about 60 MB, and never goes to a device. Whoever hands out a package keeps it, because the report of a crash has only addresses, and [`cargo crash`](hardware.md#what-outlives-a-restart) needs exactly these programs to say what is there.

`cargo firmware` still makes a program for the start of the flash, which a debug probe can write and which has no recovery. A package has no signature yet, so it says that it is whole and not who made it.

## A release

`cargo release v0.1.0 --twice` makes all of it in `target/releases`, out of that commit and nothing else. With `HEAD`, or any other revision, it is a trial, and has the commit in its names. It publishes nothing. The tag of a version does the same in [CI](../../.github/workflows/release.yml), adds [`oxi`](../../tools/oxi) for five kinds of computer, and ends in one draft that a person looks at and publishes.

| File | For |
| --- | --- |
| `.tgz` | qFlipper, which takes nothing but this ending for a whole update (**Read** in its source), the phone app and the web updater (**Assumed**), `oxi update send`, and a person who unpacks it into `update/` |
| `.tar` | The same without compression. The web updater of upstream gets one like it from each release (**Read** in upstream) |
| `.dfu` | The flash alone, for a device with nothing in it |
| `.elf` | `cargo crash` |
| `-theme.tgz` | The folder `asset_packs` with [our theme](packs.md#the-one-that-is-ours), for the card of a Flipper with Momentum. The one in the package plays only here |
| `LICENSES.txt` | What every crate that is linked into a program asks to be passed on. It is on the card too, in `oxiflipper/licenses.txt` |
| `NOTES.md` | What the page of the release says: the titles of the pull requests, and [what does not work yet](../install.md#what-does-not-work-yet) |
| `SIZES.md` | How much each piece takes, and how much it may |
| `oxi-...` | The program for a computer, one file for each kind |
| `SHA256SUMS` | Whether a download is whole, for all of these. There is no signature in the first release |

**The same tag makes the same bytes,** so anyone can check that a release is made of this source. `--twice` builds it a second time, in a folder with a longer name, with the crates of others downloaded again, in another time zone and language, and fails at the first byte that differs. The date in a release is that of its commit. The folders of the computer are cut from every program by a wrapper around the compiler, because cargo's own way to do it, `trim-paths`, is not stable yet. `--twice` cannot see what only another computer would change, such as the order in which a disk lists a folder: whatever reads one for a build sorts it.

**News on the display** come from [`assets/news`](../../assets/news), which each version writes anew. The titles of pull requests are too many for it, and in one language.

**There is one version, and one tag for it.** A person sees one Oxiflipper, so the firmware and `oxi` share the version of the workspace, and both builds refuse a tag that says another one. `release.yml` calls [one workflow](../../.github/workflows/release-firmware.yml) for the firmware and [one for `oxi`](../../.github/workflows/release-oxi.yml), because that is built on each kind of computer. They publish nothing, and only when both are done does the one draft come out of the files that they left. `cargo release` makes no `oxi`, and `--twice` says nothing about it.

## How it is tested

- **On the computer,** against a pretend chip and a pretend card. The power goes at every write and at every erase, with the piece untouched, torn or weak, and after each the device has to start something. The packages of the tests were made by Momentum's scripts and by ours.
- **In the emulator,** [`run.py`](../../scripts/update-test/run.py) goes through whole updates with the battery taken out on the way, through the recovery with its keys and its light, and to a release of Momentum and back. It holds what the updater shows against `docs/screens`, for a whole update and for a package that is damaged. It hears what both programs tell the radio chips before anything else, bit by bit, with a CC1101 that answers and with one that never does. With the bundle of [an example](../../firmware/examples/update_test.rs) it also goes the way of a person: a card with a package for each reason to refuse one, OK on the device, the updater, and what is told after it, also when the package gets damaged in between or the battery comes out. A step that fails says what it waited for, what the light did meanwhile, and where the firmware stopped. [Another one](../../scripts/store-test/run.py) takes the battery out while the store is written, and puts torn pieces in it. [`lock-test`](../../scripts/lock-test/run.py) does both to the lock, between wrong passcodes and while everything is deleted.

**What the emulator cannot say:** it takes a write whole or not at all, so a torn piece is only there where a test puts one, and the error that comes with it is as the manual says and not as a chip did it. Its radio chips sleep after what they were told, but none was sending, and the way that they hear plain pins is ours ([patch 30](emulator.md#what-our-patches-assume)). It does not look for an empty flash, so what the chip does then was not seen. ST's bootloader is only a place where it stops. It says nothing of how long a flash takes to erase, and nothing of a real card. Assumed until a device says so are the wait of 20 ms for the keys, and that the words beside the clock can be read before the slow crystal runs.
