# Pulses in and out

[`signals`](../../firmware/src/signals/mod.rs) hears and plays pulses with a timer and DMA, and [`ports`](../../firmware/src/ports/mod.rs) gives that to a job as the [`Ear`](../../crates/ports/src/ear.rs) and the [`Emitter`](../../crates/ports/src/emitter.rs) of infrared, as the [`Contact`](../../crates/ports/src/contact.rs) for iButton keys, and as the [`Radio`](../../crates/ports/src/radio.rs) of Sub-GHz. What the drivers do for each radio is in [Hardware](hardware.md#pulses-in-and-out). This page has what all of them count on, and how to find out on a device whether it is true.

## What a job can count on

- **An edge is never late, only its news are.** A timer takes the time of each edge and DMA carries it to the memory. The core comes by every 5 ms, or when a ring is half full.
- **A ring is as large as the job says.** 512 places, 4 KB for both rings, hold 512 pulses of light, which is half a second of the fastest remote. A card that turns the phase of its field fills one place every 16 µs, so its reader takes 1,024, and half of that is 8 ms. The memory comes from whoever starts the job, and is there for ever: DMA may write to it after a driver was forgotten.
- **After `Lost`, the first pulse is whole and a `Silence` comes in any case.** Pulses are lost when nobody comes for a whole ring. A job that wants whole signals throws away everything until the next `Silence`. If the signal ended while nobody listened, no edge would ever say so. So the time counts from the loss, and the next signal is heard from its first pulse.
- **What is sent is at most 50 ms ahead, and the pulse that the source is at.** The source is asked for 8 ms more when 40 are left. More would send on after a key was let go, and less would not outlast a picture. **What keeps the tasks waiting for more than 40 ms cuts a signal in two:** the light goes off, stays off, and the job hears `Late`.
- **A signal starts when the job waits for it for the first time.** So it has its 40 ms from the first pulse on, and a file that is slow to open delays the start and cuts nothing.
- **The ear and the light of one job share the two channels, in one direction at a time.** While the light sends, the ear hears nothing, which is right: it would only hear the light. A light that is started while the ear listens is `Late` at once.

## The radio of Sub-GHz

[`SubGhz`](../../firmware/src/ports/radio.rs) is one port for both chips, the one inside and the one of a module on the header. A job says which it wants, and hears which it got. Each chip is a `Half`: a [`Tuner`](../../crates/cc1101/src/tuner.rs), which takes the chip from whatever it does to whatever comes next, and a `Wire`, which is what hears and drives its data pin. Only the wire differs between the two. That of the chip inside is TIM2 with the bench's two channels. That of a module has the same, and the pin comes in through a comparator and goes out by DMA ([Hardware](hardware.md#the-sub-ghz-chip)). A job that looks for a module and finds none has the one inside alone.

- **The pin has somebody who holds it low before the chip lets go of it, and until the chip is off the air.** To send goes: a weak pull to low, the order to the chip, the pin as an output, the pulses. To stop goes the same way back, so nothing goes out that no job said, also when a job is dropped in the middle of a pulse.
- **It listens again after a signal without being tuned.** Another frequency costs a millisecond and another preset two, and the core waits for them.
- **A chip that went away is found out by asking.** The strength comes with a look at whether the chip still listens, so a job that asks for it ten times a second knows. While it sends, the port asks four times a second whether the chip still does, and whether the band has time left. If not, the signal ends and the job hears `Late`. Then `may_send` says for how long.
- **How far the person lets it send is what the job last asked `may_send` about.** It is asked of the rules again when the signal starts. A job that never asked has the region.
- **The sound is what the job heard, a pulse at a time.** Whoever runs the job takes the bench and then the speaker, and has `Hears::tend` go on beside the job, or the last pulses come again and again.
- **A packet has a port of its own,** [`Packets`](../../crates/ports/src/packets.rs), on the same radio. The chip is asked every millisecond whether one came. It could say so on the data pin, but that belongs to a timer here, and a packet waits in the chip until it was read.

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

**It comes before any other test of a radio, and it takes any remote.** [`signals_test`](../../firmware/examples/signals_test.rs) begins with it. Nothing is sent there. The field of RFID comes on after Right three times and then OK, and the light after Right nine times and then OK.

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
2. **Sub-GHz and RFID** use the same way with other channels: 2 and 1 for the chip, and 4 and 3 for the comparator (`OR1.TI4_RMP` = 01, 28.4.22). Each needs a look of its own. For Sub-GHz that is the third trial, with a remote at 433.92 MHz, and then [`subghz_test`](../../firmware/examples/subghz_test.rs), which sends only after OK. A CC1101 on the header comes in through that comparator too, from B2 (`INPSEL` = 01). If RFID is heard and a module is not, that number is wrong.
3. **A key of 1-Wire,** for which a [compare of the timer](emulator.md#what-our-patches-assume) has to ask DMA. The seventh trial reads the one that is on the contacts for each press of OK. If a DS1990 is not there, ask the comparison for an interrupt in its place, in [`ibutton.rs`](../../firmware/src/signals/ibutton.rs). A blank with the number `01 00 00 00 00 00 00 3D` gets another one there, and no other key is written to.
4. **The light, only when the person says so.** The tenth trial sends at 10, 38 and 56 kHz and at 1 MHz, one signal for each press of OK. An oscilloscope on a photodiode, or a second Flipper that reads raw, has to see the lengths that `made` in [`run.py`](../../scripts/signals-test/run.py) says, each edge within half a wave. After each one, and when Back or Right cuts it, the light is off.
