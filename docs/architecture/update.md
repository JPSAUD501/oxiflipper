# Update and recovery

How a firmware takes the place of another one, and what the device does when that goes wrong. Nothing here ran on a device yet. What is **Read** comes from Momentum at `mntm-012`, unless it names another source.

## What is in the flash

| Pages | What | Who writes it |
| --- | --- | --- |
| 0 to 5, 24 KB | The **resident part**. It runs first, every time, and starts the firmware, the updater of the card or the recovery | Only an installation that comes from another firmware |
| 6 and 7 | The **journal**: what was being done to the firmware | The resident part and the updater |
| 8 to 214, 828 KB | The firmware | The updater |
| 215 and up | ST's radio stack, and what ST keeps there | Nobody here |

**The resident part is why an update cannot leave the device without a way on.** Momentum's firmware fills all of its 860 KB and writes over itself from RAM, so a loss of power on the way leaves nothing that starts, and a computer has to help. Ours costs 32 KB, and as long as it is there the device goes on by itself. An update of ours never erases it, so what is wrong in it stays wrong until somebody installs all of the flash. That is the reason to keep it small and to put nothing in it that can wait.

**It only reads the card.** We measured what it could be made of, with the settings for size, before it was written:

| | Flash |
| --- | --- |
| The driver of the card alone | 7 KB |
| The driver and all of `crates/storage`, which can write | 37 KB |
| The driver and a reader of its own, for FAT12, FAT16, FAT32 and exFAT | 15 KB |
| The same, with what finds and checks the updater | 18 KB |

So it has the reader of its own, [`disk.rs`](../../crates/rescue/src/disk.rs), and all of it takes 22.2 KB with the journal, the keys and the light. The updater runs from RAM and has the real crate, because it writes.

**It has no pictures.** It says what it does with the light, which costs 1 KB and works when the display does not. The letters alone would take 8 KB, and it has less than 2 left.

## The updater

It is loaded to the start of the RAM and started there, in the way that Momentum starts its own (**Read** in `targets/f7/src/update.c`). So a Momentum can install Oxiflipper with nothing but a package on the card. It takes 126 KB of the 128 KB that there are, and Momentum's takes 118 KB. The stack and 40 KB of work have to fit behind it.

**It draws, because the display is what a person looks at.** The pictures are in [`shown.rs`](../../crates/update/src/shown.rs), and go on from the one that the area had: how far all of it is, that the card was taken out, and why there is no firmware, with the code to look for help with. A whole [`View`](../../crates/design/src/view.rs) would cost 62 KB, so they are made of its smallest pieces and cost 15 KB. Nobody can ask the settings here, so `update/.asked` has the language and the way the device is held. Without it they are in English and lie down.

**No room is left for more.** What grows in the updater has to make its own room. Two things that look like nothing cost 6 KB until they were gone: the formatter of the language, and to search a text for a letter as the language does it.

**The updater of another firmware is never started.** Its last part would write the option bytes and ST's radio stack. Our updater reads the package of the other firmware and writes its flash itself. What comes after that is up to the other firmware, which does it when it starts: it brings back the settings that we saved for it and puts its files on the card. A copy of our updater stays in `update/.updater`, because the package of another firmware has none that could go on after a cut.

**Its code does not wait.** `async` functions as large as an installation cost 14 KB of flash and 50 KB of stack more here, where nothing else runs. What the firmware calls too is still `async`: the check of a package, the files and the settings. It reaches the card through the trait [`Files`](../../crates/update/src/card.rs), because the updater has the card for itself and an area of the firmware shares it with everything else.

## What is never written

**The only name for a place in the flash is a [`Page`](../../crates/rescue/src/flash.rs),** and there is none after the last one that is ours. The driver looks once more where the radio stack of this device starts, in the option bytes (`SFSA`). So no package, however it is made, reaches the radio stack, the keys that ST keeps there, the one-time memory or the option bytes. They are compared with what the package expects, and that is told. A package with a piece for any of them is refused before the first write, where Momentum skips the piece without a word.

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

**A new firmware is on trial.** It says after 5 s that it works, in a word beside the clock ([`trial.rs`](../../firmware/src/trial.rs)). One that was started three times and never said so leads to the recovery. The word does not need power to be safe: without a battery the trial begins again.

## Files

Files are unpacked to `update/.new`, compared with their list, and moved into place, and the list comes last. Files that came with the version before and are not in the new one are taken away. If the person changed one, it goes to the trash of the card, from where the files area puts it back, and no other file of theirs is touched. The parts of the firmware in [`oxiflipper/parts`](modules.md) are no files of anybody, so an old one just goes.

