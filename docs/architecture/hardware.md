# Hardware

The Flipper Zero is hardware target `f7`: an STM32WB55RG with two cores. A Cortex-M4 at up to 64 MHz runs the firmware, and a Cortex-M0+ runs ST's radio stack.

Unless it says otherwise, everything here was **Read** in Momentum at `mntm-012`, mostly in `targets/f7/furi_hal`. What was read elsewhere names its source, and what nobody wrote down is marked **Assumed**. Nothing has been **Verified** on a device yet. Change the word when you verify something.

## Memory

- **Flash: 860 KB for us, out of 1 MB, and 788 KB of them for the firmware.** The first 32 KB start it, and [bring the device back](update.md#what-is-in-the-flash) when it does not start. The last 40 are for a theme, 20 KB at `0x080CD000`, and for what has to outlive an update, 20 KB at `0x080D2000`. The radio stack starts at `0x080D7000`. [`memory.x`](../../firmware/memory.x) has all of these places, so a firmware that is too big fails to link instead of failing on the device. A device with a different radio stack can have a different limit, so the updater reads it from the option bytes (`SFSA`).
- **RAM: 192 KB for us.** It is in two parts: 56 KB for what is always there, and 136 KB for [what comes and goes](modules.md#memory). The remaining 64 KB is shared with the second core. The light radio stack, which comes on the device, leaves us 18 KB in the first half of it, the full one 10, and the extended one 2 (**Read** in the option bytes of upstream's release and in the model of the [emulator](emulator.md)). The two cores leave each other messages in the first 5 KB. What we keep [behind them](overview.md#decisions) is ours alone. The second half, at `0x20038000`, has 11 KB more. Some versions of the radio stack say that they leave 13 there and take two of them, so we take that off as upstream does (**Read** in `furi_hal_memory.c`).
- **A reset erases the memory that both cores share,** because the option byte `SRAM2RST` says so (**Read** in upstream's release). The other 192 KB keep what they had.
- **One-time memory: 32 bytes at `0x1FFF7000`** say which board, display, case, region and name a device has. The factory changed the layout twice, and [`identity.rs`](../../crates/parts/src/identity.rs) reads all three. The second half of the newest one is written later, so it can be missing. We only read it.

## Clocks

[`clock.rs`](../../firmware/src/clock.rs) sets them once, at the start.

| What | From | At |
| --- | --- | --- |
| The core and every bus | 32 MHz crystal, PLL | 64 MHz |
| The second core | The same | 32 MHz, the most that it takes |
| USB and random numbers | 32 MHz crystal, PLLSAI1 | 48 MHz |
| The time of every task (LPTIM1), the date, and the radio stack's wake-up | 32,768 Hz crystal, or [LSI without it](#without-the-slow-crystal) | 32,768 Hz |
| The converter of the core voltage (SMPS) | HSI | 4 MHz |
| Something outside, on TX, while a job gives it one | MSI, the slow crystal or the core | What the job asked for |

- **The 32 MHz crystal needs a tuning of `0x26`,** set before it starts. The radios are timed by it.
- **The date lives in the backup domain,** which stays on through a reset. Embassy erases that domain when what it finds there is not what it was asked for (**Read** in Embassy), so the slow crystal is set exactly as upstream sets it. Installing one firmware over the other should then keep the date (**Assumed**).
- **Embassy sets the clock of the date twice,** once with the crystal and once with all the other choices, and the second time it takes "none" unless it is told (**Read** in Embassy, December 2026). In the emulator that erased the date at every start. ST says that this choice cannot be changed twice (**Read** in RM0434), so a chip may not mind. We tell it both times.
- **Clock security on the slow crystal outlives a reset.** Upstream turns it on, and so do we. If the crystal ever stops, it stays off until security is turned off, so that comes first when the mark of a failure is there. The domain starts from nothing after that, so the start copies the date and the registers before it and puts them back, as upstream does. The date is late by as long as the crystal stood still.
- **After a drop in power, that security can see a failure that is not there** (**Read** in ST's errata ES0394, 2.2.2). It stays off after such a start.
- **When a crystal dies:** without the slow one no task wakes, so the chip restarts, and [goes on without it](#without-the-slow-crystal). Without the fast one Embassy's handler panics, and if it never comes at the start, the device stays dark.

### Without the slow crystal

At the start it gets 2 s. Then its domain is erased and it gets 2 s more. If it does not come, the date and the tasks go on with LSI, which is a part of the chip and needs no crystal. Each later start gives the crystal 2 s again, and when it comes, the date moves back to it with all that is kept there. Upstream blinks a code, restarts, and never gets further.

- **It says so.** The light shows Failed at each such start, the log has a line, and the time of day on the screen has a "~" before it.
- **LSI is about 32,000 Hz** and differs from one chip to the next, by some percent (**Assumed**, nobody has measured one here). The date divides it by 32,000. The tasks still count 32,768 to a second, so what waits is about 2 % late. What has to be exact does not go by either: radios, USB and signals have the fast crystal.
- **The date stands still while the device has no power but the one for the date,** because LSI does (**Assumed**).
- **There is no Bluetooth,** which is `Fault::NoCrystal`. The radio stack wakes by the slow crystal or by a part of the fast one (**Read** in the registers of the chip), never by LSI. Whether it would do with the second was not tried.
- **[`run.py`](../../scripts/crystal-test/run.py) tries it** in the emulator, whose patch 90 has a crystal that fails: it stops, stays away, comes back, or is not there from the beginning.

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

This is a rule for our code, and nobody has seen on a chip whether it holds. An NFC card has to answer its reader in 86 µs, so nothing waits for the hardware in a critical section. Only Embassy does, while it starts the clocks, and no radio is on then. The longest that we measured was 3 µs, in an emulator that reads the flash without waiting, which a chip does not. The edges of a signal are caught and made by a timer and DMA, never by an interrupt alone. A key of 1-Wire is the one exception, because its reader decides when each bit starts.

**The way back from the deep sleep is one exception.** The chip wakes on its slow clock, and no interrupt may run before the fast one is back. That takes about half a millisecond (**Assumed**, from how long both PLLs and the crystal need). The radios of this core are not at work then, because their turn keeps the chip awake. The one of Bluetooth has no turn here, so nobody sleeps deeply while its core is awake, which the next section says.

**A probe that reads the log is the other.** Only a firmware built with `--features probe` has something for it: the one that a person gets would need the memory for nothing. While one is attached and the buffer is full, `defmt-rtt` waits for it with the interrupts off (**Read** in its version 1.3.1). So a radio that fails only with a probe attached may have nothing wrong with it.

## What the two cores take turns with

The second core uses the flash, the clocks and the random numbers too. The chip has 32 hardware semaphores for that. ST's binary decides what each number means, so [`semaphore.rs`](../../firmware/src/semaphore.rs) has the ones of its `hsem_map.h`. Ask for one before touching what it stands for, even while the second core is off: whoever starts Bluetooth later will not know that you did not. We hold `Clock48` for good, so that the second core never turns off the 48 MHz that we use.

**The deep sleep waits for the second core to sleep first.** Before it the whole chip goes to its slow clock, and the radio of Bluetooth cannot do without the crystal. So [`sleep.rs`](../../firmware/src/sleep.rs) takes the semaphore of the clocks, and asks if the second core is in its own deep sleep (its bit in `PWR_EXTSCR`) or has the semaphore of who fell asleep first, as upstream does (**Read**). While it is awake this core only sleeps lightly, and asks again after the next interrupt. Upstream goes to the crystal then, and asks the second core to change the clock, which only stacks since 1.20.0 can. On the way back we wait for the same semaphore, because the second core may be the one that brings the crystal back. Then we go on to the fast clock ourselves, also when it is awake by then. Nobody has seen on a device whether a connection notices (**Assumed** that it does not).

**The flash is the one that both need all the time.** The radio reads its program from there, and nobody reads while something is erased or written. So [`flash.rs`](../../firmware/src/flash.rs) does what ST asks for (**Read** in AN5289, figure 10): it says before and after that it erases, looks for the two semaphores of the radio with the interrupts off, writes eight bytes or erases one page, and gives the turn back for at least a microsecond. The rest of this core has its turn then too, so nothing waits for longer than one page takes. Only pages between our program and the radio stack can be named, so no mistake reaches the stack.

## The second core

[`crates/second-core`](../../crates/second-core/src/lib.rs) decides what to say to it, [`second_core.rs`](../../firmware/src/second_core.rs) carries that, and [`bluetooth.rs`](../../firmware/src/bluetooth.rs) has what a session needs. Who wants the radio asks its one owner, [`platform/roles.rs`](../../firmware/src/platform/roles.rs).

- **We take its program as it is.** Nothing here installs, updates or removes one. It has to be the light or the full stack, 1.12.0 or later, as upstream asks. With another, or with none, everything but Bluetooth works, the keys too. With the extended one nobody can ask for a key either, because it leaves too little memory for the question. Below 1.20.0 the second core does not change the clocks for us, so nothing here counts on that.
- **It starts over between two roles.** A role is what others see: a device for phones, a keyboard, or nobody. ST has no command that takes a service away, so upstream starts the core over too. The answers that somebody waits for on its other channel, such as a key, come first.
- **The memory of a role comes from the arena,** 3.1 KB for what goes to a phone and comes from it, and goes back with the role. When there is none, the role waits for it, and an app hears that it cannot be that.
- **One owner gives the roles, one after the other,** and by its types nobody else can. It ends the role, keeps who paired, opens the pairings of the next, and only then begins it, because the second core reads them just once. The last wish counts, however many came meanwhile.
- **Whoever takes the radio comes before the phones,** and the phones come back by themselves after it. What the person opens takes it from another without a question. What a program starts does not, and hears who has it. An update closes all of it.
- **Nothing is in the air until somebody wants it.** A beacon goes out beside any role. When there is none, it goes out alone, and nobody can find the device or connect to it.
- **The beacon for finding the device comes back after a restart,** when the person left it on. [`platform/beacon.rs`](../../firmware/src/platform/beacon.rs) keeps all that it takes in the store of the device, so it needs no card, and goes out before one is read. That of an app goes first, because the second core sends one, and ends with the app. What a program turned on ends with a restart.
- **It can stop by a mistake of its own,** and then answers nothing any more. It leaves a mark at the start of the shared memory (**Read** in AN5289), and we look for it every five seconds. There is no Bluetooth then until the device starts again. Upstream crashes on purpose.
- **The phones, the remote and the scripts each have their own pairings,** as in Momentum, because each is another device to a computer. They are plain bytes in the memory of the device, so Bluetooth is the same without a card. The card has them too, where Momentum has them: `.int/.bt.keys`, and `.bt_hid.keys` in `apps_data/hid_ble` and `apps_data/bad_kb`.
- **Each app has pairings of its own too,** by the name of its folder. All of them are in one value in the memory of the device, `bluetooth.apps`, of at most 2,068 bytes, because a book for each would fill it. When a new one does not fit, the app whose pairings changed longest ago is forgotten. They are not on the card, where another app could read them. What Momentum's version of an app left in its folder is taken once, and what an app forgot does not come back from there.
- **An app is one more role:** a keyboard, the serial port, or services that only it knows. [`crates/app-bluetooth`](../../crates/app-bluetooth/src/lib.rs) says what it may do, and [`ports/app_bluetooth.rs`](../../firmware/src/ports/app_bluetooth.rs) asks the owner for it. The second core has room for eight services and 68 attributes, as upstream sets it. When it refuses those of an app, that role ends, the app hears it, and Bluetooth goes on. A program that sends more than an app has read loses the packet and not its session, because the programs that talk to Momentum's serial apps do not ask how much room there is (**Assumed**).
- **A file on the card counts when we did not write it.** We keep the sum of what we wrote last, so a file with another sum is of another firmware. It is taken then, and until it is, it is never written over. One that cannot be read stays beside, with `.bad` at the end of its name. Nothing of this happens while the device is locked, so nobody gets in with a card of their own.
- **To forget one device, the radio stops for a moment.** Only the second core can take it out, and only from the pairings that it runs with. So the owner opens them with nobody able to connect, and then goes on with what was there.
- **We keep all of the memory that its pairings are in,** 2,028 bytes. Upstream keeps the bytes up to the end of the last change, but only the second core knows which of them count, and upstream reads the longer file too.
- **ST's installer can run in its place,** after an update that did not end, or when it was asked for its state twice (**Read** in AN5185, 2.3). We say so and stay there. Upstream leaves it by itself, which restarts the whole chip.
- **The installer writes 52 bytes about itself** where the radio stack writes 32 (**Read** in ST's `mbox_def.h`, and seen in the emulator).
- **When its room for paired devices is full, it forgets all of them** and keeps only the new one (**Read** in AN5270, 2.5.20). It does so by itself.
- **Some of what we ask is not in ST's list** (**Read** in AN5270 rev 36, written for 1.25.0). The light stack has no way to send twice as fast, and we go on without it when it says no. The strength of the air in a test is listed for no stack at all, and upstream asks for it too.
- **What nobody has seen on a chip,** in the order to look at it: that it starts and says 1.20.0. That a phone pairs, and pairs again after the role changed. That the root keys of an upstream `.bt.keys` and its devices are taken, because the bytes of the devices are ST's own and no document has them. That a page of the flash is written while a phone sends. Then the power and the pace that it really sends with, against a receiver. Then an app: what the chip says to services that it has no room for, and how soon it takes the next value after it said no, which we ask again for a second (**Assumed**).

**[`run.py`](../../scripts/bluetooth-test/run.py) tests it,** with a phone and a computer that the script plays in the [emulator](emulator.md). [`momentum.py`](../../scripts/bluetooth-test/momentum.py) gives the `.bt.keys` of that test to Momentum, and gets one back for ours. [Another one](../../scripts/beacon-test/run.py) tests whose beacon goes out, and which one comes back. [One more](../../scripts/app-bluetooth-test/run.py) tests what an app may be, and that each has its own pairings. Run all four when anything here changes.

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
| TIM1, TIM2, TIM17, SPI1, COMP1, all of DMA2, the request generators of DMAMUX, lines 2 and 14, the pins of the radios, and pin 17 of the header, which is the one of the iButton | The [bench](../../firmware/src/bench.rs) |
| The other pins of the header, with lines 0, 1, 4 and 7, LPTIM2, ADC1, VREFBUF, I2C3, USART1 with DMA1 5 (out) and 6 (in), and LPUART1 with DMA1 1 (out) and 7 (in) | [The owner of the header](../../firmware/src/header/owner.rs) |
| TIM16, DMA1 2 | [`shared.rs`](../../firmware/src/shared.rs), as the speaker |
| `PA3`, the 3.3 V of the header and of the SD card | `shared.rs`, as the supply |
| SPI2 with its three wires, DMA1 3 (in) and 4 (out) | `shared.rs`, as the display and the card |
| The select of the card and its contact, C12 and C10 | [`card.rs`](../../firmware/src/card.rs) |
| I2C1 | [`bus.rs`](../../firmware/src/bus.rs) |
| LPTIM1 | `time.rs`, and nobody else gets it |
| USB, `PA11` and `PA12` | `shared.rs`, as [the cable](#the-cable) |
| IPCC | `second_core.rs`. `bluetooth.rs` has its channels, and whoever needs the second core for something else asks it over `shared.rs` |
| Random numbers, AES1, the flash | `shared.rs`, as [`random.rs`](../../firmware/src/random.rs), [`secrets.rs`](../../firmware/src/secrets.rs) and `flash.rs`. Each asks for its semaphore |
| Public keys (PKA) | No driver |
| The date, its alarm and what is kept with it | [`calendar.rs`](../../firmware/src/calendar.rs) |
| The watchdog, and the interrupt of WWDG, which nothing else asks for | [`watch.rs`](../../firmware/src/watch.rs) |
| The deep sleep of the core, and so the loop at the end of `main` | [`sleep.rs`](../../firmware/src/sleep.rs) |
| The memory protection of the core | Regions 6 and 7 are of [`crash.rs`](../../firmware/src/crash.rs), and the others of whoever runs an app |
| The cycle counter | Everybody. The board starts it, and reading it changes nothing |
| `PA13` and `PA14`, which are SIO and SWC on the header | The owner of the header. A debug probe has them while no job does |
| LCD | Nobody. The Flipper has none, so its interrupt runs our tasks |
| TSC | Nobody. The Flipper has nothing to touch, so its interrupt runs [the device as a card](jobs.md#the-shape-of-a-port) |
| SAI1 | Nobody. Its interrupt runs the one task of [`display.rs`](../../firmware/src/display.rs), over the others |
| AES2 | The second core |
| COMP2, CRC, CRS, QUADSPI, SysTick | Nobody |

**A new driver is one file.** It has the driver, its interrupts and its task. Then `main.rs` starts the task in one line, and `board.rs` stops saying that the part has no driver. What others want from it goes through functions of that file, such as `light::wish`, so no other driver changes.

**The loop at the end of `main` is where the chip sleeps.** The core gets there when no task has anything to do. It runs the app that wants to run, or calls `sleep::rest`, again and again.

## Who takes turns

There are fewer timers than radios, so the bench has what more than one of them needs. One job has the whole bench, and each driver in that job borrows only its own parts. Two that want the same part do not compile together. Two that share nothing do: infrared can send through its own LEDs or through A7 with the same code.

| | Timers | DMA | Also |
| --- | --- | --- | --- |
| Infrared | TIM1, TIM2 | DMA2 1, 2 | With a module on the header, A7 instead of its own LEDs |
| RFID | TIM1, TIM2 | DMA2 1, 2 | The iButton pin, which is on its antenna, and the pin of the NFC interrupt |
| iButton | TIM1, TIM2 | DMA2 1, 2 | Line 14. The pin and the comparator of RFID, for the keys that talk by themselves |
| NFC | | | SPI1, line 2 |
| NFC as a card | TIM2 | DMA2 1, 2 | The same, and for ISO 15693 the data pin of SPI1 as a plain output |
| Sub-GHz | TIM2 | DMA2 1, 2, and 3, 4 while pin 17 has the signal too | SPI1. The speaker, while the person hears the signal |
| Sub-GHz with a CC1101 on the header | TIM2 | The same | SPI1, pins 2 to 7 of the header, and the comparator of RFID to listen |
| Pulses on the header | TIM1 on A7, LPTIM2 on A4 | | |
| Rows of pulses and of bits on the header | TIM2 | DMA2 1, 2 | Any pin that drives, or two of one port that are never the same |
| Samples of voltages on the header | TIM1 | DMA2 3 | ADC1 |
| SPI on the header | | | SPI1, with A7, A6, B3 and a select |
| Edges on the header | TIM17, for pins without a line | | Line 2 for B2, 14 for pin 17 and SWC, 7 for A7 and RX, 4 for A4, 0 and 1 for C1 and C0 |
| Voltages on the header | | | ADC1 and its reference |
| A clock on the header | | | TX, so the serial port there can only hear meanwhile |
| Serial ports of the header | | DMA1 5, 6 and 1, 7 | USART1 on TX and RX, LPUART1 on C1 and C0 |
| Transfers over SPI1 | | DMA2 6, 7 | |

- **DMA2 is the bench's, and DMA1 is for what works beside a radio.** Any channel can serve any part, so the numbers are our choice. Upstream makes the signal of an NFC card with DMA1 1 and 2, and moves the data of SPI2 over DMA2 6 and 7, so there the two buses take turns.
- **Each serial port has a channel for each direction,** because modules and a bridge to USB receive while they send. Upstream has one for what comes in, and the core writes what goes out.
- **Upstream also has a reader of pulses** on TIM2 with DMA1 4 and 5, which none of its own code uses. Ours would be on the bench, with the channels of Sub-GHz.
- **The pins of the header are lent one by one,** and not in a turn: see [who has a pin](#who-has-a-pin). So Sub-GHz notes the position that a GPS tells, and a pin that a person set to 3.3 V stays there while a radio works. Pin 17 is on the antenna of RFID, so it is on the bench.
- **Some of what the header can do takes the bench too,** and so waits for the radios: pulses on A7, SPI, edges on B2 and on SWC, and all of pin 17. A job that has the bench brings it to its pins, which it can do later than it asked for them. Edges on A7 and on RX have the same line, so there is one of the two at a time. The rest works beside any radio inside.
- **A job says beforehand what it needs,** in [`needs.rs`](../../crates/app/src/needs.rs). Each turn is a part there: whoever takes any of the bench has `Radio`, so NFC and edges on B2 refuse each other before either starts. The other pins of the header have none, because these are lent one by one.
- **The speaker is not on the bench,** because tones play whatever a radio does, and Sub-GHz lets the person hear a signal. No radio of ours needs its timer. Upstream hears the reader of an ISO 15693 card with it. Whoever has it makes the sound, and the tones of the interface are left out meanwhile. Its DMA brings it samples, or what Sub-GHz hears.

**How a turn works.** [`turns`](../../crates/turns/src/lib.rs) gives a part to one at a time, in the order in which they asked. `take` waits, and `try_take` says at once that somebody has it, so that a screen can say so.

- **A part always comes back at rest,** when a job ends and also when it is dropped halfway, because dropping the turn is what does it. The bench stops its DMA and puts its timers and SPI1 as after a reset. It also closes its interrupt lines, holds each select high, and low each pin that sends. So no driver finds what the one before it left.
- **What is behind the part is up to the driver.** A radio chip goes to sleep in the `Drop` of its driver, over a blocking transfer. Code after an `await` does not run when a job is dropped.
- **The start stops both radio chips before it does anything else with the board,** with [`radios::rest`](../../firmware/src/radios/mod.rs). A crash drops nothing. No wire leads from the reset of the processor to either chip, as far as upstream names them, so one that was sending could go on (**Assumed**). Upstream resets both at each start too, but only after most of its other drivers (**Read**). The stop goes over blocking SPI1, waits for nobody, and tells the log about a chip that does not answer. In the emulator it takes 52 µs.
- **Whoever needs two parts takes them in the order of `Shared`,** from the top. Otherwise two could wait for each other forever.
- **A turn on SPI2 or I2C1 is short,** what changed in a picture, which is 2.2 ms for all of it, a transfer or up to 32 blocks of the card, because the display and the light cannot wait. A card that reads can take up to 100 ms to find them, and has to stay selected meanwhile (**Assumed**, from what we know of the specification). The others last as long as the job.
- **The one long turn on SPI2 is a card that has to start again.** For 250 ms its 3.3 V are off, and the three wires, its select and its contact are low, or it would get power through them. The display stands still meanwhile, as upstream's does, but the keys and the time go on: the task of the display waits for the bus, and sends the newest picture when it has it. The driver of the card takes the supply and then SPI2, and makes plain outputs of the wires, so if it is dropped halfway both come back at rest.
- **A card that takes a read and then sends nothing holds SPI2 for up to 300 ms,** because it has to stay selected until we give up. A card that works sends its first block long before that.
- **Whoever needs the 3.3 V of the header keeps the supply for as long.** The card starts again without losing its power then, which is enough for most, and nothing that hangs on the header is turned off by it. A card that needs the power off to wake up cannot be woken then, and [`Power::needs_low_rail`](../../crates/ports/src/header.rs) says so before the person tries. What only draws from pin 9 loses its power for that quarter of a second, and nothing on the board can tell that it is there.
- **A dropped transfer on I2C1 ends where it is,** and so does one that takes longer than 50 ms. A chip that was in the middle of a byte then still holds the data line low until the clock moves. So `rest` in [`bus.rs`](../../firmware/src/bus.rs) looks at the line after each turn, and gives it up to nine clocks and a stop before anyone else has the bus (**Read** in the I²C specification, UM10204, 3.1.16). Nobody has seen a chip hold it: **Assumed** to be enough.
- **Nobody is told that somebody waits.** So nothing that works in the background all the time may have a turn. What does, such as a port that waits for a module, has pins of the header, and hears it there.
- **Eight can wait for the same part.** A ninth asks again and again until it has a place, and what is less urgent than the tasks stands still meanwhile.

## Pulses in and out

[`signals`](../../firmware/src/signals/mod.rs) hears and plays the pulses of infrared, RFID, iButton and the data pin of the Sub-GHz chip. It only moves numbers between registers and memory. What they mean is decided in [`edges`](../../crates/edges/src/lib.rs), on a computer too. [`run.py`](../../scripts/signals-test/run.py) tries all of it in the [emulator](emulator.md), with the display, the bus of the card and the keys at work.

- **In: TIM2 runs on without a stop, and DMA takes down when the pin rose and when it fell,** each in a ring of its own. A length is the difference of two times, so it is right whatever the core did meanwhile. Upstream has an interrupt for every edge, and the shortest pulse that it can hear depends on what else runs.
- **Out: each time that the timer goes around, DMA gives it the next time and the next level,** in two rings. Behind the last entry there is always one with the pin at rest. So a source that is late leaves a silence and hears that it was late, and nothing old is sent again.
- **Whoever listens too late hears `Lost`,** once, and then what follows. No pulse is ever made up of two.
- **The two rings are as large as the job says,** and it brings the memory for them: 512 entries for infrared, which are 4 KB, and 1,024 for RFID. A card that turns the phase needs one every 16 µs, so half a ring is 8 ms when we hear it. When we are that card, a place holds two entries. What a job can count on, and what the capture with DMA rests on, is in [Pulses in and out](signals.md).
- **A carrier is switched in whole waves,** so an edge can be off by half of one, 13 µs at 38 kHz. That does not add up over a signal. Upstream rounds in the same way.
- **The antenna is compared with 0.6 V.** Upstream's name for it in ST's library is `1_2VREFINT`, which is one half of the reference and not 1.2 V (**Read** in RM0434, on `INMSEL`).
- **What comes from the Sub-GHz chip goes through a filter of 16 µs in the timer,** as upstream has it, and then pulses under 30 µs are joined to the one before. Both ends of a pulse are late by the same, so its length is right.
- **A timer asks a key of 1-Wire, one slot at a time.** The core only pulls the wire. TIM1 then has DMA let go of it at one of its numbers, and take down the whole port at another. So a bit is read when it should be, whatever the core is at, and a slot begins late when a picture takes long, which no key minds: all of them are read and written in the emulator beside one of 60 ms. Upstream keeps every interrupt out for each slot instead.
- **A key of 1-Wire answers in its interrupt.** The reader looks 15 µs after it pulls the wire. In the emulator ours pulls within 7 µs, and also understands a reader that pulls for only 1 µs and waits only 1 µs between two bits. The emulator reads the flash without waiting, so a chip is slower (**Assumed**: a few microseconds).
- **At overdrive speed the key stays in that interrupt** until the reader is quiet for 15 ms, because the reader looks after 2 µs and an interrupt for each edge comes too late. Upstream does it at every speed. The keys, the tasks and all other drivers wait meanwhile, for 0.9 s at most, because our clock is wrong when nobody looks at it for 1 s. A DS1996 is read whole in 0.7 s. In the emulator the key pulls after 1.9 µs. What the key itself does between two bits takes up to 130 instructions, and it has 3 µs, which are 192 cycles, for that and for the wire. A few instructions more were too late there. The key can be code of [a part from the card](modules.md#what-crosses), which runs from RAM, so whether a chip is in time has to be seen on one (**Assumed**).
- **The contact has the 5 V of the header while it asks keys,** as upstream has them for reading and writing, because there are blanks that need them. [Its port](../../firmware/src/ports/contact.rs) asks for them, waits half a second at most, and goes on without them if they do not come, and says why. They go off when it is dropped or becomes a key itself, and stay on for a person who turned them on. Nobody else here turns them on.
- **The cycle counter goes on while the core sleeps** only because [`clock.rs`](../../firmware/src/clock.rs) leaves the debugger's clocks on in sleep. A key of 1-Wire measures with it. Whoever turns that off to save power has to give them another clock.

## Proving a 125 kHz card without changing it

A blank never says whether it took a write, so a copy is judged by reading the card back. Two other questions are asked in a way that changes nothing, and a third one puts back what it changed, so the screen says only what is true. The reads are in [`protocols/rfid`](../../protocols/rfid), and the pretend chips of [`crates/pretend`](../../crates/pretend) and of the emulator answer them from these same facts.

- **A locked T5577 keeps sending its number.** The password gates writing, not reading, unless the answer-on-request bit is also set (**Read** in the ATA5577C data sheet, DS70005357B, section 5). So hearing the number after a password proves nothing: the card said it before, too.
- **The direct read of block 0 is the proof.** It is six bits (`1 0` and the three address bits, with the password bit at zero). A chip with no password answers with that block alone, again and again; one with a password treats a command that carries none as wrong and goes back to sending its card (**Read**, sections 4.11.2 and 5). No write has so few bits, so the question can never change a card. Unlock sends it after each password and opens the card only when it is answered; a card that answers it before anything was tried already has no password. **Never** read with a password to prove anything: those thirty-eight bits are a write for a chip that has none (**Read**, table 5-1).
- **A new password is proven by opening the card with it.** Where the card had its number before the write, the number that comes back says nothing about the password. So block 0 is written with the new password as that of an open EM4100, the direct read is asked, and block 0 is put back with its password bit. Only a chip that took the password answers in between, and one with another password takes none of it (**Read**, table 5-1; not tried on a chip).
- **It goes on with that answer until it has no field.** So the field goes off for 5 ms after the question, and only then is its card read again. Without that, a card that was just unlocked says its first block, and looks as if it had lost its number. That 5 ms are enough is **Assumed**.
- **Nothing proves a locked T5577 from a card no write reaches.** Both stay silent to the direct read. So a copy that does not take says "locked, or not made for it", and claims a password only for the chip below.
- **An EM4305 says whether a write needs a login.** The read of word 4, its configuration word, comes back with an acknowledged preamble (`00001010`) and the word's parities, and the write-login bit says whether a word is taken only after a login (**Read** in the EM4205/4305 data sheet, version 6.0, "Word 4" and "Read Word Command"). A reply that passes the preamble and every parity is the chip's, not noise. Where it says a login is needed, the copy says the blank is locked.
- **The reply comes once, right after the question, in the chip's own encoding** (**Read**, "Commands"). The field is held on from the question into the listening so it is not missed, and a phase-coded card is read back in the weaker field that it needs, while the write itself always goes out at 125 kHz. How long a chip stays busy after a command before it answers is **Assumed** from the field-on times the data sheets give, not measured on a device.

## Interrupts

Each one is bound in the file of its driver, also when what it drives takes turns, such as the serial ports. Only the ones that more than one driver needs are in [`interrupts.rs`](../../firmware/src/interrupts.rs), because each can only be bound once: those of the bench, of SPI2 and of the lines that the keys are on.

| Urgency | Who |
| --- | --- |
| 4 | TIM1, TIM2, TIM17, line 2 (the NFC chip, or B2) and lines 10 to 15 (the iButton, and four keys) |
| 6 | [The device as a card](jobs.md#the-shape-of-a-port), in the interrupt of TSC |
| 8 | Everything else |
| 12 | What fills the ring of a row of pulses on the header, for up to 0.1 ms |
| 14 | What notices that a task hangs, so that it can stop one |
| 15 | The tasks |

- **A radio that has microseconds runs its code in the interrupt itself.** It borrows that right with the part, and the code is gone when the job ends. What came before the code was there never runs it. Everybody else wakes a task, which can be 2 ms late while a frame is drawn.
- **The lines of the header share one handler,** `Told` of [`edges.rs`](../../firmware/src/header/edges.rs), which runs the code that a job left for a line. Embassy's own can only be used by a driver that knows its pin when it is compiled, and a script does not. One line at a time can be the urgent one, which it looks at before all others: a chip on 1-Wire that we pretend to be. In the emulator that pulls within 5 µs on A4 and on pin 17, and after 1.4 µs at overdrive speed. No other pin was tried there, and none on a device.
- **A key that we pretend to be answers in the interrupt.** Its presence takes about 150 µs there, once for each reset of the reader. Everything else that is as urgent is on the bench too, so no other radio waits for it. A serial port may, and its DMA goes on meanwhile.
- **A line belongs to a number, whatever the port.** The keys have 3, 6 and 10 to 13. So A6, B3, C3, TX and the contact that says whether there is an SD card can have no interrupt, and somebody has to look at them. Upstream stops with an error when it is asked for one of these. For the same reason none of these can be a chip on 1-Wire, and an app hears that it is not possible. A7 and RX share line 7, B2 and the NFC chip line 2, and SWC and the iButton line 14.

## The header

[`firmware/src/header`](../../firmware/src/header/mod.rs) drives any pin that it is told while it runs, for a script, an agent or the GPIO app, and lends one by its type to a driver that is written for that one, such as infrared.

### Who has a pin

[`owner.rs`](../../firmware/src/header/owner.rs) has a table of it. The rules are in [`Lending`](../../crates/header/src/lending.rs), which a computer tests.

- **A job asks for all that it needs at once,** with its name, and hears at once that it gets it, or who has it. It never waits for somebody who does not let go. It asks for a pin, and also for a line, a timer or the converter, so two jobs never have the same.
- **When the person says so, it takes over.** The one before it hears that, and drops what it has. The next one has the pins when the last of them is back, also when a driver outlives the loan that it came from.
- **What only waits goes last.** A serial port that listens for a module lets go of its pins for anybody, and takes them again after. Once a module is there, that is somebody too, and has to be taken over.
- **A job that needs the 5 V says so.** Its loan begins when they are there. When too much is drawn, or the battery is low, it is over with that reason, and a pin of somebody who needs none stays as it is.
- **The table has no task,** because the ports that a screen uses may not wait. [`ports/pins.rs`](../../firmware/src/ports/pins.rs) does what it was told once the pins are there. Beside the job runs `keep`, which lets go when somebody takes over, whatever the job is doing.
- **A pin keeps its level in the deep sleep,** so a loan that only holds one does not keep the chip awake. Pulses, the converter, a clock and the times of edges do.
- **A wire that never rests cannot hold up the device.** After 8,000 edges its line closes until somebody looks again. A screen looks ten times a second, so it counts a wave of up to 40 kHz.
- **A pin stays an input while its voltage is measured,** because a level and a voltage are read side by side. Upstream makes it analog first. The converter connects itself to the pin that it measures, so the values should be the same (**Assumed**).

### What it does

- **What is let go of is analog and has no pull,** as upstream leaves it, also when a job is dropped in the middle of a pulse or a byte. Embassy leaves the pull.
- **A chip on I2C that was cut off in the middle of a byte** holds the data line low. The next one who takes the bus gives it up to nine clocks first, and says which wire is low when that does not help.
- **The 5 V on pin 1** come from the cable when there is one, and else out of the battery, for as long as somebody wants them. The person switches them on and off, and they stay on when the screen of that is left and when the device is locked, with a mark. An app, a module or a job has a share, which ends with it, so a script that crashes cannot leave them on. The charger turns them off by itself when too much is drawn. We see that within half a second, say why, end every loan that needs them, and wait until somebody asks again: the shares from before count for nothing. When a cable leaves they are gone for up to half a second, until the battery gives them, and a screen hears that they are on their way and not that they failed. As in upstream, a load may take 2.15 A for the first 30 ms, and 1.4 A after that.
- **The 3.3 V on pin 9 have no such guard.** They are the same as those of the SD card, and nothing on the board says that too much is drawn. The card is the first to fail then. Upstream does not know it either.
- **SWC and SIO are only for a person who asked for them,** in upstream's debug mode or something like it, and it is up to the screen or the command to see to that. Whoever has them gives them back as a reset leaves them, so a probe should be able to connect again (**Assumed**).
- **Pulses are as fast as the timers go:** 32 MHz, one tick high and one low. The fewer ticks a period has, the fewer steps its duty has, and at 32 MHz only half is left.
- **A clock on TX** stops in the deep sleep, and so do the pulses and the serial ports with the clocks that they have here (**Read** in RM0434). So the chip may not sleep that deep while a job has one.
- **Sound comes out of A6 too,** as it is the other pin of the speaker's timer, TIM16 (**Read** in ST's data of the chip). Whoever has the pin hears there what the speaker plays, and between two sounds it is low. A7 and A4 have other timers, so they have waves and no sound.
- **A debug probe for another device** needs two pins of ours that it can read and write within a microsecond, and nothing else. `Loose` gives that, on any two pins.
- **A reader of doors has no pull from us** on D0 and D1, as in upstream. Many readers hold their wires at 5 V, and a pin with its pull on may not see more than its supply (**Read** in DS11929). That A4 and A7 bear 5 V without one is **Assumed**. A reader that only pulls its wires low needs a resistor on each. [`door.rs`](../../firmware/src/header/door.rs) goes by the time of each fall, which the interrupt takes. So bits that were lost, or two readers at once, are told from a code by their times. Two readers half a beat apart are not, unless no code has as many bits. The job hears which of these it was, once for a contact that says the same again and again. Fewer than four bits are a wire that somebody touched, and only the log has them.

### An app on the pins

[`app_wires`](../../firmware/src/ports/app_wires.rs) does for an app from the card what the [guard](sandbox.md#what-an-app-may-do) lets through.

- **All that the app has is in one place,** which is empty again when the app closes, also in the middle of a transfer. Each pin rests then, and the 5 V are off unless somebody else wants them.
- **Whoever needs a pin more gets it,** also while the app waits for that very transfer. The app hears that it lost the whole part, such as all its pins or its SPI, because half of a board is of no use to it.
- **The lock ends what a key began,** but for the 5 V, and a transfer that was on its way ends with it. What the app listens to stays open, and is not told.
- **Nobody waits for longer than 1 ms because of an app,** as far as counted instructions say: 0.9 ms with one that does nothing but shift bits by hand. That gives the others a turn every 0.25 ms, so one half of its clock can be longer than the rest.
- **A row of bits is written as fast as lamps need it,** a word of the timer and one of the pin for each half of a bit. Filling the ring is the work of an interrupt, with a loop that does nothing else: made one by one, the entries took three times as long as the lamps do. With the shortest bits that are let through, of 1 µs, that is up to half of the time of the core (**Assumed**, from the instructions). A row that repeats a few pulses is written out first, because to begin anew costs the most.
- **When a row comes too late, the pin stays at rest and the app hears that it is broken.** Old pulses never go out again.
- **One request takes 3 s at most:** that is the longest row of bits by hand, and a longer one is refused. A chip on I2C may hold the clock for 0.1 s on top of its bytes, and whoever has to let go of a pin gets half a second.

### Who has a serial port

A module, the log, a GPS and a tool may all want the same one. [Who has a pin](#who-has-a-pin) says it, and [`modules.rs`](../../firmware/src/header/modules.rs) does the rest:

1. **A job that asks for it gets it** from a port that waits, and from the log, which both stop at once. While a module is connected, the job hears that, and takes over if the person agrees. The module then hears nobody any more, and calls again when the job is over.
2. **A GPS works beside what the person does.** A module and the log let go of the port for it, and it lets go for any job that asks, with its power on.
3. **Else a module may have it,** on the port that the person chose. Until one calls, the port is off and only a falling edge of its input wakes the chip.
4. **The log goes out on the same port meanwhile,** if the person wants it there, and is quiet while a module is connected. Upstream writes both at once, and they disturb each other. Its log is on from the start, and so is ours, at 230,400 baud on TX: both firmwares keep the choice in the same place, where 0 means that port, so nobody can tell a person who chose it from one who never chose.

**What lost its pins comes back by itself,** also a job that somebody took them from, and one that has I2C on C1 and C0. It asks every 200 ms. The job hears once who took them. Until they are back it hears nothing, and what it wants to send waits. A pin that a person controls does not come back by itself, because nobody should drive one unasked. A talk over I2C that was cut off has no answer, because nobody knows how much of it the chip took.

**These ports have no task, so they let go when their job asks them for something.** Whoever runs a job has to go on asking, or end it, or the next one waits for the pins.

**A module says no name.** What a screen can know is that one is there, since when and at what speed, and why the last one left. One that asked for the 5 V leaves when they fail.

**RS-485 has one pair of wires for both ways,** so pin 4 says to the transceiver who talks. It turns before the first bit, and back when the last stop bit has left the chip and not only the memory. RTS and DTR are two pins that the person chooses, and a line that is raised is low, as on any adapter. Nobody drives them before a job says how they are, because a board can start again by it.

**LPUART has no half stop bits** (**Read** in RM0434). A job that asks it for half a one gets one, and for one and a half gets two, because a longer rest is right for whoever expects a shorter one.

A module that asks for a remote session is told no, because nobody joins it to the [link](agents.md) yet.

### A damaged byte

The port tells a byte with a wrong parity, stop bit or noise as `Wrong`, in the place where the byte is missing, and goes on. It needs `DDRE` off for that, as it is after a reset. The chip then sets the flag of the error and asks DMA for nothing, so the byte is never handed over and the next good one is (**Read** in RM0434, `USART_CR3` and `LPUART_CR3`). With `DDRE` on, DMA would stop until the flag is cleared, and then hand over the damaged byte like a good one.

**The place is where the ring is when the interrupt runs.** On a line so fast that another byte is there by then, that one comes before the `Wrong`. At 230,400 baud a byte takes 43 µs, and the interrupt may be 20 µs late. At 4 Mbaud a byte takes 2.5 µs.

### What to look at first on a device

- **Whether a single byte is heard at once.** Our port asks for an interrupt for the first byte and lets DMA take it. That both happen is **Assumed**, here and in a [patch of the emulator](emulator.md#what-our-patches-assume). If only DMA hears of it, a lone byte comes when the line goes quiet, one byte later, and a stream of them after half the ring. Nothing is lost.
- **What a damaged byte does.** Send three with a wrong parity in the second: the first, a `Wrong` and the third have to come. If the chip hands the damaged one over after all, it is heard right before its `Wrong`, and nothing else changes.
- **A key that we pretend to be,** with a real reader. The answer to a bit has to start within a few microseconds, and at overdrive speed within one or two. The emulator does not measure that.
- **A GPS while a radio works,** and then a job that takes its port. Its sentences have to come whole, and it has to know where it is right after, because its power stayed on.
- **An expansion module that loses its port to a job.** It has to call again by itself once the job is over. The one in the emulator does what upstream's protocol says, and no more.
- **5 V with too much on them,** and a cable that goes in and out meanwhile. The emulator's charger knows no fault.
- **A pin that is measured while it is an input,** against the same pin when it is analog.
- **The converter,** against a meter. Its noise with the converter of the core voltage running is unknown, as is whether the trim of the reference is read from the right place.
- **A reader of doors,** of each kind: whether its bits keep their time as closely as we expect (a gap that is 1.75 times the shortest one is a lost bit, when the others are all within a quarter of it), and whether 3.3 V or 5 V are on its wires.

## On the internal I2C

- **Speed:** 400 kHz, and 100 kHz for boards up to version 10.
- **LP5562, the lights.** It may not say that it heard its own reset, so an error there means nothing (**Assumed**). It needs 488 µs after it is turned on. The amber in [`light.rs`](../../crates/parts/src/light.rs) is **Assumed** until someone sees it.
  - Each color has an engine that runs a small program, so a light breathes and fades without the processor: [`engine.rs`](../../crates/parts/src/engine.rs). A program can only be written while its engine is held, and a color whose engine does not run is dark. So a new pattern begins after a gap of about 2 ms.
  - Its clock is only right to 7 % (**Read** in its data sheet), the same one for all three. So a light that lasts drifts from the picture, and nothing may need the two together for long.
  - The display is the fourth channel. It has no engine left, so the processor takes its steps, one each 10 ms, and only while it changes.
- **BQ25896, the charger.** Its watchdog puts every register back unless it is turned off. Reading its faults clears them, so only `power.rs` reads them, and the log has each one.
- **BQ27220, the gauge.** It stays on with the device off and remembers the battery. We teach it only when what it has is not what we would write, and it takes all the values or none. Its datasheet is wrong about how to write to it, so [`gauge.rs`](../../firmware/src/gauge.rs) keeps upstream's order and waits. A gauge that does not know the battery says any number, so then we show none.
- **When the battery is empty.** The gauge says so with `SYSDWN` once the battery is at 3.15 V or less for two seconds, and takes it back at 3.25 V. These are its values from the factory (**Read** in its [technical reference](https://www.ti.com/lit/ug/sluubd4a/sluubd4a.pdf), SLUUBD4A), and neither upstream nor we write others. Under load a cell shows less than it has, and a lithium cell ages for good below about 3.0 V (**Assumed**, because the maker of the battery gives no sheet). So the 90 seconds that a person has begin before that, and at their end the device turns itself off.

## The cable

The Flipper is one thing at a time to a computer: one or two serial ports, a keyboard with a mouse, a security key, a disk, a reader with a smart card in it, a device that only an app knows, or nothing. The roles are in [`oxiflipper-usb`](../../crates/usb/src/lib.rs), which builds on a computer, and [`usb.rs`](../../firmware/src/usb.rs) gives them the chip. All of it ran in the emulator, and none of it on a device.

- **A computer reads of us what it reads of Momentum,** byte for byte, because programs find the Flipper by it. qFlipper looks for 0483:5740 and the maker `Flipper Devices Inc.`, and takes the port with the same serial number (**Read** in its source). Its udev rules for Linux want the same numbers and maker. Upstream's scripts look for `flip_` in the serial number (**Read**). That lab.flipper.net asks the browser for those two numbers is **Assumed**. Two roles are different on purpose. The keyboard says that it can wake the computer, and its map has the keys from F13 to F24. The card reader says that it gives 5 V, where upstream's says that it gives none, has no serial number, where upstream's names one that cannot be read, and tells the computer about a card that goes in or out on an endpoint that upstream's does not have.
- **One task has the wires, and everybody else has a name.** [`platform/cable.rs`](../../firmware/src/platform/cable.rs) plays one role at a time, and [`Users`](../../crates/usb/src/users.rs) says which, for whom, and whether the computer sees it. The command line is the usual role. A job that needs another one claims the cable, and when the job ends, or is dropped, the command line comes back by itself. There is no command line yet, so the firmware keeps the cable closed, and a computer sees nothing.
- **What the person opens always gets the cable,** and a program gets it only when nobody uses it. The newest claim counts and nobody waits in a line, so a job that lost the cable knows it at once. A role that is recalled has 1 s to let go of what it holds. The command line needs 350 ms at most: a program that is on it hears that it has to go and has 250 ms for its goodbye, a starting point, and what it wrote still arrives.
- **While the device is locked the command line can be closed,** and then a computer sees nothing. A job that the person had started goes on, but one that keeps the command line on its first port, such as the bridge to a UART, has to close that port by itself.
- **The memory of a role comes from the arena,** and goes back with the role: 2 to 5 KB, by its buffers, and 6 KB for a disk that is a file, with 4 KB of them its buffer. When there is none, the owner tries again every second.
- **The role of a key to log in only moves packets,** and [the job](../../areas/login/src/job.rs) that asks the person answers them through a [port](../../firmware/src/ports/key_cable.rs), so the computer has its answers while somebody thinks. What a computer said is forgotten when it goes, and the role leaves at once when the job does. The state of the packets has room for the longest message, 7.7 KB, and is in the arena for as long as the job runs.
- **An answer to log in is sent when the computer took it,** which only the register of the endpoint says. The other roles send an empty packet to find out, and here every program would get that one. When no program listens, Linux asks for nothing, so after 500 ms the rest of that answer is dropped. The chip still has one packet of it, and the next program sees that one on a channel that is not its own, which it has to ignore anyway. That Windows and macOS do the same is **Assumed**.
- **Between two roles a computer sees nothing for 500 ms,** or it can take the second for the first (**Read** in upstream).
- **A cable that is out looks like a computer that sleeps:** the bus is silent. So the roles treat both the same, and the serial port goes on where it was when a computer wakes up. Only the charger knows the difference. [`plug.rs`](../../firmware/src/platform/plug.rs) has it asked every 2 s, and at once when the bus falls silent, so a cable that comes back is known as another one, and may lead to another computer. One that is swapped faster than the charger is asked, while the bus is silent anyway, passes for the same.
- **The registers of the cable are driven by our own code,** and every role is a table of descriptors and endpoints over the same small device. Embassy's device is made for one role from the start on, and each role that is built with it is a copy of its code.
- **A disk is a file of the card that nobody else can have meanwhile,** which [the card](jobs.md#the-card) sees to. [`image.rs`](../../crates/usb/src/image.rs) says when it is over. Nothing the computer was told that it wrote is only in memory, so a cable or a card that comes out loses only what was on its way. When the person presses Back or opens something else at the cable, the disk goes away once the computer was quiet for 100 ms, a starting point, and after 1 s at the latest. A computer that sleeps keeps its disk, but one whose cable came out does not get it back, because the next computer may be another one.
- **A card in the reader is a program with time.** The reader is a role, and the program is the job that has the port, so the two run apart. While the program thinks, the reader asks the computer for more time once a second, a starting point, and the computer can stop it. The port takes short commands, of up to 261 bytes, because of what the rooms for more would always keep of the memory.
- **An app is at the cable behind a desk.** [`crates/app-cable`](../../crates/app-cable/src/lib.rs) says what it may do, and [`ports/app_cable.rs`](../../firmware/src/ports/app_cable.rs) claims the cable for it. It asks and is told, and never waits. What goes either way waits at the [`Desk`](../../crates/usb/src/desk.rs), 2 KB for all of its channels, and when that is full the side that brings more has to wait. With one serial port the console stays on the first of two, and the app has the second and hears nothing of the first. A device of the app's own has at most 8 interfaces, 14 endpoints and 512 bytes of configuration, and a request that the app does not answer within a second is refused. [`run.py`](../../scripts/app-cable-test/run.py) tests it in the emulator. Desk and role take 4 to 7 KB.
- **The block needs its 48 MHz,** so there can be no deep sleep while a computer sees a role (**Read** in upstream). A role holds `sleep::stay_awake` for as long as it is there. Without a cable there is no role, not even the command line.
- **A computer that resets the bus and then never asks what is there** gets the device anew after 2.5 s, as upstream does.

## The keyboard

A script and a remote type on the same keyboard, by the cable or by Bluetooth. [`oxiflipper-typist`](../../crates/typist/src/lib.rs) decides who has it and builds on a computer, and [`ports/keyboard.rs`](../../firmware/src/ports/keyboard.rs) gets the cable and the radio for it from their owners.

- **There is one keyboard at a time.** A script comes first. A remote that is open meanwhile says that its way is in use, and goes on by itself after the script. Only the person's own script takes the keyboard from a remote that is in use.
- **No key stays down.** A computer that comes, or comes back, first hears that nothing is pressed, because it may have missed that before. A job that ends lets go, however it ended, and so does a keyboard that has to leave the cable. By Bluetooth a keyboard that is taken away just leaves, and a computer lets go of the keys of one that left (**Assumed**, for all systems).
- **A script goes on when its report is on its way.** At the cable that is when the computer took the one before it, and by Bluetooth when the second core has it. Nothing waits in a line, so a script knows where it was when the computer went away. One or two of the last reports can still be lost then, because no computer says what it read.
- **A script never goes on by itself after somebody else had its way,** because the rest of its text would land anywhere. A remote does, half a second after the way is free.
- **A remote that leaves the way open takes the cable** when a computer is there that no program talks to, and Bluetooth if not. While nobody is there by Bluetooth, it looks every half a second whether a computer came to the cable.

**[`run.py`](../../scripts/keyboard-test/run.py) tests it** in the [emulator](emulator.md), with a computer that the script plays on both ways.

### The adapter from serial to USB

[`ports/bridge.rs`](../../firmware/src/ports/bridge.rs) is a role of the cable and has a loan of the pins, and [`oxiflipper-bridge`](../../crates/bridge/src/lib.rs) moves the bytes between the two. [`run.py`](../../scripts/bridge-test/run.py) plays both of its ends in the emulator.

- **It has both or neither.** A job that asks hears who has the one that is missing. When somebody takes one of them, the adapter gives the other back too, and tries every 200 ms to have both again.
- **Without a cable its pins rest,** as those of an adapter without power. The 5 V of the header are the person's, so the adapter goes on when a short circuit takes them away.
- **What the computer said before another speed goes out at the old one.** The computer keeps what the pins are too slow for, so in that direction bytes are only lost when the adapter ends.
- **What the computer does not take is lost and counted:** after 1 s for the first packet, and then at once until it takes one again. Upstream waits 100 ms and tells nobody. The last two packets wait in the chip and count as taken.
- **460,800 baud is the fastest of the usual speeds that has to hold beside the slowest picture,** which keeps the tasks waiting for 20 ms. The ring for what comes in has 1,024 bytes, and at 512,000 baud it is full by then. In the emulator nothing was lost up to 460,800, but its port does not get to its full speed there. While no picture is drawn, more is possible.
- **A program that has the port open and leaves RTS and DTR low** is only seen once it says or takes something, because nothing else tells of it.

On a device, look first at whether `esptool` starts the loader of an ESP board through RTS and DTR, and then writes to it at 460,800 baud.

## The NFC chip

The ST25R3916 has a driver that builds on a computer, [`oxiflipper-st25r3916`](../../crates/st25r3916/src/lib.rs). It asks the board for the SPI, the interrupt line with the moment of its rise, and both lines as plain wires. **Read** in its data sheet, DS12484 revision 8, unless it says otherwise:

- **It can be a card of ISO14443 type A and of FeliCa.** It is one of ISO15693 only as an antenna on two wires, with the coding on us. It cannot be one of type B.
- **As a card, it keeps the parity to itself.** It only says that one was not the odd one. A MIFARE Classic reader encrypts the parity, so the card cannot check it, and Momentum does not either.
- **It keeps the 86 µs of type A by itself,** when the answer is in its FIFO by then. A stop command in between makes it forget the moment. An answer with a parity of its own goes over the wires, and there the moment is on us, counted from the interrupt at the end of the question. How long after the true end that interrupt comes is written nowhere, and has to be measured on a device.
- **The first bytes of an answer are enough for the command to send.** The chip takes a byte when its turn on the air comes, 85 µs each, and the SPI brings one in 1 µs. So a long answer is as much in time as a short one. ST's library fills the FIFO while the chip sends too (**Read** there).
- **The lines are plain wires for an ISO 15693 card.** TIM2 takes the time of each pause of the reader, on the interrupt line, and DMA puts it into a ring. Two pauses can be 19 µs apart, so an interrupt that collected them would lose some while the core is busy, and with them the question. For an answer the same timer goes around once for each edge, and DMA gives it the next length and turns the data line. The timer starts after a reset in both cases, or the first edge comes at once.
- **Embassy's transfers are too slow for a card.** They spend more on starting one than its bytes take on the wire, and there are six between a question and its answer. So [`spi.rs`](../../firmware/src/radios/spi.rs) moves the bytes through the registers, one after the other without a gap.
- **After power, and after each command that puts its registers back,** it wants the bytes `FC 04 10`, or it turns itself off for being hot before it is.

How long the firmware takes was measured in the [emulator](emulator.md) with [`run.py`](../../scripts/nfc-test/run.py), which counts 16 ns for each instruction and 1 µs for each byte of the SPI. A chip needs more than one beat for some instructions and waits for its flash, so on a device it is slower (**Assumed**). An answer of type A that misses its moment goes out 9.4 µs later, at the next one, which readers take when they wait as long as the standard lets them.

| Card | From the end of the question to the command to send | The longest that everything less urgent waits |
| --- | --- | --- |
| NTAG215 | 67 µs at most, of 86 | 110 µs |
| ISO 14443-4, a Type 4 Tag | 77 µs at most, of 86 | 110 µs |
| Ultralight C, while the reader proves its key | 2.0 ms | 2.1 ms |
| FeliCa Lite-S | It waits for its moment, 302 µs or more after the question | 163 µs |
| SLIX2 | The first edge is where it belongs, 318 µs after the question | 355 µs |

An app that is one of these hears of its reader, and that comes out of the same time: up to 85 µs for the NTAG215, measured with [apps from their packages](../../scripts/app-nfc-test/run.py), of the 86 that there are. The firmware finds the answer in one pass over all that are ready, so [`Prepared`](../../protocols/nfc/src/prepared.rs) keeps few that go out once and is built for speed. What is added there has to come after the answer.

Those are the driver and a card that are built into one program. In a [part](modules.md) an NTAG215 takes 68 µs at most, and [`nfc.py`](../../scripts/radios-test/nfc.py) fails above 78. The firmware is built for size, and only the two crates of a part that decide on such an answer are not. So the time is won by what is left out, and whoever changes something on this way has to keep that:

- **Only what the answer needs is between it and the question.** The area also writes down what was said, and does that in [`Card::answered`](../../protocols/nfc/src/radio.rs), when the answer is on its way.
- **About 22 of the 68 µs are bytes on the SPI,** 22 of them: seven for what happened and how much there is to read, five for a question of four, one to empty the FIFO, three for the length, five for the first four bytes, and the command to send. A quicker core does not make that shorter.
- **A copy of a length that is not known when it is built is slow.** The one of 16 bytes took 141 instructions, more than 2 µs. What goes from the interrupt to the card is small for that reason, and an answer to READ goes into its frame with [`Frame::put`](../../protocols/nfc/src/frame.rs).
- **Whatever a task does with the interrupts off is on top of it.** A copy of the whole log of the area, four times a second, once made an answer 20 µs later. So [`copied`](../../areas/nfc/src/job/act.rs) takes it over in pieces.

On a device three things can still make it late, and none of them is known (**Assumed**): how long after the end of a question the interrupt comes, for which the emulator adds nothing in these numbers, how long the core waits for its flash, and whether the chip needs some time before its moment.

## The Sub-GHz chip

The one inside and the one of a module on the header are both a CC1101, and [`cc1101`](../../crates/cc1101/src/lib.rs) drives either. It knows no pin of ours, so this is what whoever joins them has to get right. It was **Read** in TI's data sheet (SWRS061I) and its errata (SWRZ020E), unless it says otherwise.

- **SPI1 at 4 MHz, in mode 0.** The chip takes 6.5 MHz when bytes follow each other without a pause, and 8 MHz, which upstream uses, only for one byte at a time. SPI1 gets 64 MHz and halves it, so 4 is the next.
- **The data line of the bus says when the chip is ready,** while it is selected and before the first bit. So that pin is also read as a pin. The line of the header needs a pull-up, or a missing module looks like one that is ready.
- **One job has both chips, on one SPI1.** Clock and data go out on both sets of pins, and only the chip that is selected listens. Of the two lines that come in, only the one of that chip leads into SPI1 while it is talked to, because two at once would be mixed (**Assumed**, and the emulator does not know).
- **The chip and the processor both can drive the data pin** (GDO0). The processor's pin is an output only from when `Radio::send` returns until just before the chip is told anything else. Until then it is an input with a pull to low, because with OOK a pin that nobody holds could go out as a signal (**Assumed**). [`Quiet` and `Sender`](../../firmware/src/signals/subghz.rs) are the two, and [`Half`](../../firmware/src/ports/radio/half.rs) has them in that order.
- **The data pin of a module, B2, belongs to no timer.** What comes in goes through the first comparator, which has that pin as its input 1, and from there to TIM2, as with RFID. What goes out is written to the port by DMA at the times of TIM2. So a module has the microsecond of the chip inside and no interrupt for each edge. That B2 is an input of that comparator is **Read** in ST's data sheet, and its number in ST's own header. That it follows a signal of 3.3 V as fast as one of the antenna is **Assumed**.
- **A module can be missing, be something else, or go away halfway,** and [`outside.rs`](../../firmware/src/radios/outside.rs) says which. Nobody pulls the data line of the bus low when it is missing. Something else does not keep what it is told. One that went away, or lost its power for a moment, has forgotten it at the next look. It is looked for with the 5 V on, and it may live on the 3.3 V, so the 5 V are only to blame when nobody answers. That one answers within 50 ms of its power is **Assumed**. While the area is open it is asked for again, a few times a second at most, so one that is plugged in later is found.
- **Three filters lead to the antenna inside,** and the pin of a switch and the chip's own GDO2 choose one. On a module GDO2 is high to listen and low to send, and `PC3` turns on the amplifier of an E07 (**Read** in upstream).
- **The chip knows levels and no dBm.** What each level gives at each frequency is a table of TI's design note DN013 (SWRA151A), which agrees with the one of the data sheet, and [`power`](../../crates/cc1101/src/power.rs) has it. So a band that allows less than the preset wants gets less. It is typical, and measured at the chip: what an antenna makes of it is known to nobody here. The amplifier of an E07 counts as 11 dB, because its maker promises up to 21 dBm and the chip gives 10 (**Assumed**, also that it adds no more to a weaker signal). So in the usual bands of 12 dBm such a module sends with about an eighth of what it could, unless the person ignores the region.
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

**Twenty registers that are kept with the date** hold what upstream keeps there, in its layout: [`kept.rs`](../../crates/services/src/kept.rs) reads the hand, the hours, silence, the log and the light sleep, and [`Mode`](../../crates/rescue/src/boot.rs) writes how to start. So the person finds these settings in either firmware. Upstream uses the first eight. The seventeenth counts the starts of [a new firmware](update.md#a-cut-at-any-moment), and the eighteenth says that [an erase of the card](../../crates/whole/src/wiped.rs) did not get to its end. We never leave a value in the register where upstream keeps the address of its last message, because it would show whatever is there.

**Three of upstream's flags in there mean nothing to us,** and stay as they are for the day the person goes back. *Lock* locks the next start, and here the person's setting for that decides, so a restart is no way around the code. *Format internal* erases a folder that we do not have. *C2 update* says that the installation of a radio stack goes on after the restart, and we never install one.

**What went wrong** is in memory that no start clears. A panic, a fault, an interrupt that nobody handles, a stack that ran over and a task that hangs all end in [`crash.rs`](../../firmware/src/crash.rs), which writes the reason, the registers and who called whom, and restarts. The next start says in the log where it was, and the last 2 KB up to the crash are still there, and gives it its date. [`home.rs`](../../firmware/src/platform/home.rs) writes it to the log and to `oxiflipper/crashes` on the card, tells the person once, and only then is it gone from memory. So `cargo crash PROGRAMS REPORT` says the functions and the lines.

- **It keeps addresses, and no names.** As soon as anything reads the `PanicInfo`, every check of an index, every `unwrap` and every `async fn` brings the path of its file, a line and what it would say. That took 37 KB of the flash, for texts that hardly anybody reads. So the panic handler ignores it, and the place of a panic is the first caller on the stack that is not in a function marked as cold. Those are the ones that only say that something is wrong, and [`memory.x`](../../firmware/memory.x) puts them side by side. When a function has several, the compiler can make one call of them. Then `cargo crash` says the function and that it is one of several lines, and the callers after it help. `cargo budget` counts the places in the source that are left, and fails when they come back.
- **In a [part](modules.md) or a [piece](pieces.md) from the card the address counts from its start,** and its name is behind it, because the arena gives it another place each time. An app says the same of itself, in the log.
- **Each build has a number,** which the linker makes of all that is in it. The report has it beside the version, and `cargo crash` refuses a program with another one. `cargo bundle` leaves the programs of a package beside it, in a folder that ends in `-programs`, and the CI job keeps both. Without that folder the report of a device leads nowhere.
- **It has a stack of its own,** because the other one may be what broke: [the end of the arena](modules.md#memory), after it turned off the memory protection and DMA.
- **1 KB below the stack may not be touched, nor the first megabyte,** where a null pointer goes. A call that takes more than 1 KB at once can jump over it.
- **[The stack of the card](overview.md#decisions) is the first thing in the memory.** Nothing is below it, so a call that goes too deep there gets a fault from the chip itself, and needs none of the eight regions, which are all in use. That the chip does so for a write below its RAM is **Read** in its memory map (RM0434), where that is reserved. In the emulator it does, and the record says that the stack ran over.
- **A hang is noticed twice.** The clock of the tasks looks whether they took a turn in the last four seconds, and the record says where it hangs. If that interrupt does not come either, the chip's own watchdog restarts it after eight, and the record says no more than that.
- **An app that never waits is not a hang.** It runs below the tasks, and they go on.
- **Without a card the record waits for one,** also over more restarts. Turning the device off loses it, and a crash after it takes its place.
- **A loss of power is not told.** After it the chip starts as after being turned off, and nothing on the device knows which of the two it was.
- **With a probe attached the chip stops instead,** so that somebody can look, and the watchdog stands still.
- **The four comparators of the core are left to the probe,** which finds who writes to an address with them, at any size and with nothing built in. A debugger expects them all to be its own, so a program that set one would lose it or break a breakpoint. Without a probe, the memory protection stops what this chip can stop by itself. Upstream has functions for them that nothing calls.

## Secrets

**The chip keeps AES keys that nobody can read,** in numbered slots. The second core loads one into AES1 when asked. Slots 1 to 10 come from the factory. Slot 11 is this device's own, and what upstream closes with it opens on no other Flipper. A slot is written once in the life of the device, so an empty one is filled only when the person said yes. Nothing here fills it yet. With an empty one the login key opens no file and makes none, and leaves the card as it is, so it is not in the menu until something does.

**What upstream closed with them has each four bytes the other way round** from what the AES standard says, because it hands the chip numbers as they lie in memory (**Read** in `furi_hal_crypto.c`). The driver keeps the order of the standard, and who reads such a file turns the bytes. If this is wrong, no security key of upstream opens here, so it is the first thing to try on a device that has one.

**A signature with P-256 is made in software.** The security key needs two things of the curve: the public key of a private one, and a signature. The arithmetic is that of P256-Cortex-M4, and [`curve`](../../firmware/src/curve/mod.rs) joins it.

| Way | Flash | Time at 64 MHz | Same time for every key |
| --- | --- | --- | --- |
| [P256-Cortex-M4](https://github.com/Emill/P256-Cortex-M4), assembly, MIT | 7 KB | about 5 ms | Yes, by design. Its count of instructions was the same for all keys tried |
| `p256` of RustCrypto, Apache 2.0 or MIT | 31 KB | about 200 ms | Yes, by design, and the same count too |
| The accelerator of the chip (PKA) | Almost none | About 82 ms on average, with the CPU free | No |

The times of the first two are instructions counted in an emulator, at one cycle each, so a device needs longer (**Assumed**). The authors of the first measured 5.9 ms for a signature on another Cortex-M4 at 64 MHz (**Read** in its README). Those of the accelerator are **Read** in RM0434, tables 152 and 153. It says there that they depend on how many ones the secret number has, and a computer that measures many signatures learns from that. The second core uses the accelerator too, for pairing, so it would have to be asked for with a semaphore.

- **The work gives way about 35 times in a signature,** so the display and the keys go on meanwhile. The longest piece of the curve is an inversion, with less than 1 ms. What the security key hashes for a signature is longer, 3.5 ms in one piece, and one answer has several of these.
- **The numbers of the chip can run out for a moment.** Then a site gets no key, and never one that is made of zeros.

## Traps

- **The display and the SD card share SPI2,** at different speeds. Whoever has the turn sets its own, and both selects are high in between. A driver builds its `Spi` before its select goes low and keeps it until the select is high again. A new one for each transfer would reset SPI2 and let the wires float with the card listening, and it could take that for a clock.
- **The contact of the card is never driven high.** With a card in the slot it is tied to ground, so it is an open drain while it has to be low, and is let go before it is an input again.
- **A card holds the bus until its select goes up,** and it needs one more byte of clocks after that, which upstream sends too. A write can keep it busy for hundreds of milliseconds, so [`sd.rs`](../../crates/storage/src/sd.rs) lets go of the bus while it waits, and the display goes on.
- **Upstream drives the card at 32 MHz,** although it calls that 16 MHz. The limit is 25 MHz until a card is asked to change to high speed, which upstream does not do (**Assumed**, from what we know of the specification). We ask it. A card that changes gets 32 MHz, and any other 16 MHz, because SPI2 only halves its clock. Upstream also does not check the sums of what it reads. We ask the card to check them, check them ourselves and try again, and after the first trouble at 32 MHz the card stays at 16 MHz until it starts again.
- **OK is the chip's boot pin.** It reads high when pressed, and the other five read low. Held during a reset, it starts ST's bootloader instead of the firmware, and the device looks dead. Many a key that leads to a restart is still down then, so each restart that we make waits until OK and Left are up: ten seconds at most, and three after a crash.
- **There are two displays,** ERC and MGG. They need different contrast settings, and the one-time memory says which one a device has. One that does not say has the ERC.
- **The display goes over its rows by its own clock,** 70 to 80 times a second, and has no wire that says where it is (**Read** in the datasheet of the ST7567A, which is the closest one to what upstream drives). So a picture that changes a lot can be seen half old for one of its rounds of 13 ms. We send only the columns that changed, which makes that rare. How long the liquid takes to turn a dot is **Assumed** to be longer than that. The ratio of 1/9 is the best one for 65 rows, and a higher voltage makes a dot dark sooner and clear later (**Assumed**, from how such displays are driven).
- **Only an ST7567A can go over its rows faster,** up to 300 times a second, with commands that another controller may take for something else (**Read**, and **Assumed**). Nothing can ask the display what it is. So the firmware never sends them, and [`panel_trial`](../../firmware/examples/panel_trial.rs) does when OK is held on that row.
- **RFID and NFC share a pin.** `PA2` is the RFID pull and also the interrupt of the NFC chip, so only one can be active. While nobody has it, it is high, and `PB13` is low. That is how upstream leaves them at the start and after RFID, and it says that this pulls the antenna down from both sides. After NFC upstream leaves `PA2` open instead.
- **Two pins send when they are high:** `PB9` (infrared) and `PB13` (RFID). They are held low from the start and whenever nobody uses them, also while the device is off with a cable in. For the time around a reset, when no program holds them, PWR has pulls of its own, which stay on (**Read** in upstream's `furi_hal_resources.c`). [`restart.rs`](../../firmware/src/restart.rs) turns them on for these two, the motor and the speaker. Upstream leaves out the one of RFID.
- **The backlight is not a pin.** It is a channel of the LP5562, over I2C. Without it the display still works, but dark.
- **Some people put three LEDs of any color in its place** (SK6805), with the pin of the motor, `PA8`, as their only wire (**Read** in upstream). So the pin takes turns, and such a Flipper does not vibrate. Nothing is sent before the person says that the LEDs are there, and from then until they are dark again the motor does not get the pin.
  - The core makes the pulses, in [`strip.rs`](../../firmware/src/strip.rs), because each timer and DMA channel that could do it works for something else while the display is lit. The tasks wait 0.1 ms for all three, and the interrupts are off for less than a microsecond at a time, where upstream has them off for all of it.
  - What comes between two pulses may take up to 20 µs. The data sheets promise nothing past that, so everything is sent again. The code is in the RAM, or an erase of the flash could stop it with the wire high.
  - The data sheets of the [2427](https://cdn-shop.adafruit.com/product-files/3484/3484_Datasheet.pdf), [EC10](https://cdn-shop.adafruit.com/product-files/5849/SK6805-EC10-000_REV.01_EN.pdf), [EC14](https://www.normandled.com/upload/202110/SK6805-EC14%20LED%20Datasheet.pdf) and [EC15](https://www.normandled.com/upload/202003/SK6805-EC15%20LED%20Datasheet.pdf) differ, and nobody knows which one a person has. Our times are those that all four allow (**Read**).
  - They keep their color without us. So whoever restarts the device calls `light::turn_off` first and waits for `light::went_out`: the update and the recovery know nothing of them, and may not send to a pin that is a motor on most devices.

## What to look at first on a device

What the emulator cannot say about the services, with what goes wrong if we are mistaken:

1. **The way back from Stop 2.** The emulator only waits there. If a clock does not come back, the device hangs with its display on, and the watchdog restarts it every eight seconds. Measure the current too: a second core that keeps the chip awake costs battery and shows nothing.
2. **The watchdog of the chip,** which the emulator does not have: plant a loop with the interrupts off.
3. **Turning off, and back on with Back, with a cable and with the alarm.** Then look whether the date went on. With a cable in, look at the infrared light through a camera: it has to be dark, also through a restart.
4. **The date from Momentum to here and back.**
5. **The 5 V,** with nothing on the header, with a load, and with a cable that comes and goes.
6. **Whether a radio chip goes on through a reset of the processor,** and whether the start then stops it: plant a crash while the NFC field is on, and while the CC1101 listens, and look at what each chip says it does before the stop and after.
7. **The pulses for LEDs of any color,** with an oscilloscope on `PA8`: 0.28 to 0.4 µs high for a 0, 0.69 to 0.75 µs for a 1, and at least 1.2 µs from one to the next. The emulator counts instructions, and a chip can take longer for one. Then whether the colors are right, and whether the motor stays still when somebody without the LEDs says that they are there.
8. **How clean motion is on the display,** with `panel_trial`: patterns that move, and keys that change the pause between two pictures, the contrast, the voltage and the ratio. On an ERC and on an MGG, warm and cold. What is best goes to `motion::FRAME` and to `display.rs`.

## The way back

These come from upstream's `documentation/KeyCombo.md`:

- **Reset:** hold Left and Back for a couple of seconds.
- **ST's bootloader:** `restart(Mode::Rom)` goes there once. Or hold OK while the device resets. It is in ROM, so it works with any firmware, or with none, as long as the option bytes are intact. From there a computer can install a firmware over USB.
- **Left at boot** opens a friendlier way, which is part of the firmware. In upstream's it is ST's bootloader with a picture. In ours it is [the recovery](update.md#the-recovery), which also installs from the card, and Left again is ST's bootloader. It is only there when `cargo bundle` made what was installed.

This is why the option bytes are never written. They are what makes the OK key work.

**ST's bootloader does not write while an old error of the option bytes is there,** and one is there after each start of the chip (**Read** in ES0394, 2.2.9, and in upstream). Whoever starts it from a program clears that first.
