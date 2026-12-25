# Hardware

The Flipper Zero is hardware target `f7`: an STM32WB55RG with two cores. A Cortex-M4 at up to 64 MHz runs the firmware, and a Cortex-M0+ runs ST's radio stack.

Unless it says otherwise, everything here was **Read** in Momentum at `mntm-012`, mostly in `targets/f7/furi_hal`. Nothing has been **Verified** on a device yet. Change the word when you verify something.

## Memory

- **Flash: 860 KB for us, out of 1 MB.** The radio stack starts at `0x080D7000`. [`memory.x`](../../firmware/memory.x) ends there, so a firmware that is too big fails to link instead of failing on the device. A device with a different radio stack can have a different limit, so an installer has to read it from the option bytes (`SFSA`).
- **RAM: 192 KB for us.** The remaining 64 KB is shared with the second core, and is not for general use.

## Who is on each bus

| Bus | Devices |
| --- | --- |
| SPI1 | CC1101 (Sub-GHz), ST25R3916 (NFC) |
| SPI2 | Display, SD card |
| I2C1, internal | BQ25896 (charger), BQ27220 (battery gauge), LP5562 (backlight and LED) |

The rest of the pins are in `furi_hal_resources.c` and `.h`.

## Traps

- **The display and the SD card share SPI2.** Hold the card's select high before talking to the display, and give the bus a single owner once both are in use. They run at different speeds.
- **A card holds the bus until its select goes up,** and it needs one more byte of clocks after that, which upstream sends too. A write can keep it busy for hundreds of milliseconds, so [`sd.rs`](../../crates/storage/src/sd.rs) lets go of the bus while it waits, and the display goes on.
- **Upstream drives the card at 32 MHz,** although it calls that 16 MHz. The limit is 25 MHz until a card is asked to change to high speed, which upstream does not do (**Assumed**, from what we know of the specification). Upstream also does not check the sums of what it reads. We ask the card to check them, check them ourselves and try again, so a card that cannot keep up is noticed.
- **OK is the chip's boot pin.** It reads high when pressed, and the other five read low. Held during a reset, it starts ST's bootloader instead of the firmware.
- **There are two displays.** They need different contrast settings, and which one a device has is in its one-time memory. [`display.rs`](../../firmware/src/display.rs) uses the ERC values for both, so an MGG display will have the wrong contrast until we read it.
- **RFID and NFC share a pin.** `PA2` is the RFID pull and also the interrupt of the NFC chip, so only one can be active.
- **The backlight is not a pin.** It is a channel of the LP5562, over I2C. Without it the display still works, but dark.

## The way back

These come from upstream's `documentation/KeyCombo.md`:

- **Reset:** hold Left and Back for a couple of seconds.
- **ST's bootloader:** hold OK while the device resets. It is in ROM, so it works with any firmware, or with none, as long as the option bytes are intact. From there a computer can install a firmware over USB.
- **Left at boot** opens a friendlier recovery, but that is part of upstream's firmware. Installing ours removes it until we have our own.

This is why the option bytes are never written. They are what makes the OK key work.
