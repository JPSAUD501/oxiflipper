# A BadUSB script

A script makes the device type on a computer. It is a `.txt` file in `/ext/badusb` on the card, or in a folder inside it, in the dialect of DuckyScript that upstream has. A script of either firmware runs in the other. This page is for whoever writes one: every command, its limits, and where we differ. **Read** in upstream, and compared with what its code types.

```
ID 046D:C529 Maker:Keyboard
REM Opens the notepad on Windows
DEFAULT_DELAY 50
GUI r
DELAY 500
STRINGLN notepad
```

One command per line, in capitals. A line may start with spaces or tabs, may be empty, and may end the way of Windows or of Unix. A script is read whole before it runs, and the device says at which line something is wrong, or is likely not what was meant.

## Text

| Command | What it does |
| --- | --- |
| `STRING text` | Types the text, by the keys of the chosen layout |
| `STRINGLN text` | The same, and Enter. With no text it is Enter alone |
| `ALTSTRING text`, `ALTCODE text` | Types each letter by its number, with Alt held. Windows takes it on any layout |
| `ALTCHAR 65` | One such number |

A text can have any length. Spaces at its end are not typed: write `SPACE` on a line of its own. A letter that the layout does not have is left out, and the device says which one before the script runs.

The layout has to be the one of the computer, and is chosen on the device. The common ones are built in. Another one is a `.kl` file in `/ext/badusb/assets/layouts`. The folder `assets` holds only those, so it is not shown among the scripts.

## Keys

A line can be a key, or modifiers with a space or a hyphen after each and then a key: `ENTER`, `CTRL ALT DELETE`, `CTRL-c`, `GUI r`. Modifiers alone are a line too.

| | |
| --- | --- |
| Modifiers | `CTRL` or `CONTROL`, `SHIFT`, `ALT`, `GUI` or `WINDOWS` |
| Move | `UP`, `DOWN`, `LEFT`, `RIGHT`, each also with `ARROW` after it, `HOME`, `END`, `PAGEUP`, `PAGEDOWN` |
| Edit | `ENTER`, `TAB`, `SPACE`, `BACKSPACE`, `DELETE`, `INSERT`, `ESC` or `ESCAPE` |
| Others | `F1` to `F24`, `MENU` or `APP`, `PRINTSCREEN`, `PAUSE` or `BREAK`, `CAPSLOCK`, `NUMLOCK`, `SCROLLLOCK` |
| A letter or a sign | The key that has it. `GUI R` is `GUI r`: for Shift, write `SHIFT` |

| Command | What it does |
| --- | --- |
| `HOLD key` | Presses it, and it stays held until `RELEASE`. Up to six keys at once; modifiers and mouse buttons do not count |
| `RELEASE key` | Lets go of it. When the script ends, for whatever reason, all are let go of |
| `GLOBE key` | The key together with the Globe key of a Mac or an iPad |
| `SYSRQ letter` | What Linux takes with Alt and SysRq |
| `MEDIA name` | One of the names below |

The names for `MEDIA` are `POWER`, `REBOOT`, `SLEEP`, `LOGOFF`, `EXIT`, `HOME`, `BACK`, `FORWARD`, `REFRESH`, `SNAPSHOT`, `PLAY`, `PAUSE`, `PLAY_PAUSE`, `NEXT_TRACK`, `PREV_TRACK`, `STOP`, `EJECT`, `MUTE`, `VOLUME_UP`, `VOLUME_DOWN`, `BRIGHT_UP`, `BRIGHT_DOWN`, and `FN` for the Globe key alone.

## Mouse

| Command | What it does |
| --- | --- |
| `LEFTCLICK`, `RIGHTCLICK`, `MIDDLECLICK`, `WHEELCLICK` | A click, also as `LEFT_CLICK` and so on. The last two are the same. `HOLD` and `RELEASE` take them, and so do modifiers |
| `MOUSEMOVE 10 -20`, or `MOUSE_MOVE` | To the right and down from where it is. Negative is left and up |
| `MOUSESCROLL 5`, or `MOUSE_SCROLL` | Up. Negative is down |

## Time and order

All times are in thousandths of a second.

| Command | What it does |
| --- | --- |
| `DELAY 500` | Waits |
| `DEFAULT_DELAY 50`, or `DEFAULTDELAY` | Waits this long before each command from here on, comments too |
| `STRING_DELAY 20`, or `STRINGDELAY` | Between the letters of the next text |
| `DEFAULT_STRING_DELAY 20`, or `DEFAULTSTRINGDELAY` | Between the letters of all texts from here on |
| `WAIT_FOR_BUTTON_PRESS` | Waits for OK on the device |
| `REPEAT 3` | Does the last command three more times |
| `REM text` | Nothing: a comment |

## Who the device says it is

The first command of a script can say it. Later the computer already knows the device, and the line is ignored. The same line chooses the cable or Bluetooth.

| Command | What it says |
| --- | --- |
| `ID 046D:C529 Maker:Product` | By cable. The two numbers are hexadecimal, and 0 is the usual one. The names can be left out, and have up to 31 letters each |
| `BLE_ID AA:BB:CC:DD:EE:FF Name`, or `BT_ID` | By Bluetooth. The name can be left out, and has up to 19 letters |

## Limits

A line that is not a text has up to 128 bytes. A script can have any length.

## What differs from upstream

A script that works there works here. These are for one that is meant to run in both:

- **A word that nobody knows stops the script** with the number of its line. Upstream types the first letter of the word instead.
- **A number that is not one stops it**, and a zero is a number.
- **The identity may stand after comments and empty lines.** Upstream looks only at the start of the file.
- **A Bluetooth address needs no name.** Upstream ignores the address without one.
- **A name is UTF-8**, and each of its letters may take more than one of the places.
- **What is held stays held** while other things are typed. Upstream lets go of a held modifier when the same one is pressed.
- **A click can have modifiers, and `GLOBE` too.** Upstream takes a click only on a line of its own.
