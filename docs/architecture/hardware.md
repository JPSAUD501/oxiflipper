# Hardware

The Flipper Zero is hardware target `f7`: an STM32WB55RG with two cores. A Cortex-M4 at up to 64 MHz runs the firmware, and a Cortex-M0+ runs ST's radio stack.

Unless it says otherwise, everything here was **Read** in Momentum at `mntm-012`, mostly in `targets/f7/furi_hal`. What was read elsewhere names its source, and what nobody wrote down is marked **Assumed**. Nothing has been **Verified** on a device yet. Change the word when you verify something.

## Memory

- **Flash: 860 KB for us, out of 1 MB.** The radio stack starts at `0x080D7000`. [`memory.x`](../../firmware/memory.x) ends there, so a firmware that is too big fails to link instead of failing on the device. A device with a different radio stack can have a different limit, so an installer has to read it from the option bytes (`SFSA`).
- **RAM: 192 KB for us.** The remaining 64 KB is shared with the second core, and is not for general use.
- **One-time memory: 32 bytes at `0x1FFF7000`** say which board, display, case, region and name a device has. The factory changed the layout twice, and [`identity.rs`](../../crates/parts/src/identity.rs) reads all three. The second half of the newest one is written later, so it can be missing. We only read it.

## Clocks

[`clock.rs`](../../firmware/src/clock.rs) sets them once, at the start.

| What | From | At |
| --- | --- | --- |
| The core and every bus | 32 MHz crystal, PLL | 64 MHz |
| The second core | The same | 32 MHz, the most that it takes |
| USB and random numbers | 32 MHz crystal, PLLSAI1 | 48 MHz |
| The time of every task (LPTIM1), the date, and the radio stack's wake-up | 32,768 Hz crystal | 32,768 Hz |
| The converter of the core voltage (SMPS) | HSI | 4 MHz |

- **The 32 MHz crystal needs a tuning of `0x26`,** set before it starts. The radios are timed by it.
- **The date lives in the backup domain,** which stays on through a reset. Embassy erases that domain when what it finds there is not what it was asked for (**Read** in Embassy), so the slow crystal is set exactly as upstream sets it. Installing one firmware over the other should then keep the date (**Assumed**).
- **Clock security on the slow crystal outlives a reset.** Upstream turns it on, and so do we. If the crystal ever stops, it stays off until security is turned off, so that comes first when the mark of a failure is there. The date is lost then.
- **After a drop in power, that security can see a failure that is not there** (**Read** in ST's errata ES0394, 2.2.2). It stays off after such a start.
- **When a crystal dies:** without the slow one no task wakes, so the chip restarts. Without the fast one Embassy's handler panics. If either is dead at the start, Embassy waits for it forever, with the display dark (**Read** in Embassy).

### LPTIM1 keeps the time

It is the only timer that still counts in the deep sleep that we want later, and it leaves TIM1, TIM2 and TIM17 to the radios. It has two traps:

- **An alarm can be lost.** Embassy waits for the chip to say that it took an alarm, but on this chip never clears what it said about the one before (**Read** in Embassy, December 2026). Two alarms within about 90 µs could then lose one, for up to 2 s (**Assumed**). We turn on the interrupt that clears it, which leaves one rare case: two alarms set inside the same critical section.
- **Setting one takes about 60 to 90 µs with the interrupts off** (**Assumed**, from the length of two or three ticks). So the edges of a signal are caught and made by a timer and DMA, never by an interrupt alone.

## What the two cores take turns with

The second core uses the flash, the clocks and the random numbers too. The chip has 32 hardware semaphores for that. ST's binary decides what each number means, so [`semaphore.rs`](../../firmware/src/semaphore.rs) has the ones of its `hsem_map.h`. Ask for one before touching what it stands for, even while the second core is off: whoever starts Bluetooth later will not know that you did not. We hold `Clock48` for good, so that the second core never turns off the 48 MHz that we use.

## Who is on each bus

| Bus | Devices |
| --- | --- |
| SPI1 | CC1101 (Sub-GHz), ST25R3916 (NFC), or whatever is on the header |
| SPI2 | Display, SD card |
| I2C1, internal | BQ25896 (charger), BQ27220 (battery gauge), LP5562 (backlight and LED) |

Every pin is taken once, by name, in [`board.rs`](../../firmware/src/board.rs).

## Who takes turns

There are fewer timers than radios. [`bench.rs`](../../firmware/src/bench.rs) lends them to one at a time, and asking for a second one while the first is there does not compile.

| | Timers | DMA2 channels | Also |
| --- | --- | --- | --- |
| Infrared | TIM1, TIM2 | 1, 2 | |
| RFID | TIM1, TIM2 | 1, 2 | The iButton pin, which is on its antenna, and the pin of the NFC interrupt |
| iButton | TIM1 | | |
| NFC | TIM1, TIM17 | | SPI1 |
| Sub-GHz | TIM2 | 1, 2 | SPI1 |
| Header | TIM1, TIM17, LPTIM2 | 3, 4, 5 | SPI1 |

LPTIM1 (the time) and TIM16 (the speaker) are never lent.

## On the internal I2C

- **Speed:** 400 kHz, and 100 kHz for boards up to version 10.
- **LP5562, the lights.** It may not say that it heard its own reset, so an error there means nothing (**Assumed**). It needs 488 µs after it is turned on. The amber in [`light.rs`](../../crates/parts/src/light.rs) is **Assumed** until someone sees it.
- **BQ25896, the charger.** Its watchdog puts every register back unless it is turned off.
- **BQ27220, the gauge.** It stays on with the device off and remembers the battery. We teach it only when what it has is not what we would write, and it takes all the values or none. Its datasheet is wrong about how to write to it, so [`gauge.rs`](../../firmware/src/gauge.rs) keeps upstream's order and waits. A gauge that does not know the battery says any number, so then we show none.

## Traps

- **The display and the SD card share SPI2.** Hold the card's select high before talking to the display, and give the bus a single owner once both are in use. They run at different speeds.
- **OK is the chip's boot pin.** It reads high when pressed, and the other five read low. Held during a reset, it starts ST's bootloader instead of the firmware.
- **There are two displays,** ERC and MGG. They need different contrast settings, and the one-time memory says which one a device has. One that does not say has the ERC.
- **RFID and NFC share a pin.** `PA2` is the RFID pull and also the interrupt of the NFC chip, so only one can be active.
- **Two pins send when they are high:** `PB9` (infrared) and `PB13` (RFID). They are held low from the start and whenever nobody uses them.
- **The backlight is not a pin.** It is a channel of the LP5562, over I2C. Without it the display still works, but dark.

## The way back

These come from upstream's `documentation/KeyCombo.md`:

- **Reset:** hold Left and Back for a couple of seconds.
- **ST's bootloader:** hold OK while the device resets. It is in ROM, so it works with any firmware, or with none, as long as the option bytes are intact. From there a computer can install a firmware over USB.
- **Left at boot** opens a friendlier recovery, but that is part of upstream's firmware. Installing ours removes it until we have our own.

This is why the option bytes are never written. They are what makes the OK key work.
