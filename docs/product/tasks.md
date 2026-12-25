# Tasks

Twenty-one things that people do with a Flipper, at least one in each [area](parity.md#areas). They say whether Oxiflipper is better than Momentum in use, and by how much.

This page was written before the first run on either firmware, and before our screens for these tasks existed. A task, a mistake, a count or a threshold does not change after somebody saw a result. If one turns out to be impossible, its line in the results says so, and it stays here as it is.

## Rules

1. **Two subjects, each by its hash**: Momentum `mntm-012` as it was released, and one commit of Oxiflipper. Defaults are untouched.
2. **The same program, the same emulator, the same card, tag, remote and phone.** What only one side can be asked is not compared.
3. **Every walk starts the same way**: a new device with a new card, just started, on its home screen, with fresh settings and Bluetooth off. The card has what the release of the firmware puts there, and the files of the next section.
4. **The way is the shortest that the firmware's own menus or guides show.** Shortest means fewest presses. A person who knows the way walks it, and makes no mistake but the one that is asked for. What the firmware proposes, such as a name for a file, is taken.
5. **A key is held only for what holding it does,** and never to repeat it, because nobody lets go on the exact step.
6. **Each walk runs twice, from the start.** When the two counts differ, neither is a result.
7. **No radio is faked.** A card, a tag or a signal is what the emulator plays, and the firmware hears it through its own driver. Where that is not possible, the results say how the task was ended, or that it could not be measured.
8. **What was not measured is written "not measured"** and counts as not proven. It is never a tie.

## What is on the card and around the device

All of it is made up by us, and both firmwares get the same. A person looks for the second of three files, so that a list has to be read. Files that the release itself puts in those folders stay there.

| | |
| --- | --- |
| Sub-GHz | `barrier`, **`gate`**, `shed`: fixed codes, Princeton with 24 bits, on 433.92 MHz |
| 125 kHz | `cellar`, **`office`**, `parking`: EM4100 |
| NFC | `badge`, **`hotel`**, `pool`: NTAG215 |
| BadUSB | `broken`, **`hello`**, `lights`: `hello` types one line. In `broken`, line 3 is not a command |
| Scripts | `broken`, **`hello`**, `lights`: `hello` prints one line. In `broken`, line 3 throws an error |
| Update | the package of the firmware that is running, whole, and beside it one whose firmware is cut in half |
| Around | a gate remote, a TV remote (NEC), a TV that nobody knows (its power code is in every list of codes for TVs), an EM4100 tag, a blank T5577, an NTAG215 with a web address, a Classic 1K whose keys are in every dictionary, a DS1990A iButton, a computer on the cable, a phone, and a wire that holds pin A7 at 3.3 V |

## The tasks

Each starts on the home screen. It ends as soon as what is under **Done when** is true: nobody goes back home.

| # | Task | Done when | With one mistake |
| --- | --- | --- | --- |
| 1 | Read and save a fixed-code remote | The card has a file with the code of the remote | The remote sends on 315 MHz, and the person knows it |
| 2 | Send a saved one | The code of `gate` was sent once | The SD card is out when they look for the file |
| 3 | Learn the power key of a TV remote | The card has a new remote with that code | They press the volume key first, and see it before they save |
| 4 | Turn off an unknown TV | The power code of the TV was sent | The SD card is out |
| 5 | Read and save a 125 kHz tag | The card has a file with the number of the tag | The SD card is out when they save |
| 6 | Write a saved tag to a blank | The blank answers with the number of `office` | The tag at the back is not a blank. Then it is |
| 7 | Read an NTAG | The screen shows its number | They look for it at 125 kHz first |
| 8 | Read a Classic with known keys | The screen shows that all its sectors were read | The card is taken away halfway, and comes back |
| 9 | Emulate a saved card | A reader reads the number of `hotel` | They emulate `badge` first |
| 10 | Read an iButton | The screen shows its number | The key touches only after 10 seconds |
| 11 | Run a BadUSB script | The computer got the line of `hello` | The cable is not in |
| 12 | Rename a file | `gate` is called `cabin` | They type `shed` first, which exists |
| 13 | Turn the backlight down | The light is at half, or the nearest step below it | They change the wrong setting, the one before it, and put it back |
| 14 | Install an update from the card | The home screen is back, with the installed version | They take the package that is cut in half |
| 15 | Accept a phone | The phone is paired, and reads the name of the device | The phone gets a wrong number the first time |
| 16 | Lock with a PIN and unlock | A PIN (Up, Right, Down, Left) was set, the device was locked, and the home screen is back | They type Up four times at the first unlock |
| 17 | Read a pin | The screen shows that A7 is high | They open the wrong entry, the one before it |
| 18 | Sign in with U2F | The computer has a valid signature for a registered key | The SD card is out when they open U2F |
| 19 | Run a script | The screen shows the line of `hello` | They run `broken` |
| 20 | Open an app | The first screen of Snake | They open the wrong folder, the one before it |
| 21 | Change the look of the home screen | The home screen shows another look that comes with the firmware | They take the wrong look first, and see it at home |

About the mistakes:

- **What is wrong is put right when the screen says that something is wrong,** or after 10 seconds when it says nothing. Then the person goes on from where they are, by the shortest way. A card is pushed in, a cable plugged, another tag held, without a press.
- **The entry before it** is the one above or to the left on the screen of the last choice, and the one after it when there is none before.
- For 18, the key is registered before the walk, and that is not counted.

**With a favorite.** Each task is walked once more, after the person put on a key of the home screen whatever the firmware lets them put there that gets closest: a function, an app or a file. Setting that up is not counted.

## What is counted

A program counts, from the same script that presses the keys. What it cannot see, the script says, and the program checks it against the display.

| Count | What it is |
| --- | --- |
| **Presses** | Every time a key goes down, from the home screen until the task is done. A held key is one |
| **Held** | How many of those are held for what holding does |
| **Screens** | How many times the display changes to another screen. Moving in a list, typing and progress stay on one screen. The script names each, and gives words that the program has to find there |
| **Words** | Words that a person meets on the way: on every picture on which they act, and on the last, those that were not on the picture before. A word is what stands between spaces and has a letter or a digit. The program reads them from the dots of the display, with the letters of the firmware. Words that are part of a drawing are not seen, and neither is what an icon means |
| **Dead ends** | How many times Back leads to a screen that the person had already been on, because the way did not go on |
| **Cost of the mistake** | Presses of the walk with the mistake, minus those of the shortest walk |
| **What the screen says** at the mistake | `what to do`, when it has words that name something that the person can do about it. `what is wrong`, when it only says that. `nothing`, when it looks as if all was well or shows no words about it. The script quotes the words, and the program has to find them on the display |

No time is given. The emulator does not tell how long something takes on a device.

## Thresholds

Every count is exact and comes out the same twice, so there is no interval around it. The threshold decides, task by task, and the results list every win, tie and loss, not only a mean.

| Count | Better or worse from |
| --- | --- |
| Presses, shortest way | 1 press |
| Presses, with a favorite | 1 press |
| Cost of the mistake | 1 press |
| What the screen says at the mistake | one step on `nothing`, `what is wrong`, `what to do` |
| Screens | 1 screen |
| Dead ends on the shortest way | 1 dead end |
| Words | 10 words |

The first four give the verdict. The last three explain it, and are shown beside it: fewer words are no gain where a screen should have said something.
