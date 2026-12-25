# Parity

The goal is that a person who uses Momentum can move to Oxiflipper and miss nothing, and then find that daily tasks take fewer steps.

## When an area is done

1. **Everything a person could do, they can do here.** Not every option: an option that only made up for a poor default can go. Say which one, and why.
2. **Their files open,** and what we save opens in the other firmware.
3. **The same captures decode to the same values,** and what we send, upstream decodes.
4. **It is better in a way a person can name.** Fewer steps, a clearer screen, a faster answer, or something that was not possible.
5. **It ran on a device,** against real cards, remotes and tags.

An area may land in parts. Protocols go in one at a time, starting with the ones people meet every day.

## Areas

The paths are in upstream, under `applications/` and `lib/`.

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
| Scripts | JavaScript | `system/js_app` | Say which line went wrong, and stop at any time |
| Apps | The ones that ship with upstream, from the clock to the games | `external` | Only the ones people use, picked one at a time |
| Look | Themes, asset packs, animations, menu styles | `lib/momentum`, `main/momentum_app` | One good default, and few ways to change it |

## The order

Foundation and recovery come first, because nothing should run on a person's device without a way back. Then connection, which makes testing fast. Then home, files and the simple radios. Sub-GHz and NFC come last: they are the largest, and need everything before them to be solid.
