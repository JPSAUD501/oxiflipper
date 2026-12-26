# Parity

The goal is that a person who uses Momentum can move to Oxiflipper and miss nothing, and then find that daily tasks take fewer steps.

## When an area is done

1. **Everything a person could do, they can do here.** Every function, every feature and every option, also the ones we would not have made. A better default does not remove the choice: it moves it to where it does not get in the way. There are three exceptions. One is `ffi`: a script cannot call functions of the firmware by name, because that goes around everything that keeps the device safe. Another is Python, which Momentum has as an app: scripts here are JavaScript and TypeScript. The last is what an update never writes: the option bytes, the one-time memory and the secure keys. A package that wants other option bytes is told about, and nothing is corrected. One thing is missing in both, because the chip cannot do it: the device reads and saves a card of type B, and is never one for a reader ([Hardware](../architecture/hardware.md#the-nfc-chip)).
2. **Their files open,** and what we save opens in the other firmware.
3. **The same captures decode to the same values,** and what we send, upstream decodes.
4. **It is better in a way a person can name.** Fewer steps, a clearer screen, a faster answer, or something that was not possible.
5. **It ran on a device,** against real cards, remotes and tags.

The first four can be proven on a computer, and an area where they hold is **built**. Only the fifth makes it **done**. The first run on a device waits until all that a computer can prove is proven, so until then no area is called done.

**Every function, feature and option** is a line in [the ledger](parity/README.md), with its place in upstream, who answers for it here, and how we know that it works. The first two of the five are read there: an area is built when none of its lines is open. The ledger also has what a person never sees but someone counts on, such as the messages of the phone apps and the functions that apps call, and says for each kind what closing it takes. A line that turns out to be missing is added before the work that it asks for.

**ST's radio stack is changed last.** Until the first tests on a device are done, an update compares the one of the package and leaves the one that is there. After them, only an update that the person confirmed on that screen changes it. The lines about it in the ledger stay open until then.

An area may land in parts. Each protocol goes in by itself, starting with the ones people meet every day.

## Areas

The paths are in upstream, under `applications/` and `lib/`. The pages of the ledger follow this list and cut some areas finer: settings, the keyboard and mouse remote, FindMy and the debug tools have pages of their own.

| Area | What it covers | Where to look | Where we can do better |
| --- | --- | --- | --- |
| Foundation | Display, keys, light, sound, vibration, battery, clock, sleep, SD card, settings | `services/gui`, `input`, `notification`, `power`, `storage` | One way to give feedback, the same everywhere |
| Update and recovery | Install, update, go back, recovery | `system/updater`, `lib/update_util` | An update that cannot leave the device without a firmware |
| Connection | USB, Bluetooth, control from a computer and a phone | `services/rpc`, `bt`, `cli` | Say what is connected and what it may do |
| Home and lock | Home, menu, shortcuts, PIN, status bar | `services/desktop`, `loader`, `lib/momentum` | Start from what the person uses, not from a list of radios |
| Files | Browse, rename, delete, favorites | `main/archive` | Open a file straight into its action |
| Infrared | Learn, universal remotes, send | `main/infrared`, `lib/infrared` | Learn a whole remote in one go |
| iButton | Read, write, emulate | `main/ibutton`, `lib/ibutton` | Read, recognize and offer to save on one screen |
| 125 kHz RFID | Read, write, emulate | `main/lfrfid`, `lib/lfrfid` | Say what the tag is, in plain words |
| GPIO | Pin control, serial over USB, external modules | `main/gpio`, `services/expansion` | Show the wiring on the display |
| BadUSB | Scripts over USB and Bluetooth, keyboard layouts | `main/bad_usb` | Show the script before it types |
| Sub-GHz | Read, save, send, raw, add by hand, frequency analyzer | `main/subghz`, `lib/subghz` | Recognize the remote first and leave radio details for later |
| NFC | Read, write, emulate, keys, card parsers | `main/nfc`, `lib/nfc` | Show the progress of a long read, and what is missing |
| U2F | Security key over USB | `main/u2f` | Say which site is asking |
| Scripts | JavaScript | `system/js_app` | An error that says which line, and a script that can be stopped at any time |
| Apps | Every one that ships with upstream, from the clock to the games | `external` | They look and behave like the rest of the device |
| Look | Themes, asset packs, animations, menu styles | `lib/momentum`, `main/momentum_app` | A default so good that few people change it |
| Agents | Not in upstream: a person's assistant sees and does what the person can | | All of it is ours to make |

## The order

The firmware and its main areas come first, whole. The external apps come after them, on an app platform of our own.

Within the firmware there are two lines of work. What needs no hardware, which is every protocol and file format, goes on in parallel, since nothing holds one back from another. What joins them to the chip goes in order. Foundation and recovery come first, because nothing should run on a person's device without a way back. Then connection, which makes testing fast. Then home, files and the simple radios. Sub-GHz and NFC come last: they are the largest, and need everything before them to be solid.
