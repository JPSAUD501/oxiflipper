# The parity ledger

Everything that upstream has, one thing per line, with who answers for it here and how we know that it works. [Parity](../parity.md) says when an area is done. The ledger says what is still missing.

Each area has a page, `<area>.jsonl`, with one JSON object per line. What only a developer of apps meets is in `platform/`, and the external apps are in `apps/`, by family.

```sh
scripts/ledger.py check      # what CI runs
scripts/ledger.py format     # after an edit: sorts the lines and writes each in its one form
scripts/ledger.py table      # lines per page, owner, class and state
scripts/reference.sh && scripts/ledger.py missing   # what upstream's source has and no line covers
```

## A line

| Field | What it holds |
| --- | --- |
| `id` | Its name, used once in the whole ledger. It never changes, not even when the line moves to another page |
| `what` | What someone can do or see, in a sentence. Functions that do one thing together may share a line, and `values` names them |
| `values` | Every choice, limit or name that counts, when there are any |
| `source` | Where upstream does it, as `file:line` or `file:first-last` at the revision in [`reference.sh`](../../../scripts/reference.sh). `assets/protobuf/` and `applications/external/` are its submodules at that revision. A place is as narrow as the thing, because a stretch of a file also answers for all else that is in it. What another program does is a permanent link to its source |
| `class` | How it closes, from the table below |
| `owner` | Who closes it, one of the [owners](#owners) |
| `pointer` | Only where the class asks for one: what of ours answers the line |
| `state` | `open`, `built`, `done` or `dropped` |
| `evidence` | How we know |
| `better` | What upstream does badly there, and what we did about it |

## Classes

| Class | What | How it closes | Pointer |
| --- | --- | --- | --- |
| `person` | Features, options, gestures, commands, protocols, formats | The same thing can be done here | |
| `developer` | The functions that apps and scripts call | A capability of ours answers it | One of the [ports](#ports) |
| `asset` | Pictures, dictionaries, remotes, layouts | It ships with its origin and license, or was drawn again | |
| `workshop` | Tools that build and debug the C firmware | A tool of ours meets the need | The tool |
| `absent` | What upstream does not do, does wrong, or turned off | It is not copied | What we do instead, or the app that brings it |
| `inside` | How the C firmware uses the chip | It is a source for the driver, and our choice may be another | Our choice, when it closes |
| `client` | What qFlipper, the phone apps, web tools and the npm kit expect | Their bytes pass against ours | |
| `document` | Guides and descriptions of formats | It is explained in ours | |

A line that is not `person` or `asset` asks for less, so its class is given twice, by two people or agents who do not see each other's. Where they differ, it is `person`. The second one is written in `evidence`, and no such line closes without it.

## Closing a line

- **`built`** has evidence from a computer, and **`done`** has a device too.
- **`open`** may have evidence as well: what a computer already proves. It stays open for what that does not cover, such as the screen, the driver or the second reading of its class.
- **Evidence** is a path in this repository, with `#name` for one test in a file. The ledger is not evidence of itself, and ours against ours is not evidence. When there was nothing outside to compare with, `only from our reading` stands beside the path, never in its place, and the line is among the first to try on a device.
- **What the language does** needs no code of ours, and has no path: `language: <the expression, or why there is nothing to call>`. It is for a line whose whole need a developer meets that way.
- **The second reading** of a class is `class: <who gave the same one, and when>`.
- **A line for a person** also names the operation that does the same for a paired agent, as `agent: <operation>`. When seeing it is all there is to do, that is `agent: screen`.
- **A device** is `device: <what was tried, against what, and when>`.
- **`dropped`** takes the yes of the person who owns this project, written as `yes: <when and why>`. Nobody else drops a line.
- **`better`** holds `weakness`, and a line that has one closes only with an answer: `fixed`, what we do instead, or `same`, why it stays, with `accepted` by someone who did not write it.

## Where a thing belongs

Upstream shows the same thing in many places, and here it has one line, with every place in `source`.

- A command or message belongs to the area it acts on. The cable, the radio and the session that carry it belong to `connection`.
- What a driver does belongs to the driver, and a file format to the crate that reads it.
- A setting belongs to who obeys it, and not to the page that shows it.
- Bank cards belong to `nfc`, the points of the dolphin to `home`, asset packs to `look`, and the Video Game Module to `gpio`.
- An external app keeps its own lines, also when it repeats something of the firmware, because it can be missing by itself.

A message and the function of the same name are two lines, since one is for a client and the other for an app. So are a key of a file and the screen that shows it.

## How the first classes were given

Once, by these rules, in this order. A later one wins. Mixed groups were read line by line. The second reading is still to come, and until then a class other than `person` or `asset` is a proposal: `check` closes no line by it.

1. A feature, option, gesture, command, protocol or format is `person`, a function is `developer`, a file that ships is `asset`, and what the chip is told is `inside`.
2. Everything in an external app is `person`, also its wiring and the functions it offers to scripts of its own. A person installs it for them.
3. What someone does with a wire on the header is `person`, even when it reads like hardware.
4. Messages, their status codes, the keys of the device information, and the services and descriptors that a computer or phone looks for are `client`.
5. In scripts, the modules and functions that a script calls are `person`. How a module is written in C, with its checks of arguments, is `developer`. The kit on npm and its types are `client`.
6. Tests, recorded signals, build targets, debuggers and the scripts of upstream's repository are `workshop`. Examples and guides are `document`.
7. A protocol that upstream has in its source and turned off is `absent`, and names the external app that brings it. So is what upstream has a place for and does not do.
8. When in doubt, `person`.

## What `missing` can and cannot find

It reads the source by a route of its own: scenes, menu entries, protocol tables, commands and their words, messages and their fields, script commands and modules, notifications, keys and types of files, every function and variable that upstream offers to apps, pictures and animations, and apps. A thing is covered when a line points at a place where the source has it. A line that only names it does not count. What an app can call needs a line of class `developer`: that a screen uses it does not answer the app.

CI runs it when the ledger, the program or the pinned revision changes.

- It cannot see what has no table in the source, such as a gesture, a limit or what a screen does when something goes wrong. Those are in the ledger from reading, and nothing proves that all of them are.
- It knows places, not meaning. A line that points at the right place and says the wrong thing counts, and so does one that points at more than it says.
- A key of a file that many places read is one thing for each app or library, so one of its places is enough.
- Of an external app it checks only that the app has lines. `reference.sh` says how to bring them.

## Owners

An owner is a piece of work that one person or agent takes whole. `apps-` is the external apps of a family.

| Owner | What it answers for |
| --- | --- |
| `app-platform` | What apps, scripts in C and the tools around them can call, and the guides |
| `apps-bluetooth` | Bluetooth apps |
| `apps-games` | Games |
| `apps-gpio` | Apps for modules on the header |
| `apps-ibutton` | iButton apps |
| `apps-infrared` | Infrared apps |
| `apps-media` | Media apps |
| `apps-nfc` | NFC apps |
| `apps-rfid` | 125 kHz RFID apps |
| `apps-sub-ghz` | Sub-GHz apps |
| `apps-tools` | Tools |
| `apps-usb` | USB apps |
| `badusb` | Choosing, running and stopping a script |
| `badusb-language` | The language of the scripts, the keys and the layouts |
| `card` | The SD card as hardware |
| `cc1101` | The Sub-GHz chip, inside and on the header |
| `chip-platform` | Start, memory, clocks, and the tools to build and debug |
| `command-line` | The shell on the cable, and the messages that older clients send |
| `connection` | Pairing, and what is connected |
| `debug` | Test and debug apps |
| `design` | Drawings, letters and the pieces of a screen |
| `emulator` | Upstream's apps that test a firmware from inside, and what stands in for a device on the desk |
| `files` | Browsing, renaming, deleting, favorites |
| `findmy` | FindMy |
| `gpio` | Pins, serial over USB and expansion modules, as a person uses them |
| `header` | Pins, buses and the expansion protocol, as a driver |
| `hid-remote` | The keyboard, mouse and media remotes |
| `home` | Home, menu, shortcuts, lock, dolphin |
| `host-program` | The program on the computer |
| `ibutton` | iButton screens and jobs |
| `ibutton-protocols` | iButton keys and their file |
| `infrared` | Infrared screens and jobs |
| `infrared-protocols` | Infrared protocols, their file and the universal remotes |
| `look` | Animations, asset packs, menu styles, colors |
| `nfc-base` | ISO14443, the card file and the scan |
| `nfc-classic` | MIFARE Classic and Plus |
| `nfc-desfire` | DESFire, bank cards, ST25TB |
| `nfc-felica` | FeliCa, ISO15693, SLIX |
| `nfc-keys` | Dictionaries, attacks, and keys collected from a reader |
| `nfc-parsers` | What the known cards say |
| `nfc-screens` | NFC screens and jobs that every card shares |
| `nfc-screens-classic` | The screens of MIFARE Classic and Plus |
| `nfc-screens-desfire` | The screens of DESFire, bank cards and ST25TB |
| `nfc-screens-felica` | The screens of FeliCa, ISO15693 and SLIX |
| `nfc-screens-ultralight` | The screens of Ultralight, NTAG and Type 4 |
| `nfc-ultralight` | Ultralight, NTAG, Type 4 |
| `oracle` | Upstream's tests and recorded signals, as answers to compare with |
| `rfid` | 125 kHz RFID screens and jobs |
| `rfid-protocols` | RFID cards, their file, and writing to blank ones |
| `script-engine` | The script language |
| `scripts` | The modules that scripts load |
| `second-core` | Bluetooth, and what the second core keeps |
| `services` | Battery, power, sleep, alarm, crashes, log |
| `settings` | Settings that no area obeys |
| `signal-driver` | Recording and playing pulses |
| `st25r3916` | The NFC chip |
| `storage` | Files as a crate, and what moves from an older version |
| `subghz-add` | Making a remote by hand |
| `subghz-engine` | Receiving, sending, files and settings of Sub-GHz, before any protocol |
| `subghz-fixed` | Remotes with a fixed code |
| `subghz-keeloq` | KeeLoq and its kin |
| `subghz-raw` | Recording and playing raw signals |
| `subghz-rolling` | The other rolling codes |
| `subghz-send` | Reading, keeping and sending a signal |
| `subghz-tools` | Frequency analyzer, external radio, GPS, repeater |
| `u2f` | The screens of the security key |
| `u2f-protocol` | The security key itself |
| `update` | The screens of an update |
| `update-and-recovery` | Updating, going back and recovering |
| `usb` | The roles that the device takes on a cable |

## Ports

A port is what an app or a script asks us for. The name says the subject, and what each port offers is decided with the app platform.

| Port | What it answers |
| --- | --- |
| `apps` | Starting an app, what it was started with, and finding a service by its name |
| `bluetooth` | The keyboard, the beacon and the serial link by radio |
| `chip` | The chip itself: memory and its protection, clocks, interrupts, flash |
| `clock` | Time, date, timers and waiting |
| `commands` | Adding a command to the command line |
| `draw` | Screens and their pieces |
| `files` | Files, folders and their formats |
| `header` | Pins and buses, the signals on them, and expansion modules |
| `home` | The dolphin, the lock and the desktop |
| `ibutton` | Reading, writing and emulating touch keys |
| `identity` | Name, serial number, version, and the report of all that the device says about itself |
| `infrared` | Receiving and sending infrared |
| `keys` | The six buttons |
| `keystore` | Encryption, random numbers, and keys that stay in the device |
| `link` | Messages to and from a computer or phone |
| `log` | The log, crashes, and what a developer measures |
| `modules` | Apps and parts of apps, loaded from the card when they are needed |
| `nfc` | Reading, writing and emulating cards |
| `power` | Battery, charging and the pins that give power |
| `rfid` | Reading, writing and emulating 125 kHz cards |
| `scripts` | A module that scripts can load |
| `settings` | What a person chose, and what an app keeps |
| `signals` | Light, vibration and sound |
| `subghz` | Receiving and sending Sub-GHz |
| `tasks` | Work that goes on at the same time, and what passes between its parts |
| `text` | Text, numbers, bits and checksums |
| `update` | The package of an update, and what the next start does |
| `usb` | The role taken on a cable |