The settings are saved to `backup.tar` beside the package, in the shape that Momentum has. `update/.last` says how the last update ended: the package, whether it worked, the step, the reason and the file that it is about, and the number that Momentum shows for the same. It also says how many files of the person went to the trash.

## How a firmware asks for an update

It writes the path of the package to `.fupdate` in the root of the card, puts the mode for an update into the words beside the clock, and restarts. The file, the place and the numbers are Momentum's (**Read** in `lib/update_util/update_operation.c` and `targets/f7/furi_hal/furi_hal_rtc.h`), so each firmware can start what the other one left. [`Mode`](../../crates/rescue/src/boot.rs) has them. The check has to come first, and the person's yes.

[`areas/update`](../../areas/update/src/doing.rs) does that, and holds to more than the updater asks for:

- **It reads the whole package before it restarts,** so what is wrong is said on a screen, while the version of before is in use.
- **It does not begin below 30 percent without a cable.** A cut does no harm, but a device that is empty in the middle cannot go on.
- **It asks before every package whether the person trusts it,** because none has a signature yet. A program has to say `may_be_unsigned`.
- **It writes `update/.asked`:** which package, from which version, when, and whether a person or a program wanted it. It also has the language and the way the device is held, for the updater. `update/.last` has none of it, so the screen after the restart reads both. When they are not about the same folder, as after an installation from the recovery, only `.last` counts.
- **It takes `.fupdate` away** when the device is still there five seconds after it was told to restart, so that no update begins later that nobody expects.

What is new in a version is in `news.en.txt` and `news.pt.txt` beside the description. They are plain text of at most 1 KB, and a package without them has no such screen.

**A package can bring pictures** that are shown once the update is over, in the format of Momentum's slideshow. Those of `firstboot.bin` are for who had another firmware: nobody asked for that update here, so there is no `.asked` for it, and no other file has to remember it.

**Files can be put back** from the package of the version in use, for as long as it is on the card. What is missing comes back at once, and so does a part of the firmware that is not as it should be. What is different asks first, because it may be the person's, and then theirs goes to the trash.

**The area comes in four parts,** because only one is in memory at a time: looking, installing, restoring and repairing. Checking a package and unpacking it are two steps for the same reason, and the second one unpacks with 32 KB behind it, which is as far back as an archive may point. The largest part is the one that installs. With its 36 KB of work, its state and what waits, it takes 113 KB of the 114 that there are.

## The recovery

It comes when there is no firmware to start, when one never says that it works, when Left is held while the device starts, and when a paired agent sends the device there with `device.recovery`.

| Light | What it does |
| --- | --- |
| Blue | Waits. OK installs the package that is on the card, Left starts ST's bootloader for a computer, and Back turns the device off |
| Purple | Reads or checks |
| White | Writes the flash |
| Red | It did not work. Then it waits again |

It turns itself off after ten minutes, and so does the updater when it has to wait. If an update was cut, a card that is put in is enough, and nobody has to press a key.

## The package

A package is a folder, as Momentum's is. `cargo bundle` makes one in `target/bundle`:

- `updater.bin`, which any firmware for the Flipper can start.
- `firmware.dfu`, with the resident part, an empty journal and the firmware in one piece. A computer that writes it to a device with no way on brings everything back.
- `update.fuf`, which describes the others.
- `resources.tar.gz`, the files for the card, with `--files FOLDER`.
- `news.en.txt` and `news.pt.txt`, with `--news FOLDER`, and `splash.bin`, with `--pictures FILE`.

`cargo firmware` still makes a program for the start of the flash, which a debug probe can write and which has no recovery. A package has no signature yet, so it says that it is whole and not who made it.

## How it is tested

- **On the computer,** against a pretend chip and a pretend card. The power goes at every write and at every erase, with the piece untouched, torn or weak, and after each the device has to start something. The packages of the tests were made by Momentum's scripts and by ours.
- **In the emulator,** [`run.py`](../../scripts/update-test/run.py) goes through whole updates with the battery taken out on the way, through the recovery with its keys and its light, and to a release of Momentum and back.

**What the emulator cannot say:** it takes a write whole or not at all, so it has no torn piece and no error of a page that lost its power. It does not look for an empty flash, so what the chip does then was not seen. ST's bootloader is only a place where it stops. It says nothing of how long a flash takes to erase, and nothing of a real card. Assumed until a device says so are the wait of 20 ms for the keys, and that the words beside the clock can be read before the slow crystal runs.
