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

It is the only timer that still counts in the deep sleep that we want later, and it leaves TIM1, TIM2 and TIM17 to the radios. [`time.rs`](../../firmware/src/time.rs) is our own driver for it, on Embassy's interface for one. Embassy's does none of these four things on this chip (**Read** in Embassy, December 2026):

- **One alarm at a time.** The timer needs a while to take an alarm, about two or three ticks (**Assumed**), and says when it has. What happens to one that is written before that is "unpredictable" (**Read** in RM0434, 30.4.10). Its answer stays until it is cleared, and Embassy does not clear it before the next one here. So it takes the old answer for the new one, and an alarm can be lost, for up to 2 s.
- **Nobody waits for that answer.** The timer has an interrupt for it, and an alarm that comes meanwhile is set there. Embassy waits with the interrupts off, for 60 to 90 µs if the ticks above are right.
- **A flag is cleared only in the interrupt of the timer, and only when it has one.** Otherwise the interrupt can stay on for good, and nothing else runs any more (**Read** in ES0394, 2.11.2).
- **Interrupts are chosen while the timer is off** (**Read** in RM0434, 30.7.3). Ours chooses once, before the start. Embassy changes them with each alarm.

The counter has 16 bits and goes round every 2 s. An alarm comes at least once a second, and each look at the counter adds what has passed since the one before, so there is no second interrupt that counts the rounds and could come too late.

**An alarm can be some ticks late.** The timer rings one tick after the match (**Read** in ES0394, 2.11.3), and takes its time for each alarm. So tasks wait for milliseconds with it, and never for microseconds: those take the cycle counter or a timer of their own.

**[`run.py`](../../scripts/clock-test/run.py) tests it,** with alarms at random, close behind one another, at the end of a round and seconds apart. Run it when the driver, the clocks or the revision of Embassy change: in the [emulator](emulator.md) with all our patches, in the one of `setup.sh --unassumed`, and with [`slow-compare.patch`](../../scripts/clock-test/slow-compare.patch) too, where the timer is as slow and as strict as ST's documents allow. They differ in what nobody has seen on a chip, so the clock has to be right in all of them.

### After the start, interrupts are never off for longer than 20 µs

An NFC card has to answer its reader in 86 µs, so nothing waits for the hardware in a critical section. Only Embassy does, while it starts the clocks, and no radio is on then. The edges of a signal are caught and made by a timer and DMA, never by an interrupt alone.

**A probe that reads the log is the exception.** While one is attached and the buffer is full, `defmt-rtt` waits for it with the interrupts off (**Read** in its version 1.3.1). So a radio that fails only with a probe attached may have nothing wrong with it.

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

There are fewer timers than radios. [`bench.rs`](../../firmware/src/bench.rs) has every part that more than one of them needs, and a driver borrows only its own. Two that want the same part do not compile together. Two that share nothing do, and some have to: Sub-GHz notes the position that a GPS on the header tells, and infrared can also send through A7.

| | Timers | DMA1 channels | DMA2 channels | Also |
| --- | --- | --- | --- | --- |
| Infrared | TIM1, TIM2 | | 1, 2 | A7 of the header, instead of its own LEDs |
| RFID | TIM1, TIM2 | | 1, 2 | The iButton pin, which is on its antenna, and the pin of the NFC interrupt |
| iButton | TIM1 | | | |
| NFC | TIM1, TIM17 | | | SPI1 |
| NFC as an ISO 14443-3A card | TIM1, TIM17, TIM2 | 1, 2 | | SPI1, with its data pin as a plain output |
| NFC as an ISO 15693 card | TIM1, TIM17, TIM2, TIM16 | 1, 2 | 2, 3, 5 | The same |
| Sub-GHz | TIM2 | | 1, 2 | SPI1 |
| Sub-GHz with a CC1101 on the header | TIM17 | | 3, 4, 5 | SPI1, with the pins of the header |
| Pulses on the header | TIM1 on A7, LPTIM2 on A4 | | | |
| Serial ports of the header | | 6, 7 | | USART1 on TX and RX, LPUART1 on C1 and C0 |
| Transfers over SPI1 | | | 6, 7 | |

- **SPI2 needs channels of its own.** Upstream moves its data over DMA2 6 and 7 too, so there the two buses take turns. DMA1 has 3, 4 and 5 free, so ours need not.
- **TIM16 is the speaker's.** It is not on the bench, because tones play whatever a radio does. An ISO 15693 card needs it to hear the reader, and no other timer is left then. So that driver will borrow the speaker, and there is no tone meanwhile. Sub-GHz will borrow it too, to let the person hear a signal. Nothing lends the speaker yet: that comes with the first of the two.
- **LPTIM1 is the time,** and nobody else gets it.

## On the internal I2C

