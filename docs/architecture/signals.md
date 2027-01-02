# Pulses in and out

[`signals`](../../firmware/src/signals/mod.rs) hears and plays pulses with a timer and DMA, and [`ports`](../../firmware/src/ports/mod.rs) gives that to a job as the [`Ear`](../../crates/ports/src/ear.rs) and the [`Emitter`](../../crates/ports/src/emitter.rs) of infrared, as the [`Coil`](../../crates/ports/src/coil.rs) of RFID, as the [`Contact`](../../crates/ports/src/contact.rs) for iButton keys, and as the [`Radio`](../../crates/ports/src/radio.rs) of Sub-GHz. What the drivers do for each radio is in [Hardware](hardware.md#pulses-in-and-out). This page has what all of them count on, and how to find out on a device whether it is true.

## What a job can count on

- **An edge is never late, only its news are.** A timer takes the time of each edge and DMA carries it to the memory. The core comes by every 5 ms, or when a ring is half full.
- **A ring is as large as the job says.** 512 places, 4 KB for both rings, hold 512 pulses of light, which is half a second of the fastest remote. A card that turns the phase of its field fills one place every 16 µs, so its reader takes 1,024, and half of that is 8 ms. The memory comes from whoever starts the job, and is there for ever: DMA may write to it after a driver was forgotten.
- **After `Lost`, the first pulse is whole and a `Silence` comes in any case.** Pulses are lost when nobody comes for a whole ring. A job that wants whole signals throws away everything until the next `Silence`. If the signal ended while nobody listened, no edge would ever say so. So the time counts from the loss, and the next signal is heard from its first pulse.
- **What is sent is at most 50 ms ahead, and the pulse that the source is at.** The source is asked for 8 ms more when 40 are left. More would send on after a key was let go, and less would not outlast a picture. **What keeps the tasks waiting for more than 40 ms cuts a signal in two:** the light goes off, stays off, and the job hears `Late`.
- **A signal starts when the job waits for it for the first time.** So it has its 40 ms from the first pulse on, and a file that is slow to open delays the start and cuts nothing.
- **The ear and the light of one job share the two channels, in one direction at a time.** While the light sends, the ear hears nothing, which is right: it would only hear the light. A light that is started while the ear listens is `Late` at once.

## The radio of Sub-GHz

[`SubGhz`](../../firmware/src/ports/radio.rs) is one port for both chips, the one inside and the one of a module on the header. A job says which it wants, and hears which it got. Each chip is a `Half`: a [`Radio`](../../crates/cc1101/src/radio.rs), which takes the chip from whatever it does to whatever comes next, and a [`DataWire`](../../firmware/src/ports/radio/wire.rs), which is what hears and drives its data pin. Both are the same code for the two, and what differs is a value: which pins, and which way the signal goes. That of the chip inside is TIM2 with the bench's two channels. That of a module has the same, and the pin comes in through a comparator and goes out by DMA ([Hardware](hardware.md#the-sub-ghz-chip)). A job that looks for a module and finds none has the one inside alone.

- **The pin has somebody who holds it low before the chip lets go of it, and until the chip is off the air.** To send goes: a weak pull to low, the order to the chip, the pin as an output, the pulses. To stop goes the same way back, so nothing goes out that no job said, also when a job is dropped in the middle of a pulse.
- **It listens again after a signal without being tuned.** Another frequency costs a millisecond and another preset two, and the core waits for them.
- **A chip that went away is found out by asking.** The strength comes with a look at whether the chip still listens, so a job that asks for it ten times a second knows. While it sends, the port asks four times a second whether the chip still does, and whether the band has time left. If not, the signal ends and the job hears `Late`. Then `may_send` says for how long.
- **What may be sent is one law for the device.** [`region.rs`](../../firmware/src/platform/region.rs) makes it from the number of the factory, the file `/int/.region_data` that the phone or qFlipper writes, and the two switches of the person, and both radios and all that asks have the same one. A new file or a switch counts from the next signal on, and what is on the air ends by the law that it began with. A file that cannot be read changes nothing.
- **A job says how far it wants to go when it asks `may_send`,** and never gets further than the switches let it. It is asked again when the signal starts. A job that never asked has the region.
- **A job gets it from [`lend`](../../firmware/src/ports/radio_desk.rs),** with the module on the header or without. It waits for the bench, lends the radio for as long as the job lives, and has it at rest after that, however the job ended.
- **The sound is what the job heard or sent, a pulse at a time.** The desk takes the bench and then the speaker, and has `Hears::tend` go on beside the job, or the last pulses come again and again. The job does not wait for the speaker: while a tone has it, the radio works without a sound.
- **Pin 17 does what the data pin does, without the core.** The events of TIM2 that take or give a pulse ask two more channels of DMA, which move the pin. So the same request serves two channels at once. The manual does not say what DMA does then, and tells to avoid it (**Read** in RM0434, the chapter on DMAMUX). Upstream does it when it sends, with `TIM2_UP` (**Read** in `furi_hal_subghz.c`), and for captures we **assume** it. If it does not hold, edges are missing on pin 17, or in what is heard while that option is on. What a module on the header sends moves both pins with one word instead, because its data is on the same port.
- **A packet has a port of its own,** [`Packets`](../../crates/ports/src/packets.rs), on the same radio. The chip is asked every millisecond whether one came. It could say so on the data pin, but that belongs to a timer here, and a packet waits in the chip until it was read.
- **The chat of the command line speaks as Momentum's does,** so that both understand each other: raw text in packets of up to 60 bytes, that nobody answers and nobody sends again. What [`Chat`](../../crates/chat/src/lib.rs) does better, it does alone: it does not send over a packet that is on its way in, and it says what did not go out and what was lost.

## An app with the light and the radio

[`app-air`](../../crates/app-air/src/lib.rs) does what an app from the card asks for, over the same ports as a job of our own, and [`app_air.rs`](../../firmware/src/ports/app_air.rs) lends it the hardware. The [sandbox](sandbox.md#what-an-app-may-do) decided before that the app may do it.

**It is a driver for each deed,** because all of them together do not fit beside an app: the light both ways, hearing codes and pulses, packets, sending the rest, and what takes no radio. One of them is in memory at a time. What the app has going on is in [`Air`](../../crates/app-air/src/state.rs), which stays. So an app that listens goes on to listen after it sent something, and what it asks of a driver that is at work is answered by that one. To change between them takes as long as the card needs for some 20 KB, and a raw signal that was not told yet by then is told as one that broke off.

- **It has one of the two at a time, and only until somebody else asks.** The two share a timer. The app keeps the bench while there is something to do, and for a second after that, so that a scan does not take it anew for each strength. Whoever waits for the bench gets it at once, in the middle of a pulse too, and the app hears that it is in use.
- **One key gives at most 60 seconds on the air,** as the test of the radio in our own screens. For the radio that is a budget: silence gives back as much as it lasts, so a list of signals gets no more than one long one. The rules of the region count beside it.
- **Back, the panel, the lock and the end of the app stop it at once.** Whoever sends is dropped, and the light or the chip is at rest after it, whatever the app does at that moment. After that nothing goes out before another key.
- **A signal that the app makes is played as far as it was given.** The app is asked when less than 40 ms are left. When it does not answer, the last pieces of 8 ms that are full still go out, the signal ends, and the app hears that it was not possible.
- **The app never sees a secret.** The file of a remote is read here, the key of its maker opens the code here, and the new counter is in the file before the first pulse goes out.
- **The signal of the radio cannot be mirrored on a pin.** The timer that hears and makes the pulses has no way to a second pin, and a copy by the core would take an interrupt for each edge. So `mirror` is refused as not possible.

[`air_test`](../../firmware/examples/air_test.rs) runs such an app from a card, and [`run.py`](../../scripts/air-test/run.py) compares what was in the air of the emulator with what the app gave.

## A copy for an oscilloscope

In debug mode a person can have "Signals" on pins. Then [`scope`](../../firmware/src/header/scope.rs) puts what the antenna of 125 kHz hears on pin 2, and what a played NFC card answers on pin 5. The pins are taken for as long as the antenna hears or the card is played, and whoever wants one meanwhile hears that "Debug" has it. When a pin is taken already, there is no copy, and the antenna works as always.

- **The chip makes both, so a copy is as exact as the signal.** The first comparator hears the antenna and reaches no pin of the header. The second one does (A7, alternate function 12), and it can look at the input of the first (`WINMODE`, **Read** in RM0434). The edges of a played card come from DMA, which writes the whole port B, and B3 is on it.
- **Upstream shows its decoder at work on A6, and here there is nothing to show:** no edge has an interrupt.
- **Assumed until somebody looks at the pins:** that the second comparator with the same reference changes its mind where the first one does. It has a hysteresis of its own.

## What the capture rests on

**Nobody has seen this on a chip.** Upstream has an interrupt for every edge, and the [emulator](emulator.md#what-our-patches-assume) does what our own patch tells it, which rests on the same lines. If one of them is not as we understand it, no radio hears anything.

The sections are those of RM0434 Rev 16 (March 2026). All of it is **Read**, and the values are the ones for infrared.

| What has to be true | Where it says so | What we write |
| --- | --- | --- |
| The light's receiver is the first input of TIM2. | Upstream reads the same pin with the same timer (`furi_hal_infrared.c`) | PA0 to alternate function 1, no pull. The pin is low while there is light. |
| The counter counts microseconds, and goes round after 71 minutes. | 28.4.1, 28.4.6, 28.4.14 and 28.4.15 | `PSC` = 63, `ARR` = 0xFFFFFFFF, then `EGR.UG`. `CR1` = 0x0201: `CEN`, before the channels are turned on, and `CKD` = 10, which only a filter uses. |
| Two channels can listen to the same input. | 28.4.7: `CC1S` = 01 is "IC1 is mapped on TI1", and `CC2S` = 10 is "IC2 is mapped on TI1". Both can only be written while the channel is off. | `CCMR1` = 0x0201, without a filter |
| One takes the time when the input rises, the other when it falls. | 28.4.11: `CCxNP` = 0 with `CCxP` = 0 is "sensitive to TIxFP1 rising edge", and with `CCxP` = 1 to the falling one | `CCER` = 0x0031: `CC1E`, `CC2E`, `CC2P` |
| The time stays in the register until the next edge of the same kind. | 28.3.5: "The TIMx_CCR1 register gets the value of the counter on the active transition" | |
| **An edge asks DMA.** | 28.3.5: "A DMA request is generated depending on the CC1DE bit", and step 7 of the same section. 28.4.4, bits 9 to 12. 28.4.2: with `CCDS` = 0 the request is "sent when CCx event occurs" | `DIER` = 0x0600: `CC1DE`, `CC2DE`. `CR2` stays 0. |
| The request reaches the right channel. | 14.3, table 64: `TIM2_CH1` to `TIM2_CH4` are 28 to 31. DMAMUX channels 7 and 8 belong to channels 1 and 2 of DMA2. | `DMAMUX1_C7CR` = 29, for the edge down, when the light comes on. `C8CR` = 28, for when it goes off. |
| DMA takes one word for each request, and starts again at the end of the ring. | 13.4.3 and 13.4.5 | `CPAR` = 0x40000038 (`CCR2`) and 0x40000034 (`CCR1`), 32 bits on both sides, `MINC`, `CIRC`, and the interrupts at the half and at the end |
| **The next edge asks again.** | 13.4.3, steps 3 to 5: the peripheral "releases its request as soon as it gets the acknowledge". 28.4.5: `CC1IF` is cleared "by reading the TIMx_CCR1 register" | Nothing. The core never touches `SR`. |

What the manual leaves open, and we **assume**:

- **DMA counts as somebody who reads.** The manual says that reading the register clears the flag, and not who may read. If it did not, `CCxOF` would be set from the second edge on, and nothing says that an edge with the flag still up asks no DMA.
- **DMA is always there before the next edge of the same kind.** Channels 1 and 2 answer within a few cycles of the bus, and the shortest pulse that any radio gives is some microseconds. If one was late, the time of the older edge is gone, and [`Edges`](../../crates/edges/src/capture.rs) leaves out the pair that does not fit.

What speaks for it: ST's own library for this chip has the same thing as a function, `HAL_TIM_IC_Start_DMA` in `stm32wbxx_hal_tim.c`. It gives DMA the address of `CCR1` and sets `CC1DE`, also for a ring, and clears no flag for each edge (**Read**). Embassy's `InputCapture::receive_waveform` does it on other chips of the family.

The other direction has less to prove. A timer that goes around asks DMA for its next two registers (`TIM1_UP` is 25 in table 64, `TIM2_UP` is 32), which is how upstream sends infrared too.

## The first test on a device

**It comes before any other test of a radio, and it takes any remote.** [`signals_test`](../../firmware/examples/signals_test.rs) begins with it. Nothing is sent there. The field of RFID comes on after Right three times and then OK, and the light after Right nine times and then OK. RFID has [a test of its own](#the-first-test-of-rfid), which comes after this one.

The display shows four lines. This is what they do in the emulator, and have to do when the remote points at the top of the Flipper and one key is pressed once:

| Line | Before | After one press | What it is |
| --- | --- | --- | --- |
| Pulses | 0 | Goes up at once: by 68 for the first code of NEC, by 69 for each later one, and by 4 for each time that the remote repeats it while the key is held | What came out of the rings, with its silences |
| Timer | 0001 | 0001 | `TIM2_SR`. Its last bit is from the start of the timer. |
| DMA | 512 512 | Both go down, by the same number: 34 for a code of NEC, and 2 for each repeat | `CNDTR` of channels 1 and 2 of DMA2, the places that are left in each ring |
| Last | empty | The name, the address and the command | What the decoder made of it. Momentum has to say the same of that remote. |

And if they do not:

| What it shows | What it means |
| --- | --- |
| Timer stays 0001, and DMA 512 512 | No edge gets to the timer. The pin, its alternate function or its polarity is wrong, and nothing is known about DMA yet. |
| **Timer shows flags such as 0607, and DMA stays 512 512** | **The timer takes the edges and does not ask DMA.** That is what this page is afraid of. Hearing then has to go back to an interrupt for each edge, as upstream has it, and all that changes is [`recorder.rs`](../../firmware/src/signals/recorder.rs). |
| DMA goes down by one, and then stands still | The flag stays up after DMA read, and holds back the next request. An interrupt for each edge, or clearing the flags at each look, would be the ways out. |
| DMA goes down, and Timer keeps 02xx, 04xx or 06xx | Edges came before the last one was read (`CCxOF`). Then a pulse is missing now and then. |
| DMA goes down and Pulses goes up, and Last stays empty | The times are wrong. The clock of the timer, or which ring is which, is the first to look at. |
| Only one of the two goes down | Its channel or its number in DMAMUX is wrong. |

Then, in this order:

1. **Hold a key of the remote for a minute** and press Up and Down on the Flipper meanwhile. Pulses goes up all the time, and the display goes on. Nothing is lost.
2. **Sub-GHz and RFID** use the same way with other channels: 2 and 1 for the chip, and 4 and 3 for the comparator (`OR1.TI4_RMP` = 01, 28.4.22). Each needs a look of its own. For Sub-GHz that is the third trial, with a remote at 433.92 MHz, and then [`subghz_test`](../../firmware/examples/subghz_test.rs), which sends only after OK. A CC1101 on the header comes in through that comparator too, from B2 (`INPSEL` = 01). If RFID is heard and a module is not, that number is wrong. The look of RFID is below.
3. **A key of 1-Wire,** for which a [compare of the timer](emulator.md#what-our-patches-assume) has to ask DMA. The seventh trial reads the one that is on the contacts for each press of OK. If a DS1990 is not there, ask the comparison for an interrupt in its place, in [`ibutton.rs`](../../firmware/src/signals/ibutton.rs). A blank with the number `01 00 00 00 00 00 00 3D` gets another one there, and no other key is written to.
4. **The light, only when the person says so.** The tenth trial sends at 10, 38 and 56 kHz and at 1 MHz, one signal for each press of OK. An oscilloscope on a photodiode, or a second Flipper that reads raw, has to see the lengths that `made` in [`run.py`](../../scripts/signals-test/run.py) says, each edge within half a wave. After each one, and when Back or Right cuts it, the light is off. What the remotes send is held against Momentum's answers in [a trial of its own](../../scripts/infrared-test/run.py), and only a real appliance can say that it understands them.

## The antenna of RFID

One job has all of it, as one port that does one thing at a time: hear a card in a field of ours, write a blank, or be a card in the field of a reader. This is what it adds to the list at the top:

- **The field is on from the start of reading or writing until the port rests,** and at no other time. A job that is dropped, by Back or by anything else, rests it in the middle of a pulse too. Between writing and hearing the field stays on, and only what pulls at the antenna changes.
- **Any carrier from 10 kHz to 1 MHz that is off for a part of each wave.** One that is never off would be a steady current through the coil, so there is no field, and a write says `Late` at once. A blank is written at 125 kHz and 50 %, whatever card it becomes. A card that turns the phase is then read in a field of 62.5 kHz, so the field goes off in between, as upstream has it.
- **A card is ahead of its reader by 50 ms at most, also when there is no reader.** Its pulses count the waves of the reader, so without one nothing goes out. What waits then does not grow with the time that passes.
- **The low before a pulse counts only when the pulse is known,** because the timer takes both as one. With the pulses of a card, that is less than a millisecond. In a recording with long pauses, that much more can be waiting.
- **A card that turns the phase is 32 ms ahead, and not 40.** It needs an entry every 16 µs. All its numbers fit in sixteen bits, so a place of the ring holds two, and DMA fills the upper half of the register with zeros (**Read** in 13.4, on the width of data). The longest picture took 23 ms in the emulator. What keeps the tasks waiting for longer than the ring makes a hole, and the job hears `Late` and goes on after it.
- **A reader is there when its waves say so.** TIM2 counts them while we are a card. Between 80 and 200 kHz over 10 ms is a reader, and 100 ms without is none, because many readers turn their field off for a moment.
- **In a field of our own no reader can be felt.** The answer is no then.

### What the emulator says about it, and what not

[`run.py`](../../scripts/signals-test/run.py) lays each capture of [`protocols/rfid`](../../protocols/rfid/src/lib.rs) on the antenna, lets the example write a blank and looks at the blocks that it has then, and compares what a reader would get with what upstream sends.

- **Its comparator is one bit with exact times.** Whether that bit follows a card of ours is what nobody knows: the distance, the shape of an edge, a coil that rings on after a gap, 0.6 V as the limit, the hysteresis. Without a card it makes noise, but not the one of a room.
- **Its T5577 takes gaps by their length in waves,** and answers in the field that its card needs. How fast a real field falls in a gap, and so how much shorter the chip sees it, is not there.
- **Its EM4305 is our reading of the data sheet,** as is what its T5577 does beyond what upstream asks of one ([patch 40](emulator.md#what-our-patches-assume)). What goes out for either is also compared with what upstream sends, edge by edge.
- **The field costs nothing there.** Neither the battery nor the charger notices it.

### The first test of RFID

It is the trial after the first sixteen of the same example: Right sixteen times. The title of the page says what OK does next, and nothing happens without OK. Back ends a step at once, and it starts over.

It takes a card of 125 kHz that is no secret, a T5577 or an EM4305 without a password, and any reader that shows a number, such as a second Flipper with Momentum.

| Step | What has to come |
| --- | --- |
| Before OK | `Field` is off, `Reader` is none. |
| **OK: read a card**, without a card | `Field` changes between 125000 and 62500 Hz every 2 to 3 s, and `Pulses` goes up now and then or not at all. An oscilloscope on the coil sees the same two. |
| Then with the card on the back | A sound, green light, and its name and data under `Last`, within 3 s. Momentum has to say the same. `Field` is off again. |
| **OK: write a blank**, with only the blank there | `T5577` or `EM4305` and a sound within a few seconds, or `no blank` after the last try. |
| Then Momentum reads the blank | The same card. |
| **OK: be the card**, away from the reader | `Reader` is none, and the light is blue. |
| At the reader | `Reader` is there, a short push and purple light, and the reader says the number of the card. |
| Away from it | `Reader` is none, within 200 ms. |
| Back in each of these | `Field` is off, `Reader` is none, and `Last` is `stopped`. If it says that something is not at rest, that is a mistake of ours. |

And if they do not:

| What it shows | What it means |
| --- | --- |
| `Field` has a number and the coil is quiet | PB13 or its alternate function is wrong. |
| The field is there, and with a card `Pulses` stays where it was | The comparator does not follow: its input PC5, the 0.6 V, or its way into the timer (`OR1.TI4_RMP`). |
| `Pulses` races up, and there is no name | It hears noise, or the pulses are off. Trials 4 and 5 hear only one way, for a longer look. |
| It is read, and the blank never changes | The gaps. On an oscilloscope they are 18, 24, 30 and 56 waves long for a T5577. If the field takes many waves to fall, the chip sees less. |
| `Reader` stays none at a reader | PA15 does not count its waves (`SMCR.ECE`, and the filter and the edge of `ETR`). |
| `Reader` stays there after the reader left | The pin moves without a field. Then the watch needs another way to know. |
| `Reader` is there, and the reader hears nothing | PA2 does not load the antenna, or does it the other way round. Or DMA does not fill the upper half of `ARR` and `CCR3` with zeros, which a look at the two shows. |

The two trials after it are the jobs of the area, with its screens, as a paired program asks for them: one step for each OK. The first one reads a card, copies it to a blank and is that card. The second one also locks a blank with a password that copiers use, finds it again and takes it off, so it needs a blank that may be lost. Try them once all of the above is right.

### To try once it works

None of this is known, and none of it shows in the emulator:

- **Charging.** Upstream stops the charger while Sub-GHz listens, and not for RFID (**Read** in `subghz.c`, and in `lfrfid`, which has nothing like it). Read the same card with a cable and without, from the distance at which it just works. If the cable makes that shorter, a job of RFID has to hold `power::pause_charging`.
- **The noise of the field.** Read a card while music plays, the display draws and the SD card is at work, and compare the distance. The field itself may disturb the gauge of the battery and the keys as well.
- **What the field draws.** The gauge says it. Look after a minute of reading with nothing there, and whether the coil gets warm.
- **How long the field needs.** Upstream waits 450 ms before it believes what it hears. Note after how many the first right card comes. The comparator gets 1 ms before the first edge counts.
- **A reader that turns its field off now and then.** Whether 100 ms without waves are enough for the ones that people have.
- **TIM2 with no field at all.** We make it go around by hand while its clock stands still (`EGR.UG` with `SMCR.ECE`), so that a card is ready when the reader comes. The manual does not say that this works without a wave.

## Cards and keys for an app

[`app-cards`](../../crates/app-cards/src/lib.rs) gives an app the antenna, the contact and 1-Wire on a pin of the header. Its order and its times are tested on a computer, and [`app_cards.rs`](../../firmware/src/ports/app_cards.rs) gives it the hardware. The right and the key are looked at [before](sandbox.md#what-an-app-may-do) anything gets here. This is what is decided here:

- **A call only begins a job.** The task that waits for news does the jobs, whether the app runs, hangs or floods it with calls. So the end of the app, Back or the panel stops one at any point, and dropping its driver leaves the antenna and the line at rest.
- **One part of the app has the bench at a time,** because the contact is on the antenna and both use the same timers. The other one is refused and hears that the app itself has it. Asking a chip on a pin of the header needs no bench, and goes on beside both. Being a chip needs it.
- **Somebody else who waits for the bench gets it at once,** and the app hears `Ended`. In the emulator that took a quarter of a millisecond.
- **What an app plays on the bare coil is off after 5 ms at the latest, and for a quarter of the time at least,** also where it begins again. Without waves that is a direct current, and only the wire of the coil holds it back. A stripe of a card, pulled slowly, turns every 2 to 3 ms. That the coil stands this for long is **Assumed**.
- **What an app tells a blank is a command of its own.** The field is off for 5 ms before it, and then on for 5 ms, which is longer than any time in a command. So an app cannot spread a lock over two calls that each look harmless, and [whoever looks for one](sandbox.md#what-an-app-may-do) only has to read what one call says.
- **What goes out is all there before the first wave.** It comes from the app in pieces, and one that no other one follows is nothing. All of it takes the 8 KB that a key with a large memory needs.
- **What came too late is sent again, three times in all,** when it has an end. Edges that nobody could take are `News::Broken`, and never a pulse that is too long.

[`run.py`](../../scripts/app-cards-test/run.py) plays the other side of all of it, and opens an app that wants more than it may. Everybody else waited there for 3.5 ms at most, and for 16 ms after a reader at [overdrive speed](hardware.md#pulses-in-and-out). A reader that leaves only 1 µs between two bits, right as the app begins to be a chip, had to ask twice.
