# Hardware

The Flipper Zero is hardware target `f7`: an STM32WB55RG with two cores. A Cortex-M4 at up to 64 MHz runs the firmware, and a Cortex-M0+ runs ST's radio stack.

Unless it says otherwise, everything here was **Read** in Momentum at `mntm-012`, mostly in `targets/f7/furi_hal`. What was read elsewhere names its source, and what nobody wrote down is marked **Assumed**. Nothing has been **Verified** on a device yet. Change the word when you verify something.

## Memory

- **Flash: 860 KB for us, out of 1 MB.** The radio stack starts at `0x080D7000`. [`memory.x`](../../firmware/memory.x) ends there, so a firmware that is too big fails to link instead of failing on the device. A device with a different radio stack can have a different limit, so an installer has to read it from the option bytes (`SFSA`).
- **RAM: 192 KB for us.** The remaining 64 KB is shared with the second core, and is not for general use. Ours is in two parts: 52 KB for what is always there, and 140 KB for [what comes and goes](modules.md#memory).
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
- **Embassy sets the clock of the date twice,** once with the crystal and once with all the other choices, and the second time it takes "none" unless it is told (**Read** in Embassy, December 2026). In the emulator that erased the date at every start. ST says that this choice cannot be changed twice (**Read** in RM0434), so a chip may not mind. We tell it both times.
- **Clock security on the slow crystal outlives a reset.** Upstream turns it on, and so do we. If the crystal ever stops, it stays off until security is turned off, so that comes first when the mark of a failure is there. The domain starts from nothing after that, so the start copies the date and the registers before it and puts them back, as upstream does. The date is late by as long as the crystal stood still. Nobody has seen this run: the emulator has no crystal that fails.
- **After a drop in power, that security can see a failure that is not there** (**Read** in ST's errata ES0394, 2.2.2). It stays off after such a start.
- **When a crystal dies:** without the slow one no task wakes, so the chip restarts. Without the fast one Embassy's handler panics. At the start the slow one gets 2 s, and then the domain is erased and it is tried again. If either never comes, the device stays dark. Upstream blinks a code for the slow one and restarts again and again.

### LPTIM1 keeps the time

It is the only timer that still counts in the deep sleep, and it leaves TIM1, TIM2 and TIM17 to the radios. [`time.rs`](../../firmware/src/time.rs) is our own driver for it, on Embassy's interface for one. Embassy's does none of these four things on this chip (**Read** in Embassy, December 2026):

- **One alarm at a time.** The timer needs a while to take an alarm, about two or three ticks (**Assumed**), and says when it has. What happens to one that is written before that is "unpredictable" (**Read** in RM0434, 30.4.10). Its answer stays until it is cleared, and Embassy does not clear it before the next one here. So it takes the old answer for the new one, and an alarm can be lost, for up to 2 s.
- **Nobody waits for that answer.** The timer has an interrupt for it, and an alarm that comes meanwhile is set there. Embassy waits with the interrupts off, for 60 to 90 µs if the ticks above are right.
- **A flag is cleared only in the interrupt of the timer, and only when it has one.** Otherwise the interrupt can stay on for good, and nothing else runs any more (**Read** in ES0394, 2.11.2).
- **Interrupts are chosen while the timer is off** (**Read** in RM0434, 30.7.3). Ours chooses once, before the start. Embassy changes them with each alarm.

The counter has 16 bits and goes round every 2 s. An alarm comes at least once a second, and each look at the counter adds what has passed since the one before, so there is no second interrupt that counts the rounds and could come too late.

**An alarm can be some ticks late.** The timer rings one tick after the match (**Read** in ES0394, 2.11.3), and takes its time for each alarm. So tasks wait for milliseconds with it, and never for microseconds: those take the cycle counter or a timer of their own.

**[`run.py`](../../scripts/clock-test/run.py) tests it,** with alarms at random, close behind one another, at the end of a round and seconds apart. Run it when the driver, the clocks or the revision of Embassy change: in the [emulator](emulator.md) with all our patches, in the one of `setup.sh --unassumed`, and with [`slow-compare.patch`](../../scripts/clock-test/slow-compare.patch) too, where the timer is as slow and as strict as ST's documents allow. They differ in what nobody has seen on a chip, so the clock has to be right in all of them.

### After the start, nothing may keep interrupts off for longer than 20 µs

This is a rule for our code, and nobody has seen on a chip whether it holds. An NFC card has to answer its reader in 86 µs, so nothing waits for the hardware in a critical section. Only Embassy does, while it starts the clocks, and no radio is on then. The longest that we measured was 3 µs, in an emulator that reads the flash without waiting, which a chip does not. The edges of a signal are caught and made by a timer and DMA, never by an interrupt alone.

**The way back from the deep sleep is one exception.** The chip wakes on its slow clock, and no interrupt may run before the fast one is back. That takes about half a millisecond (**Assumed**, from how long both PLLs and the crystal need). No radio is at work then, because its turn keeps the chip awake.

**A probe that reads the log is the other.** While one is attached and the buffer is full, `defmt-rtt` waits for it with the interrupts off (**Read** in its version 1.3.1). So a radio that fails only with a probe attached may have nothing wrong with it.

## What the two cores take turns with

The second core uses the flash, the clocks and the random numbers too. The chip has 32 hardware semaphores for that. ST's binary decides what each number means, so [`semaphore.rs`](../../firmware/src/semaphore.rs) has the ones of its `hsem_map.h`. Ask for one before touching what it stands for, even while the second core is off: whoever starts Bluetooth later will not know that you did not. We hold `Clock48` for good, so that the second core never turns off the 48 MHz that we use.

## Who is on each bus

| Bus | Devices |
| --- | --- |
| SPI1 | CC1101 (Sub-GHz), ST25R3916 (NFC), or whatever is on the header |
| SPI2 | Display, SD card |
| I2C1, internal | BQ25896 (charger), BQ27220 (battery gauge), LP5562 (backlight and LED) |

## Who has what

[`board.rs`](../../firmware/src/board.rs) takes every pin and peripheral once, by name, and gives it a home, also when its driver does not exist yet.

| Part | Home |
| --- | --- |
| TIM1, TIM2, TIM17, LPTIM2, SPI1, COMP1, ADC1, VREFBUF, all of DMA2, the request generators of DMAMUX, the pins of the radios and most of the header | The [bench](../../firmware/src/bench.rs) |
| USART1, DMA1 5 (out) and 6 (in), TX and RX | [`shared.rs`](../../firmware/src/shared.rs), as the serial port |
| LPUART1, I2C3, DMA1 1 (out) and 7 (in), C1 and C0 | `shared.rs`, as the low-power serial port |
| TIM16 | `shared.rs`, as the speaker |
| `PA3`, the 3.3 V of the header and of the SD card | `shared.rs`, as the supply |
| SPI2 with its three wires, DMA1 3 (in) and 4 (out) | `shared.rs`, as the display and the card |
| I2C1 | [`bus.rs`](../../firmware/src/bus.rs) |
| LPTIM1 | `time.rs`, and nobody else gets it |
| USB | Its driver |
| IPCC | The driver of the second core |
| Random numbers, AES1, public keys | One driver, which asks for the semaphore first |
| The flash | Whoever writes it |
| The date, its alarm and what is kept with it | [`calendar.rs`](../../firmware/src/calendar.rs) |
| The watchdog, and the interrupt of WWDG, which nothing else asks for | [`watch.rs`](../../firmware/src/watch.rs) |
| The deep sleep of the core, and so the loop at the end of `main` | [`sleep.rs`](../../firmware/src/sleep.rs) |
| The memory protection of the core | Regions 6 and 7 are of [`crash.rs`](../../firmware/src/crash.rs), and the others of whoever runs an app |
| The cycle counter | Everybody. The board starts it, and reading it changes nothing |
| `PA13` and `PA14` | A debug probe |
| LCD | Nobody. The Flipper has none, so its interrupt runs our tasks |
| AES2 | The second core |
| DMA1 2, COMP2, CRC, CRS, QUADSPI, SAI1, TSC, SysTick | Nobody |

**A new driver is one file.** It has the driver, its interrupts and its task. Then `main.rs` starts the task in one line, and `board.rs` stops saying that the part has no driver. What others want from it goes through functions of that file, such as `light::wish`, so no other driver changes.

**The loop at the end of `main` is where the chip sleeps.** The core gets there when no task has anything to do, and calls `sleep::rest` again and again.

## Who takes turns

There are fewer timers than radios, so the bench has what more than one of them needs. One job has the whole bench, and each driver in that job borrows only its own parts. Two that want the same part do not compile together. Two that share nothing do: infrared can send through its own LEDs or through A7 with the same code.

| | Timers | DMA | Also |
| --- | --- | --- | --- |
| Infrared | TIM1, TIM2 | DMA2 1, 2 | A7 of the header, instead of its own LEDs |
| RFID | TIM1, TIM2 | DMA2 1, 2 | The iButton pin, which is on its antenna, and the pin of the NFC interrupt |
| iButton | TIM1 | | |
| NFC | TIM1, TIM17 | | SPI1 |
| NFC as an ISO 14443-3A card | TIM1, TIM17, TIM2 | DMA2 1, 4 | SPI1, with its data pin as a plain output |
| NFC as an ISO 15693 card | TIM1, TIM17, TIM2, TIM16 | DMA2 1 to 5 | The same |
| Sub-GHz | TIM2 | DMA2 1, 2 | SPI1 |
| Sub-GHz with a CC1101 on the header | TIM17 | DMA2 3, 4, 5 | SPI1, with the pins of the header |
| Pulses on the header | TIM1 on A7, LPTIM2 on A4 | | |
| Serial ports of the header | | DMA1 5, 6 and 1, 7 | USART1 on TX and RX, LPUART1 on C1 and C0 |
| Transfers over SPI1 | | DMA2 6, 7 | |

- **DMA2 is the bench's, and DMA1 is for what works beside a radio.** Any channel can serve any part, so the numbers are our choice. Upstream makes the signal of an NFC card with DMA1 1 and 2, and moves the data of SPI2 over DMA2 6 and 7, so there the two buses take turns.
- **Each serial port has a channel for each direction,** because modules and a bridge to USB receive while they send. Upstream has one for what comes in, and the core writes what goes out.
- **Upstream also has a reader of pulses** on TIM2 with DMA1 4 and 5, which none of its own code uses. Ours would be on the bench, with the channels of Sub-GHz.
- **The header is in three.** Sub-GHz notes the position that a GPS tells, so each serial port has turns apart from the bench.
- **The speaker is not on the bench,** because tones play whatever a radio does. An ISO 15693 card needs its timer to hear the reader, and Sub-GHz lets the person hear a signal. Whoever has it makes the sound, and the tones of the interface are left out meanwhile.

**How a turn works.** [`turns`](../../crates/turns/src/lib.rs) gives a part to one at a time, in the order in which they asked. `take` waits, and `try_take` says at once that somebody has it, so that a screen can say so.

- **A part always comes back at rest,** when a job ends and also when it is dropped halfway, because dropping the turn is what does it. The bench stops its DMA and puts its timers and SPI1 as after a reset. It also closes its interrupt lines, holds each select high, and low each pin that sends. So no driver finds what the one before it left.
- **What is behind the part is up to the driver.** A radio chip goes to sleep in the `Drop` of its driver, over a blocking transfer. Code after an `await` does not run when a job is dropped.
- **Whoever needs two parts takes them in the order of `Shared`,** from the top. Otherwise two could wait for each other forever.
- **A turn on SPI2 or I2C1 is short,** a frame or a transfer, because the display and the light cannot wait. The others last as long as the job.
- **The one long turn on SPI2 is a card that has to start again.** For 250 ms its 3.3 V are off, and the three wires, its select and its contact are low, or it would get power through them. The display stands still meanwhile, as upstream's does. The driver of the card takes the supply and then SPI2, and makes plain outputs of the wires, so if it is dropped halfway both come back at rest.
- **A dropped transfer can leave I2C1 stuck.** The part itself starts again, but a chip that was in the middle of a byte still holds the data line low until the clock moves. Nothing drops one today. The first driver that does has to give the bus those clock pulses, in the `rest` of `bus.rs`.
- **Nobody is told that somebody waits.** Something that listens in the background all the time, as upstream does for modules on the serial port, has to give its turn back by itself. So the file of the header will have a function that asks its listener for the port, and whoever wants the port calls it before `take`.
- **Eight can wait for the same part.** A ninth asks again and again until it has a place, and what is less urgent than the tasks stands still meanwhile.

## Interrupts

Each one is bound in the file of its driver, also when what it drives takes turns, such as the serial ports. Only the ones that more than one driver needs are in [`interrupts.rs`](../../firmware/src/interrupts.rs), because each can only be bound once: those of the bench, of SPI2 and of the lines that the keys are on.

| Urgency | Who |
| --- | --- |
| 4 | TIM1, TIM2, TIM17, line 2 (the NFC chip, or B2) and lines 10 to 15 (the iButton, and four keys) |
| 8 | Everything else |
| 14 | What notices that a task hangs, so that it can stop one |
| 15 | The tasks |

- **A radio that has microseconds runs its code in the interrupt itself.** It borrows that right with the part, and the code is gone when the job ends. What came before the code was there never runs it. Everybody else wakes a task, which can be 2 ms late while a frame is drawn.
- **A line belongs to a number, whatever the port.** The keys have 3, 6 and 10 to 13. So A6, B3, C3, TX and the contact that says whether there is an SD card can have no interrupt, and somebody has to look at them. Upstream stops with an error when it is asked for one of these. A7 and RX share line 7, and B2 and the NFC chip line 2.

## On the internal I2C

- **Speed:** 400 kHz, and 100 kHz for boards up to version 10.
- **LP5562, the lights.** It may not say that it heard its own reset, so an error there means nothing (**Assumed**). It needs 488 µs after it is turned on. The amber in [`light.rs`](../../crates/parts/src/light.rs) is **Assumed** until someone sees it.
- **BQ25896, the charger.** Its watchdog puts every register back unless it is turned off. Reading its faults clears them, so only `power.rs` reads them, and the log has each one.
- **BQ27220, the gauge.** It stays on with the device off and remembers the battery. We teach it only when what it has is not what we would write, and it takes all the values or none. Its datasheet is wrong about how to write to it, so [`gauge.rs`](../../firmware/src/gauge.rs) keeps upstream's order and waits. A gauge that does not know the battery says any number, so then we show none.

## The NFC chip

The ST25R3916 has a driver that builds on a computer, [`oxiflipper-st25r3916`](../../crates/st25r3916/src/lib.rs). It asks the board for the SPI, the interrupt line with the moment of its rise, and both lines as plain wires. **Read** in its data sheet, DS12484 revision 8, unless it says otherwise:

- **It can be a card of ISO14443 type A and of FeliCa.** It is one of ISO15693 only as an antenna on two wires, with the coding on us. It cannot be one of type B.
- **As a card, it keeps the parity to itself.** It only says that one was not the odd one. A MIFARE Classic reader encrypts the parity, so the card cannot check it, and Momentum does not either.
- **It keeps the 86 µs of type A by itself,** when the answer is in its FIFO by then. A stop command in between makes it forget the moment. An answer with a parity of its own goes over the wires, and there the moment is on us, counted from the interrupt at the end of the question. How long after the true end that interrupt comes is written nowhere, and has to be measured on a device.
- **After power, and after each command that puts its registers back,** it wants the bytes `FC 04 10`, or it turns itself off for being hot before it is.

## The Sub-GHz chip

The one inside and the one of a module on the header are both a CC1101, and [`cc1101`](../../crates/cc1101/src/lib.rs) drives either. It knows no pin of ours, so this is what whoever joins them has to get right. It was **Read** in TI's data sheet (SWRS061I) and its errata (SWRZ020E), unless it says otherwise.

- **SPI1 at 4 MHz, in mode 0.** The chip takes 6.5 MHz when bytes follow each other without a pause, and 8 MHz, which upstream uses, only for one byte at a time. SPI1 gets 64 MHz and halves it, so 4 is the next.
- **The data line of the bus says when the chip is ready,** while it is selected and before the first bit. So that pin is also read as a pin. The line of the header needs a pull-up, or a missing module looks like one that is ready.
- **The chip and the processor both can drive the data pin** (GDO0). The processor's pin is an output only while a `Sending` exists: after `send` gave it, and before it is dropped. Until then it is an input with a pull to low, because with OOK a pin that nobody holds could go out as a signal (**Assumed**).
- **Three filters lead to the antenna inside,** and the pin of a switch and the chip's own GDO2 choose one. On a module GDO2 is high to listen and low to send, and `PC3` turns on the amplifier of an E07 (**Read** in upstream).
- **Sleep forgets.** Seven of the levels of power, the registers from 0x29 on and any packet are gone. So a job starts with a reset, and never from what an earlier one left.
- **Only what a reset does not leave as it has to be is written,** and what it leaves comes from the data sheet. That a module with a copy of the chip starts with the same values is **Assumed**. On one that does not, a setting would end up different from upstream's, which writes every setting of a preset.
- **The synthesizer can fail to hold a frequency,** and only a register says so. The ranges that upstream allows are wider than the data sheet's, and which part of them a chip holds is **Assumed** to differ from one to the next.

## Sleep and power

**The chip sleeps deeply (Stop 2) whenever it may.** Only the slow crystal goes on, with the clock of the tasks and the date. A key, the next time that a task waits for, and an alarm wake it, and all of that is at least once a second. It may not while somebody has a turn with a part, because its clock would stop: a [`Turn`](../../firmware/src/turns.rs) forbids it by being there, so no driver has to remember. A driver that needs a clock without a turn holds `sleep::stay_awake()`. A probe forbids it too, and so does the person with upstream's setting for it.

- **The other core has a say.** Both semaphores of upstream are taken first. We also ask for Stop 2 on behalf of the second core, as upstream does, and assume that a core that never started does not keep the chip awake (**Assumed**).
- **The date that a program reads is a copy,** and is from before the sleep for up to 60 µs after it. `calendar::now` waits for a new one.

**Off is off.** The charger cuts the battery off, and nothing keeps running but the date and the gauge. Before that:

- **The 3.3 V of the header are on,** or the slow crystal can stop, and with it the date (**Read** in upstream, which found it so).
- **The alarm gets its wire,** which turns the device on. It is off while the device runs. An alarm for more than a day from now also has the day in it, or the device would turn on every morning until then. Upstream has only daily alarms, and takes over ours as one.
- **With a cable in, the device cannot go off.** It stays dark until the cable leaves, and any key starts it again.

**The battery.** The limits of upstream are in [`services`](../../crates/services/src/battery.rs) as rules that a computer tests. Ours starts to charge again 5 % below the limit that the person chose, where upstream goes on and off around it. When the gauge says that the battery is empty there are 90 s to find a cable.

**The 5 V of the header** come from the cable while there is one, and from the battery after it leaves. The charger refuses to make them with a cable in, so we ask again when it is gone. After a short circuit they stay off until everybody who wanted them let go.

## What outlives a restart

**Twenty registers that are kept with the date** hold what upstream keeps there, in its layout: [`kept.rs`](../../crates/services/src/kept.rs) reads the hand, the hours, silence, the log and the light sleep, and writes only how to start. So the person finds these settings in either firmware. We never leave a value in the register where upstream keeps the address of its last message, because it would show whatever is there.

**What went wrong** is in memory that no start clears. A panic, a fault, an interrupt that nobody handles, a stack that ran over and a task that hangs all end in [`crash.rs`](../../firmware/src/crash.rs), which writes the reason, the registers and who called whom, and restarts. The next start tells it once. `arm-none-eabi-addr2line -e` with the ELF of that build says the lines.

- **It has a stack of its own,** because the other one may be what broke.
- **1 KB below the stack may not be touched, nor the first megabyte,** where a null pointer goes. A call that takes more than 1 KB at once can jump over it.
- **A hang is noticed twice.** The clock of the tasks looks whether they took a turn in the last four seconds, and the record says where it hangs. If that interrupt does not come either, the chip's own watchdog restarts it after eight, and then there is no record.
- **An app that never waits is not a hang.** It runs below the tasks, and they go on.
- **With a probe attached the chip stops instead,** so that somebody can look, and the watchdog stands still.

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

- **The display and the SD card share SPI2,** at different speeds. Whoever has the turn sets its own, and both selects are high in between.
- **A card holds the bus until its select goes up,** and it needs one more byte of clocks after that, which upstream sends too. A write can keep it busy for hundreds of milliseconds, so [`sd.rs`](../../crates/storage/src/sd.rs) lets go of the bus while it waits, and the display goes on.
- **Upstream drives the card at 32 MHz,** although it calls that 16 MHz. The limit is 25 MHz until a card is asked to change to high speed, which upstream does not do (**Assumed**, from what we know of the specification). Upstream also does not check the sums of what it reads. We ask the card to check them, check them ourselves and try again, so a card that cannot keep up is noticed.
- **OK is the chip's boot pin.** It reads high when pressed, and the other five read low. Held during a reset, it starts ST's bootloader instead of the firmware.
- **There are two displays,** ERC and MGG. They need different contrast settings, and the one-time memory says which one a device has. One that does not say has the ERC.
- **RFID and NFC share a pin.** `PA2` is the RFID pull and also the interrupt of the NFC chip, so only one can be active. While nobody has it, it is high, and `PB13` is low. That is how upstream leaves them at the start and after RFID, and it says that this pulls the antenna down from both sides. After NFC upstream leaves `PA2` open instead.
- **Two pins send when they are high:** `PB9` (infrared) and `PB13` (RFID). They are held low from the start and whenever nobody uses them.
- **The backlight is not a pin.** It is a channel of the LP5562, over I2C. Without it the display still works, but dark.
- **Some people put three LEDs of any color in its place** (SK6805), with the pin of the motor, `PA8`, as their only wire (**Read** in upstream). So the pin takes turns, and such a Flipper does not vibrate. [`strip.rs`](../../firmware/src/strip.rs) sends to them with upstream's times and with the interrupts off for one pulse at a time, where upstream has them off for all 100 µs. Nothing is sent before the person says that the LEDs are there.

## What to look at first on a device

What the emulator cannot say about the services, with what goes wrong if we are mistaken:

1. **The way back from Stop 2.** The emulator only waits there. If a clock does not come back, the device hangs with its display on, and the watchdog restarts it every eight seconds. Measure the current too: a second core that keeps the chip awake costs battery and shows nothing.
2. **The watchdog of the chip,** which the emulator does not have: plant a loop with the interrupts off.
3. **Turning off, and back on with Back, with a cable and with the alarm.** Then look whether the date went on.
4. **The date from Momentum to here and back.**
5. **The 5 V,** with nothing on the header, with a load, and with a cable that comes and goes.
6. **The pulses for LEDs of any color,** with an oscilloscope on `PA8`: 0.3 µs high for a 0 and 0.6 µs for a 1.

## The way back

These come from upstream's `documentation/KeyCombo.md`:

- **Reset:** hold Left and Back for a couple of seconds.
- **ST's bootloader:** `restart(Boot::Bootloader)` goes there once. Or hold OK while the device resets. It is in ROM, so it works with any firmware, or with none, as long as the option bytes are intact. From there a computer can install a firmware over USB.
- **Left at boot** opens a friendlier recovery, but that is part of upstream's firmware. Installing ours removes it until we have our own.

This is why the option bytes are never written. They are what makes the OK key work.
