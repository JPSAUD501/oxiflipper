# Emulator

Our firmware runs whole, as the ELF that `cargo firmware` makes, on a computer that imitates a Flipper: [FlipperZeroEmu](https://github.com/KaraZajac/FlipperZeroEmu), which is QEMU with a model of the chip and of the board. It says whether the firmware starts, draws, hears its keys and does not crash. It does not say that it works on a device, so nothing here is **Verified** in the sense of our other pages.

## How to use it

```sh
scripts/emulator/setup.sh       # fetches, patches and builds it, once
cargo firmware --locked
scripts/emulator/boot.py target/thumbv7em-none-eabihf/release/oxiflipper \
  press:ok wait:1 press:right wait:1 shot:/tmp/remotes.png show
```

[`boot.py`](../../scripts/emulator/boot.py) lists its steps and what each exit code means at its top. The three things to know:

- **`expect` takes the pictures of `cargo screens`.** The display of the emulator has to be the same dot for dot, so a picture we already keep is also the test of the firmware that draws it. Where the device shows what no picture knows, such as its battery and the clock of the first screen, give the screen as text, with a `?` for those dots. The first key only ends the picture of the start.
- **An emulator without our patches is refused,** by this and by every trial of our firmware. It would run, and a firmware that needs a patch would look broken: without the sixth, ours waits forever for its first byte on a serial port. So run `setup.sh` again when a patch is new or changed. It writes down which ones it built with.
- **A crash is an answer.** It ends with 1, and nothing else does: a wrong call, an emulator that stopped and a mistake in the script have codes of their own. It names the function and the line where the chip stopped. Our own firmware starts again after a crash, and its record of it stays in memory, which is how `boot.py` knows. Then it prints the call of `cargo crash` that says in which function and line that was. What came before is in the log, when the firmware was built with `cargo firmware --features probe`, and reading that takes an ELF and `defmt-print` in the `PATH` (`cargo install --locked defmt-print`).

While you work on something, `cargo firmware --quick --example NAME` makes the same example in seconds after a change, where the one without `--quick` takes more than a minute. `cargo modules` and `cargo apps` pass it on. The program is in `any-size/examples` in the place of `release/examples`, and the trials take it as it is. Only this emulator runs it: each crate is compiled by itself, so it is larger and takes more of the stack than the chip has, and it is in the memory that patch 118 adds. Large works go past the end of that stack too: one function that installs an update takes 74 KB of it there, and 11 KB in what people get. The program then crashes, or nothing comes of a work any more, which says nothing about the firmware. So `file_jobs_test`, and `link_test` with the parts of a card, always run as `cargo firmware` and `cargo modules` make them. It says whether something works, and not how large it is, how long it takes or how deep its stack goes. For those, and before a pull request, run the trial with the one of `cargo firmware`.

It also boots a release of Momentum, an update package as it is downloaded, and ends with 1 when that crashes too: Momentum halts, or starts again and shows a message. The next key wipes that message and the only trace of the crash, so `boot.py` looks for it before each key. A script that presses keys through `flipperemu` has to do the same. That is the way to ask whether a failure is ours or the emulator's, and to see how upstream behaves without a device. For more than keys and the screen, such as cards, radio signals, a serial port or GDB, call `flipperemu` in the emulator's folder. Its README is long and exact.

## What it tells, and what it cannot

| | |
| --- | --- |
| Starting, clocks, interrupts, display, keys, crashes | Yes. Ours sleeps in `wfi`, and needs patch 3 for its keys to come in time. |
| A clock on LPTIM1 | Yes, when it holds with patch 2 and without it, as ours does in its [test](hardware.md#lptim1-keeps-the-time). Not imitated are the time that the timer needs to take an alarm, and the tick between a match and its flag (**Read** in ST's errata ES0394, 2.11.3). |
| The SD card | Yes: its commands, its files, and a card that is pulled out. [`run.py`](../../scripts/card-test/run.py) tests ours with it, and the recovery and the updater read and write one too. Not imitated are its 3.3 V, so a card there goes on as if nothing was when we turn them off, the time that a card is busy, and any fault on the wires. A transfer over DMA is over at once. |
| Bluetooth | The order of what is said, and what a phone sees of it: a [test](hardware.md#the-second-core) finds the device, pairs and sends bytes. ST's stack is imitated and not run, from the same documents. It says yes to commands that it does not know, such as the tests of the radio and the list of paired devices. It keeps no content of a beacon, and has a format of its own for the paired devices. So a `.bt.keys` that goes from Momentum to ours and back proves what is around them, and not what ST writes there. |
| The keys that nobody can read | How one is asked for and used. The factory's are not there: it has others in their place, and says what upstream expects for the ten blocks that it tries. |
| The memory protection, the levels of privilege and their faults | Yes, with [what the manual leaves open](sandbox.md#what-the-emulator-proves). A piece of code that shares 1 KB with something else is slow there, about a hundred times, so an app with less than 8 KB of code seems to hang. |
| The flash | Pages that are erased and written, also over a restart, and what the driver does wrong with it: a write without the lock, over something, or into the radio stack's part is refused. A write is there whole or not at all, so a lost battery leaves no torn one by itself. With patch 13 a test puts one there, as [`store-test`](../../scripts/store-test/run.py) and [`theme-test`](../../scripts/theme-test/run.py) do. The first page is never looked at when the chip starts, so an empty one does not lead to ST's bootloader. [`update-test`](../../scripts/update-test/run.py) installs firmwares there. |
| The charger, the light and the battery | Only over the I2C of the chip. A program that moves those two pins by hand talks to nobody. [`run.py`](../../scripts/bus-test/run.py) asks all three, and goes on after a transfer to nobody, one that never ends and one that is dropped. A transfer takes no time there, and no wire is ever held low. |
| The battery, the charger, the cable, turning off | Yes, with `set` in `boot.py`. The 5 V of the header are there too, and [`run.py`](../../scripts/header-test/run.py) turns them on. [`whole-test`](../../scripts/whole-test/run.py) turns the device off, with a cable and without. |
| The date and its alarm | Yes, by the clock of this computer, so an hour takes an hour. The tasks go by the time that the emulated processor had, and fall behind the date when this computer is busy: 92 s in two hours, once. |
| Deep sleep, the watchdog | No. It waits instead of stopping its clocks, and its watchdog never restarts anything. |
| The slow crystal | It can stop or stay away, with patch 90, and [`run.py`](../../scripts/crystal-test/run.py) sees the firmware [go on without it](hardware.md#without-the-slow-crystal). The date and the tasks do not stand still there meanwhile. The fast crystal never fails. |
| Crashes that are told after the restart, ST's bootloader | Yes: [`run.py`](../../scripts/services-test/run.py) makes every kind of crash, one after the other, and then rests with alarms. [Another](../../scripts/home-test/run.py) crashes without a card and puts one in later, for the report and for what the person has at home. The bootloader is a loop in its place. |
| USB | Yes: what a computer reads, data both ways, and a cable that is pulled. [`scripts/usb-test/run.py`](../../scripts/usb-test/run.py) plays the computer for each role, [`disk.py`](../../scripts/usb-test/disk.py) the one that has a file of the card as a disk, [`login.py`](../../scripts/usb-test/login.py) the site, the person and the card of the whole login key, and [`scripts/console-test/run.py`](../../scripts/console-test/run.py) the person and the program on the command line. [`scripts/link-test/run.py`](../../scripts/link-test/run.py) lets the real `oxi` in. [Another](../../scripts/bridge-test/run.py) plays the computer and the serial device at both ends of the adapter. Not waking a computer up, which the model does not know, nor how a real one takes its time. |
| How fast something is, and what it draws from the battery | No. A computer that is busy makes the emulated chip slower against the wall clock, and access to a device costs it no time. Only the bytes that the core itself moves over SPI1 take theirs. |
| The date | It goes on through a reset. When the emulator is started again it is lost with our firmware, because it keeps the date and not where its clock comes from. |
| The Sub-GHz and the NFC chip | Their registers, their states and how long each takes, their memories, interrupts and packets, with patches 14 and 15: [how to drive them](#the-radios). [`radios-test`](../../scripts/radios-test) tries the drivers on them, also with a chip that breaks. Not imitated is the air: no reach, no noise, and no shape of a wave. |
| Our driver of the Sub-GHz chip | What it is told, which filter joins the antenna, and what it does that the data sheet forbids. [`run.py`](../../scripts/subghz-test/run.py) has a job listen, hear packets, send and chat there, and sees that only what was asked for goes on the air, and that it stops. [Another one](../../scripts/subghz-jobs/run.py) uses the whole area there, with a card: it presses the keys, reads the screen, and compares what is on the air with what is in the files. The chip hears whatever is within 500 kHz equally well, so no hop is louder than the next, and Find is only about right. |
| Pulses in and out | Yes, to the microsecond in and to the beat of the clock out, as [`run.py`](../../scripts/signals-test/run.py) measures them, with patches 7 to 10, 17 and 20. It counts 16 ns for each instruction there, and access to a device takes no more. The speaker is one of them, with patch 12: [`run.py`](../../scripts/comfort-test/run.py) follows each sample there, and the light, the motor and the choices of the person with it. The wire of the LEDs of any color is measured by [`run.py`](../../scripts/colors-test/run.py), with patch 22, against their data sheets. [`run.py`](../../scripts/infrared-test/run.py) uses the remotes with all of that, by the keys: what it learns is what Momentum's captures hold, and each signal of each library goes out right. Not imitated are the filters of the timers, the time that DMA waits for the bus, and the shape of an edge. |
| iButton keys | Yes: they are read, written, and heard, and a reader asks ours. [`run.py`](../../scripts/ibutton-test/run.py) presses the keys of the device and looks at what the screens say, what the key on the pins has then and what went over the wire. Not imitated are a bad contact, two keys whose answers are mixed, and how strong a wire is pulled. |
| NFC, as a reader and as a card | What is said, with cards of each family that [`run.py`](../../scripts/nfc-test/run.py) holds to it one at a time: their files are the same afterwards. Then the firmware is the card, and a reader of the emulator's gets the same of it. [`cards.py`](../../scripts/radios-test/cards.py) has cards that leave, that answer badly and that come in twos. In [another run](../../scripts/app-nfc-test/run.py) apps from their packages do both, one is its own reader for ST25TB, and one asks for all that no app may have. As a card, also how long the firmware takes for an answer, in counted instructions, with patches 115 to 117. |
| Other limits in microseconds, contrast of the display | No. |

The model is one person's reading of the same documents and of the same upstream that we read. Where it agrees with us, we can both be wrong.

## What our patches assume

They are in [`scripts/emulator/patches`](../../scripts/emulator/patches), each with its reason. The number of a patch says when it is applied, and not every number is taken. 2, 6, 7, 11 to 15, 20, 21, 30, 40 and 90 assume how a chip behaves. 118 is no chip at all: a trial that asks for it gets more flash and more RAM, for an example that is larger than any firmware may be. `setup.sh --unassumed` builds a second emulator without number 2, and `OXIFLIPPER_EMULATOR` picks which one `boot.py` uses. What holds only with one of the two is not proven.

1. **Build only this board,** and ask no key server on the way. It changes how it is built, and not what the chip does.
2. **LPTIM raises its reload flag when the counter goes back to 0,** and not one tick before, at `ARR`. ST's errata says that the flag comes one clock late, and draws it there (**Read** in ES0394 Rev 18, 2.11.3 and its figure 2). Nobody has looked at a chip. Embassy's driver counts a whole period as soon as it sees the flag, so without this patch its time jumps 2 s ahead for one tick, every 2 s. **If the patch is wrong, a firmware that keeps time that way has a wrong clock on every device.** To know, read the flag on one while the counter is at `0xFFFF`. Our clock only reads the counter, and does not need the answer.
3. **A firmware that sleeps with interrupts on has not halted.** The emulator slows a chip that stopped for good down to a hundredth, and takes a loop around `wfi` for that. Then a key is seen too late, or not at all, and it looks like a mistake of the firmware. This is about the speed of the emulator: if it is wrong, only the computer's time is lost.
4. **LPTIM does not lose a compare that comes while the model is at work.** That is a race inside the model, and no statement about the chip. Without it an alarm can come up to 2 s late.
5. **SPI works with DMA.** The model called itself in a way that QEMU refuses, so a transfer that starts with a write to the SPI, as Embassy's do, ended in a bus error. Momentum starts its own at the DMA, and they worked. It sent the next byte before DMA had taken the last one, which no wire is fast enough for. And an overrun stayed after what ST says clears it (**Read** in its driver, `LL_SPI_ClearFlag_OVR`). A firmware that sends at least two bytes more than it receives, both with DMA, waits forever here, and would not on the chip.
6. **The serial ports work with DMA.** The port never asked DMA for a byte to send, because Momentum writes each one itself. It also called itself, as SPI did, and forgot flags that its clear register does not have (**Read** in RM0434, `USART_ICR`). It handed a damaged byte to DMA like a good one, and the chip does not, unless `DDRE` is on (**Read** in RM0434, `USART_CR3`). One part is assumed: with an interrupt for each byte and DMA both on, **the interrupt comes although DMA takes the byte.** If that is wrong, a port of ours hears a lone byte only when the line goes quiet, and loses nothing. To know, send one byte to a device and see when it is answered.
7. **What a timer captures goes out by DMA too.** The model could only ask for an interrupt. The manual says that a capture asks DMA when it is told to (**Read** in RM0434, the chapters on TIM1 and TIM2, and on DMAMUX for the numbers of the requests), and that reading the time clears its flag. Every signal that we hear comes in this way, and upstream has nothing that does. **If the patch is wrong, we hear nothing on a device,** infrared, RFID and Sub-GHz alike. To know, point any remote at one. With the patch, a key of Cyfral or Metakom also stops waiting for a firmware that looks at the comparator by itself.
8. **The timers can say what they do.** With `OXIFLIPPER_TIMER_TRACE` they write each round to a file, with the registers as DMA left them. The pin follows from that and from the manual, which `run.py` puts together, so our reading of the manual is in it. **If that reading is wrong, a signal that we call exact is not,** and an oscilloscope on the pin says so.
9. **A reader of iButton can go by the clock.** The one of the model waits until the firmware looks at the pin, which one that answers in an interrupt never does. This one pulls the wire when it is told to and notes when the firmware did. It says nothing about the chip.
10. **Where instructions are counted, the time of this computer does not count.** The emulator leaves out of the cycle counter what the host kept it waiting, and its iButton key measured a reader by the same. With `-icount`, as our trials run, that made both wrong on a busy computer, and right numbers of keys came out as wrong ones. The key now also lets go after 30 µs, looked at or not, which is stricter. It says nothing about the chip.
11. **The charger says when it makes 5 V.** Its state had nothing of them. That it does so is upstream's reading (**Read** in `bq25896_reg.h`, `VBusStatOTG`), but upstream itself only reads back the bit that it wrote. **If the state is wrong, the 5 V of the header fail on every device,** because our driver believes it. To know, turn them on and look at `0x0B`. That their voltage is measured like a cable's is assumed, and ours does not rest on it.
12. **The timer of the speaker counts, and asks DMA for its samples.** TIM16 could only be read back, which was enough for tones. Now it is the same model as TIM17, with its repetition counter and with its own number at the DMAMUX, 34 (**Read** in RM0434, the chapters on TIM16 and TIM17 and on DMAMUX). **If that number, or that the request comes once for each sample and not for each pulse, is wrong, samples are silent or have the wrong speed on a device,** and tones are right all the same. To know, play a stream of a known tone on one and hear how high it is.
13. **A torn piece of the flash can be put there.** The property `torn` names pieces that a lost battery left half written. Reading one gives wrong bytes, the error `ECCD` with its address, and the interrupt that cannot be masked (**Read** in RM0434, 3.3.4). Assumed is that the error comes at every read, while on a chip a weak piece can read as right once and as wrong the next time, and that a write over such a piece is refused. **If the patch is wrong, a start after a lost battery can still crash on a device.** To know, take the power of one away in the middle of an erase and read the page.
14. **The CC1101 takes its time, and has its memory.** It is made from TI's data sheet, SWRS061I, with the place of each number beside it. Assumed are four things: from `FSTXON` to `TX` takes no time, `SRES` starts the crystal anew, `SIDLE` halfway to a state gives `IDLE` at once, and carrier sense is at -90 dBm whatever the registers say. **If they are wrong, a driver waits a little too short after one of them,** and `MARCSTATE` on a device says so. What has edges on an output of a timer now also has the second one only when the timer runs.
15. **The ST25R3916 takes its time, and has somebody to talk to.** It is made from ST's data sheet, DS12484 revision 8, and from the standards. Assumed are the crystal's 0.7 ms, that the chip says 200 cycles late that a frame starts or is over, that an answer takes 5 cycles through the chip, that a question of type A is sent when the zero after it is, and that in transparent mode the interrupt pin is high for as long as a pause. Where the data sheet says two things about what clears the FIFO, 4.4.3 was taken: the interrupts stay. A stop also ends a measurement (**Read** in table 13), although 4.3.3 wants nothing else asked during one. **If the 200 cycles are more, a card has less time to answer than here,** and a logic analyzer on the interrupt pin says so.
16. **A breakpoint does not move the clock.** Where instructions are counted and a sleep takes no time, each breakpoint took the clock to the next timer, up to 250 ms ahead, so whatever a debugger measured was wrong. It is a mistake of QEMU, and says nothing about the chip. The walk rests on it.
17. **A timer with preload takes its next period with the update** (**Read** in RM0434, "Counter modes"), while DMA feeds it. The model took it at once. It also did the updates of TIM2 up to 1 ms late and all together, which is longer than the ring of a row of bits lasts. Rows of pulses on the header need both. **If our reading is wrong, each pulse of such a row is on the wrong side of an edge,** and an oscilloscope shows it.

The ones from 20 on are about what the timers, the pins and the chips of the radios do:

20. **A compare of a timer asks DMA too,** as a capture does. The model only raised a flag. ST describes the two in the same way, and upstream has nothing that does it. Ours asks an iButton key with it: one compare lets go of the wire, and the next one looks at it. While Sub-GHz sends, a compare is also what moves pin 17 up. **If the patch is wrong, no key of 1-Wire answers on a device,** and pin 17 stays low while it sends. To know, hold a DS1990 to one.
21. **A CC1101 on the header is heard through a comparator, sends what TIM2 has written to B2, and can be pulled out.** The model only knew upstream's way, with TIM17. That B2 is input 1 of the first comparator is **Read** in ST's header, and our driver and this patch both have it from there. **If the number is another one, nothing is heard from a module on a device,** and it sends all the same. The charger can also be told that too much is drawn from the 5 V.
22. **A pin can say when it moves.** With `OXIFLIPPER_PIN_TRACE` each change of one pin goes to a file, with its time. It says nothing about the chip.
85. **The key or the reader of the model can be on any pin of the header.** The property `one-wire-pin` has its number, which is 17 until somebody changes it. Assumed is that a wire on another pin is as high as on the contact while nobody pulls. How fast the pull of the chip brings a real wire up is not there. **If it is slow, a chip on another pin is not heard,** and one resistor to 3.3 V on that pin says so.

The numbers between are free.

30. **The radio chips hear pins that a program moves by hand.** They only heard SPI1. The CC1101 takes a bit when the clock rises and the ST25R3916 when it falls (**Read** in their data sheets, SWRS061I and DS12484), and `/machine/radio-wires` has what each heard, with the shortest times on the wires. The answer of a chip is not on the wire, except that the CC1101 is ready, and `silent` takes that away too. **If an edge is the wrong one, the resident part stops no radio on a device, and the trial says that it does.** To know, let a CC1101 send, restart the chip, and listen.

90. **The slow crystal can fail.** The property `no-slow-crystal` of the clocks stops it, or keeps it from starting. Assumed is how the chip says that: with `LSECSSD` and an interrupt when clock security is on, and with an `LSERDY` that never comes. **If that is wrong, a device whose crystal stops hangs until its watchdog restarts it,** and then goes on without the crystal all the same. To know, take the crystal off a board that can be spared.

The ones from 115 on are about the time that an answer of a card takes:

115. **A reader of NFC goes by the clock,** and the record of the chip says how long the firmware took. A program on the link hears that its field is there, or gone, 5 ms later, the time that ISO 14443-3 gives a card. It also knows a firmware that hears ISO 15693 with TIM2, as ours does, and one that fills the FIFO after the command to send. **If a real chip wants all of an answer before that command, ours sends broken ones of type A that are longer than four bytes.** To know, hold a phone to an NTAG of ours.
116. **A byte of SPI1 takes its time** when the core moves it. It was in as soon as it was written, so counted instructions were silent about a third of what an answer takes.
117. **A timer is in time where instructions are counted.** The model waited for a firmware that fills a ring, and played some rounds in batches of a millisecond, for a computer that is slower than the chip. It says nothing about the chip.

## The walk

[`run.py`](../../scripts/platform-test/run.py) presses the six keys on every screen that they reach, in both languages and both ways to hold it, and says for each screen how much of the stack was left, how long the other tasks waited for a turn, when the picture answered and what Back does. It has no list of screens: it reads their words from the picture, with the letters of the design system, so a new area is walked as soon as the menu has it. Its top says when it fails. What it cannot say:

- **How long a turn takes on a chip.** An instruction counts 16 ns, and flash, a multiplication and a division take longer on one. What a turn waits for is not in it. So 8 ms here are more there.
- **What only comes from outside,** such as a card at the reader, a phone, or an SD card that is pulled out.
- **What it leaves out:** what sends, writes or erases, by its words. What comes after such a key is not walked, and the list at the end says where that is.
- **How deep the stack can get.** It says how deep it got. `cargo budget` works out the rest.

The one with the number 60 has a place of its own, as it says nothing about the chip: **a memory key can be written, and a key can need the 5 V.** The model only knew how a memory is read. It takes the scratchpad commands of the DS1992, DS1996 and DS1971 now, by their data sheets, which is also where ours has them from. That a blank without 5 V says nothing at all is assumed. There may be some that answer and only do not keep what they are told.

Patch 40 is about cards:

- **The antenna of RFID has both blanks.** The T5577 of the model took only what upstream writes. Now it also says the block that it is asked for, refuses what the data sheet says that it refuses, and waits for a password. The EM4305 is new. Both are **Read** in the data sheets that [Hardware](hardware.md#proving-a-125-khz-card-without-changing-it) names. **Assumed** is that a chip forgets what it was asked after about 1 ms without a field. If a real one takes longer, a card that was just unlocked can be read as an empty one.

## The header

[`run.py`](../../scripts/header-test/run.py) plugs things into the header and tells [an example of the firmware](../../firmware/examples/header_console.rs) what to do with them, over the serial port that is on trial itself. Run it when a file in `firmware/src/header`, the board or the revision of Embassy changes. What it cannot say:

- **A transfer on I2C or SPI and a conversion take no time here,** so a job is only dropped between two of them, and never in the middle of one. A serial port takes its time, and is dropped in the middle of a byte.
- **The reader of 1-Wire keys only moves when somebody looks at the pin,** because upstream's key does nothing else. Ours sleeps, so the example looks for it. That proves the order of the bits and nothing about their time.
- **An emulated key loses a bit now and then** when the computer is busy, also when each slot of the firmware is right to the third of a microsecond.
- **Nobody draws too much from the 5 V** unless the charger is told so (`overload`), and no wire has noise that nobody asked for.

[`outside-test`](../../scripts/outside-test/run.py) has a CC1101 there. It puts nothing, something else and the module on the pins, pulls it out while it listens and while it sends, breaks the 5 V, and looks after each step whether any pin is still driven. A module that comes back still has its registers, which a real one has not, and none needs power from the pins.

[`run.py`](../../scripts/door-test/run.py) holds a key on the contact while [another example](../../firmware/examples/door_test.rs) hears cards on two wires, with every task kept waiting. The reader of cards is the example's own: it moves the wires with the pulls of the pins, so it says nothing about what a real one does to them.

[`pins-test`](../../scripts/pins-test/run.py) presses the keys of the pins, of the 5 V, of the wired tools and of the door reader on the real screens, over the drivers, and looks after each at the level and the voltage of the pins from outside.

Who has a pin, and what happens to it when somebody else wants it, is in [a trial of its own](../../scripts/header-owner-test/run.py) with [its example](../../firmware/examples/header_owner.rs). There the example says that too much is drawn, in place of the charger.

[A third](../../scripts/wires-test/run.py) gives the header to apps from their packages. Two parts of the chip are missing for it: SPI that sends the lowest bit first, and a timer that starts the converter. So neither that nor a row of samples was ever seen to work. Pins without a line of their own and rows of pulses are only tried where instructions are counted, because a computer cannot follow them by its clock.

## The radios

A test drives both chips over the monitor of the emulator, and is all that is around them. Nothing is on the air by itself, and nothing goes out of the computer. There is a program of the firmware for each, and the script that is its other side and breaks it. Run them when a driver changes, and start from them for a trial of your own:

| | The firmware | The other side |
| --- | --- | --- |
| CC1101 | [`subghz_radio_test.rs`](../../firmware/examples/subghz_radio_test.rs) | [`subghz.py`](../../scripts/radios-test/subghz.py) |
| The same, as a job of the firmware has it | [`subghz_test.rs`](../../firmware/examples/subghz_test.rs) | [`run.py`](../../scripts/subghz-test/run.py) |
| Light and radio, for an app from the card | [`air_test.rs`](../../firmware/examples/air_test.rs) | [`run.py`](../../scripts/air-test/run.py) |
| ST25R3916, and then the [parts](modules.md) that read a tag, write one and are one | [`nfc_radio_test.rs`](../../firmware/examples/nfc_radio_test.rs), which `cargo modules --example` builds | [`nfc.py`](../../scripts/radios-test/nfc.py) |
| The same, with cards of each family | [`nfc_test.rs`](../../firmware/examples/nfc_test.rs) | [`cards.py`](../../scripts/radios-test/cards.py) |
| The same, as a person and a program have it | [`nfc_area_test.rs`](../../firmware/examples/nfc_area_test.rs) | [`run.py`](../../scripts/nfc-area-test/run.py) |

The area of NFC with everything that it needs is larger than the flash beside the radio stack, so its program is built without the store and for size: `OXIFLIPPER_NO_STORE=1 CARGO_PROFILE_RELEASE_OPT_LEVEL=z cargo firmware --example nfc_area_test`. **Since the cards say what is on them, that is 47 KB too large as well, and it does not link.** It can run again once it loads the [parts](modules.md) of the area from its card. The programs of the pins and of infrared are built the same way, and do fit.

[`trial.py`](../../scripts/emulator/trial.py) starts the program and reads what it found. `trial.give(part, name, value)` sets a property and `trial.look_at(part, name)` reads one, where the part is `subghz` or `nfc`. `trial.found(what)` says whether the program has got that far. By hand it is `qom-set /machine/nfc fault mute` on the monitor, without quotes. A value of more than one line comes from a file, as `file:PATH`, and `give` does that by itself.

These are the same for both:

- **`states`** says what the chip did, a line for each state with the nanosecond that it began. Writing it empties it. Wait for a state in it, and not for a time: a program there is much faster than this computer.
- **`misuse`** says what the firmware did that the data sheet forbids, such as a wrong mode of the SPI, a FIFO read past its end or a command that the chip is not on for. It also says when the firmware asks for something that the model has not. A driver is not done while there is anything in it.
- **`fault`** breaks the chip: `none`, `absent`, `mute`, and those of each. Give it while the program waits, for a key for example. The start of a program is over before the monitor answers.

### What is on the air around the CC1101

| Property | |
| --- | --- |
| `rx` | Pulses for the data pin, in microseconds, the lows negative: `@433920000,500,-1000,300`. They begin after 2 ms, and it reads `busy` until they are over. Without a frequency they are on all of them. |
| `packet` | What comes after the sync word and before the checksum, in hexadecimal: `@433920000,0548656C6C6F`. With `bad,` before it the checksum is wrong. It waits until the chip listens there. |
| `signal` | How strong it comes and how good, `-62 33` for dBm and LQI. |
| `tx`, `sent` | The last pulses that went out, and all packets, each with its frequency. |
| `antenna` | Which way the switch of the board has it: `isolated`, `315`, `433` or `868`. |
| `fault` | Also `no-lock`, where the calibration fails, and `stuck`, where it never leaves a state. |

Not there are the error correction, Manchester, packets with 4-FSK, waking on radio, the timer that ends listening, the clock of the synchronous mode, clocks on the GDO pins, and the thresholds of the gain.

### Who talks to the ST25R3916

**`cards`** are the cards in its field, as a list of questions and answers, a line for each:

```text
a 7 26 > 16 0400
a 16 9320 > 40 0812345678 + 40 08123C5670
b 40 05000071FF > 112 500102030400000000007185D9D5 @5000
v 40 260100F60A > 88 0000785634120104E078FF bad
```

- First is the technology, `a`, `b`, `f` or `v`. A frame is how many bits it has and their bytes, with the checksum, as they go over the air. [`frames.py`](../../scripts/emulator/frames.py) writes them, and also all that cards of type A say until one is chosen. Where the parity of type A is not the odd one, `p` and its bits in hexadecimal come after the bytes.
- Answers with a `+` between them come at once, and collide where they differ. `-` is silence, which is also what a question gets that is not there.
- `@` is when the answer starts, in cycles of the field after the end of the question. Without it, it comes as the standards have it. `bad` damages it. In ISO15693 only the bits say so, because the chip does not look at them.
- The same question can be there more than once. Then each time takes the next one, and after the last comes the first.

**`asks`** is a reader for when the chip is a card. It does one line after the other, and reads `busy` until it is done:

```text
field on
wait 6000
a 7 26
a 16 9320 @40000
v256 40 260100F60A
field off
```

A wait is in microseconds, and `@` the cycles before the question. It waits 30 ms for an answer. ISO15693 comes as edges on the interrupt pin, in transparent mode, with one of 4 places for a pause or, as `v256`, one of 256. The chip is chosen by itself where the data sheet says so.

**`talk`** is what was said, whoever asked: `NS flipper|reader TECHNOLOGY QUESTION > ANSWER @CYCLES`. An answer that the chip gave by itself has `itself` at its end. Writing it empties it.

**`fault`** also has `no-crystal`, and `endless`, where it never says that a frame is over.

Not there are the wake-up mode, the commands that look for another field before they turn on their own, the general purpose timer, type A above 106 kbit/s, tags of type 1, RSSI and gain, the active mode of NFCIP-1, and the detection of the rate. The emulator's own cards and readers, which its README tells about, are still there. Its cards all answer 40 µs after a question, and its readers know no times.

### Build it anew after a change to the patches

Run `scripts/emulator/setup.sh` again, and again with `--unassumed`, and with `OXIFLIPPER_EMULATOR` for a folder that is not the usual one. It puts the source back to the pinned revision, applies all patches and builds what changed. A folder that somebody else uses has to be at rest while it does. The file `our-patches` in it names the ones that it was built with.

## Somebody else's code

It is pinned to a revision that we read before the first build, looking for what reaches the network or files that are not its own. A change of the revision means reading what changed. At this one, `setup.sh` downloads QEMU and checks it against a hash in the repository, and QEMU's build clones `dtc` at a fixed revision. Running a firmware the way `boot.py` does opens sockets in the emulator's own folder and pseudo-terminals, and nothing on the network. It is young, and mostly the work of one person, so expect it to be wrong at times.

[dryflash-FZ](https://github.com/esposito-vincenzo/dryflash-FZ) is a second, independent one, in Rust. Our firmware starts in it too and draws its home, with nothing changed there. So a doubt about what one shows can be put to the other. We have no script for it, and it does not count time with TIM2.

## In CI

Not there yet. It is worth having, as a job of its own that does not block a merge until it has been quiet for a while:

- **It finds what nothing else does.** The other checks prove that the firmware compiles and fits, and that the screens are right on a computer. None starts it.
- **It is cheap once built.** A build from nothing takes some minutes on four cores. What `boot.py` needs of it is one program and a folder of scripts, 45 MB, kept in the cache by the hash of `scripts/emulator`. A walk through five screens takes about five seconds.
- **It is steady.** Hundreds of walks in a row passed, also with fewer cores than emulators.
- **It needs `defmt-print` for the log,** kept in the same cache, and a firmware with `--features probe`. Without them the job still fails on a crash and says where that was, and not what came before.
- **It runs somebody else's code**, so the job gets no secrets and only reads the repository.