- **Speed:** 400 kHz, and 100 kHz for boards up to version 10.
- **LP5562, the lights.** It may not say that it heard its own reset, so an error there means nothing (**Assumed**). It needs 488 µs after it is turned on. The amber in [`light.rs`](../../crates/parts/src/light.rs) is **Assumed** until someone sees it.
- **BQ25896, the charger.** Its watchdog puts every register back unless it is turned off.
- **BQ27220, the gauge.** It stays on with the device off and remembers the battery. We teach it only when what it has is not what we would write, and it takes all the values or none. Its datasheet is wrong about how to write to it, so [`gauge.rs`](../../firmware/src/gauge.rs) keeps upstream's order and waits. A gauge that does not know the battery says any number, so then we show none.

## The Sub-GHz chip

The one inside and the one of a module on the header are both a CC1101, and [`cc1101`](../../crates/cc1101/src/lib.rs) drives either. It knows no pin of ours, so this is what whoever joins them has to get right. It was **Read** in TI's data sheet (SWRS061I) and its errata (SWRZ020E), unless it says otherwise.

- **SPI1 at 4 MHz, in mode 0.** The chip takes 6.5 MHz when bytes follow each other without a pause, and 8 MHz, which upstream uses, only for one byte at a time. SPI1 gets 64 MHz and halves it, so 4 is the next.
- **The data line of the bus says when the chip is ready,** while it is selected and before the first bit. So that pin is also read as a pin. The line of the header needs a pull-up, or a missing module looks like one that is ready.
- **The chip and the processor both can drive the data pin** (GDO0). The processor's pin is an output only while a `Sending` exists: after `send` gave it, and before it is dropped. Until then it is an input with a pull to low, because with OOK a pin that nobody holds could go out as a signal (**Assumed**).
- **Three filters lead to the antenna inside,** and the pin of a switch and the chip's own GDO2 choose one. On a module GDO2 is high to listen and low to send, and `PC3` turns on the amplifier of an E07 (**Read** in upstream).
- **Sleep forgets.** Seven of the levels of power, the registers from 0x29 on and any packet are gone. So a job starts with a reset, and never from what an earlier one left.
- **Only what a reset does not leave as it has to be is written,** and what it leaves comes from the data sheet. That a module with a copy of the chip starts with the same values is **Assumed**. On one that does not, a setting would end up different from upstream's, which writes every setting of a preset.
- **The synthesizer can fail to hold a frequency,** and only a register says so. The ranges that upstream allows are wider than the data sheet's, and which part of them a chip holds is **Assumed** to differ from one to the next.

## Secrets

**The chip keeps AES keys that nobody can read,** in numbered slots. The second core loads one into AES1 when asked. Slots 1 to 10 come from the factory. Slot 11 is this device's own, and what upstream closes with it opens on no other Flipper. A slot is written once in the life of the device, so an empty one is filled only when the person said yes.

**What upstream closed with them has each four bytes the other way round** from what the AES standard says, because it hands the chip numbers as they lie in memory (**Read** in `furi_hal_crypto.c`). The driver keeps the order of the standard, and who reads such a file turns the bytes. If this is wrong, no security key of upstream opens here, so it is the first thing to try on a device that has one.

**A signature with P-256 will be made in software.** The security key needs two things of the curve: the public key of a private one, and a signature.

| Way | Flash | Time at 64 MHz | Same time for every key |
| --- | --- | --- | --- |
| [P256-Cortex-M4](https://github.com/Emill/P256-Cortex-M4), assembly, MIT | 6.5 KB | about 4 ms | Yes, by design. Its count of instructions was the same for all keys tried |
| `p256` of RustCrypto, Apache 2.0 or MIT | 31 KB | about 200 ms | Yes, by design, and the same count too |
| The accelerator of the chip (PKA) | Almost none | About 82 ms on average, with the CPU free | No |

The first is the one to take. The times of the two are instructions counted in an emulator, at one cycle each, so a device needs longer (**Assumed**). Those of the accelerator are **Read** in RM0434, tables 152 and 153. It says there that they depend on how many ones the secret number has, and a computer that measures many signatures learns from that. The second core uses the accelerator too, for pairing, so it would have to be asked for with a semaphore.

## Traps

- **The display and the SD card share SPI2.** Hold the card's select high before talking to the display, and give the bus a single owner once both are in use. They run at different speeds.
- **A card holds the bus until its select goes up,** and it needs one more byte of clocks after that, which upstream sends too. A write can keep it busy for hundreds of milliseconds, so [`sd.rs`](../../crates/storage/src/sd.rs) lets go of the bus while it waits, and the display goes on.
- **Upstream drives the card at 32 MHz,** although it calls that 16 MHz. The limit is 25 MHz until a card is asked to change to high speed, which upstream does not do (**Assumed**, from what we know of the specification). Upstream also does not check the sums of what it reads. We ask the card to check them, check them ourselves and try again, so a card that cannot keep up is noticed.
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
