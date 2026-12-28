# Installing Oxiflipper

> [!WARNING]
> **Oxiflipper has never run on a real Flipper.** All of this page was tried in an emulator or read in the source of the programs that it names. If you use your Flipper every day, wait.

There is no release to download yet. This page is for the first one, and for whoever [builds a package](architecture/update.md#a-release) today.

## Before you begin

- A Flipper Zero, charged above 30%, with an SD card in it.
- **A copy of the files on the SD card,** on a computer. Oxiflipper keeps your files and saves your settings before it installs, but nobody has seen it do that on a real card.
- **A computer, a USB cable and [qFlipper](https://flipperzero.one/update).** With them you get back from anything on this page, also when the display stays dark.

## Get the files

A release has everything on one page, all of it with the same version:

- **`oxiflipper-VERSION.tgz`** is what goes on the Flipper. You need no other file.
- **`oxi-VERSION-...`** is a program for your computer, if you want one. There is a file for each kind of computer, and [its page](../tools/oxi/README.md) says which one is yours. It talks to a Flipper that runs Oxiflipper already, so the first time you install without it.
- **`oxiflipper-VERSION-theme.tgz`** is our dolphin for a Flipper that runs Momentum. Oxiflipper has it already.
- **`SHA256SUMS`** says whether what you downloaded is whole. On Linux, `sha256sum --check --ignore-missing SHA256SUMS` beside the files says OK. On a Mac it is `shasum -a 256 --check --ignore-missing SHA256SUMS`, and on Windows `Get-FileHash FILE` shows the number to compare. A release has no signature, so nothing says who made it but the page that you got it from.

## Install it

Your Flipper has another firmware now. Choose one way. Each of them ends with the Flipper restarting twice. Leave it alone until you see the first screen of Oxiflipper.

**With qFlipper,** on a computer with the cable:

1. Connect the Flipper and open qFlipper.
2. Choose "Install from file", and then the `.tgz` file.

**With the phone app,** over Bluetooth: choose to install from a file, and then the `.tgz` file. It takes several minutes, and the phone has to stay near.

**With only the SD card:**

1. Unpack the `.tgz` file. You get a folder `oxiflipper-VERSION`.
2. Copy the whole folder into the folder `update` on the SD card.
3. On the Flipper, open the files, go to `update`, open the folder, choose `update` with OK, and then "Install".

## Install the next version

**With only the SD card:** copy the folder of the new version into `update` on the card, and delete the older ones there. Hold Left and Back, let go of Back, and keep Left held until the light is blue. Let go of Left, and press OK.

**With a computer:** start with the first three steps of [going back](#go-back-to-momentum-or-to-the-original-firmware), and choose "Install from file" and `oxiflipper-VERSION.dfu` in qFlipper. This writes the firmware alone, without its files for the card.

**With `oxi`,** once the cable works in the version that your Flipper runs: `oxi update send oxiflipper-VERSION.tgz`. It checks the file, copies it, and the Flipper asks you before it installs. [Not yet](#what-does-not-work-yet).

## Go back to Momentum or to the original firmware

Your files stay on the SD card either way, and both firmwares open them.

**With a computer.** This works with any firmware, and with none:

1. Unplug the cable. Hold Left and Back for five seconds. Let go of Back, and keep Left held until the light is blue.
2. On Oxiflipper, let go of Left and press it once more. The light goes out. On any other firmware there is nothing more to press.
3. Plug the cable in and open qFlipper.
4. For the original firmware, choose "Repair". For Momentum, choose "Install from file" and the file `flipper-z-f7-full-VERSION.dfu` of [its release](https://momentum-fw.dev/update).

When nothing answers, not even to Left and Back, unplug the cable, hold OK and Back for 30 seconds, and go on with the third step.

"Repair" clears what is in the Flipper itself: its settings, the level of the dolphin and the paired phones. What is on the SD card stays.

**With only the SD card:**

1. On a computer, unpack the package of the other firmware into the folder `update` of the card. It is the `.tgz` or `.zip` that says `update` in its name.
2. Delete the folders of Oxiflipper in `update`, so that this is the only one. Leave the hidden file `.updater` there: it is the program that installs the other firmware.
3. Put the card in the Flipper. Hold Left and Back, let go of Back, and keep Left held until the light is blue.
4. Let go of Left, and press OK. The light is purple while the Flipper reads, and white while it writes. Red means that it did not work, and your old firmware is still there.

This was tried with Momentum in the emulator, and not with the original firmware.

**The Bluetooth program of the Flipper is left as it is,** in both directions. If the other firmware brings another one and Bluetooth does not work after it, install that firmware once more with qFlipper.

## When something goes wrong

| What you see | What to do |
| --- | --- |
| The light is blue and the display is dark | It is the recovery: no firmware could start. OK installs the package on the card, Left waits for a computer, and Back turns it off |
| The light is red | The card or the package cannot be read. Copy the package again, or try another card |
| The battery ran out or the card came out halfway | Charge it, or put the card back. It goes on by itself |
| Nothing at all | Go back [with a computer](#go-back-to-momentum-or-to-the-original-firmware) |

Then [tell us](https://github.com/JPSAUD501/oxiflipper/issues) what you did, what you saw, and which version it was.

## What does not work yet

- **Nothing here has run on a real Flipper.** It was tried on a computer: against recordings, against Momentum's own code, and in an emulator that has no radio waves, no real card and no worn battery.
- **You can look around, and not much more.** This version has the first screen, the menu, the settings and "About". Infrared, Sub-GHz, NFC, 125 kHz cards, iButton, BadUSB, scripts, the files and the apps are written, and cannot be opened on the Flipper yet. Of the apps, the package has four so far: Barcode, Counter, QR Code and Tetris.
- **The cable carries the command line and the messages that every Flipper knows,** such as those for the files on the card. What `oxi` asks for beyond that is refused, and a package that a program sends over the cable is not installed. To install the next version, use the SD card and the recovery, or go back with a computer.
- **Bluetooth does nothing yet,** so the phone app does not find a Flipper that runs this version.
- **It never changes the Bluetooth program of the Flipper,** and tells nobody yet when that one is too old.
- **Apps made for other firmwares (`.fap`) do not open,** and never will. The ones that Momentum ships are being written again.
- **There are no signatures.** A package says that it is whole, and not who made it.
