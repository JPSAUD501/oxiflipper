# Recordings

Oxiflipper knows the remotes and cards that somebody recorded. If it does not recognize yours, or no universal remote turns off your TV, a recording is what helps most. You need no code for that, only the device.

## What must never be in one

An issue and a pull request can be read by anyone, and what was public once stays public.

- **Nothing that opens a door today.** Not the remote of your gate, the key of your car or the badge of your work, not even the ones whose code changes each time. Whoever has the file can send it, or make the badge again. Record a spare one that no receiver knows, one that was taken out of its receiver before, or a card that opens nothing any more.
- **Nothing of somebody else,** and nothing that you only happened to hear.
- **No number of such a thing,** in a photo, a title or the name of the file either. A photo of a badge often shows it.
- **No place.** With a GPS on the header, a `.sub` file says where it was recorded. Take out the lines `Lat` and `Lon`.
- **No key of a maker** and no password.

An infrared remote for a TV, a fan or an air conditioner has no secret: all remotes of its model say the same. One that opens a door does.

Changing a few digits by hand does not make a file safe. It also makes it useless as a recording.

## Record it

**A remote with infrared.** In Remotes, choose Learn, then the kind of remote. That gives the buttons the names of the libraries.

- Tap each button, and do not hold it. A long press makes a long signal, and a universal remote sends all of it.
- A button that no protocol knows is kept as it came. A lamp or the sun can make a known one look like that. To find out, set Hear as to Known only and try again away from them: then the device asks until it knows the button. If it never does, set it back to Automatic.
- An air conditioner gets everything it is set to with each press. Set the remote as the device says, turn it off there, and only then record the press that turns it on. Leave the fan and the vanes on automatic.
- Send each button back, and see that the device obeys.

**A card of 125 kHz.** First try Read a card with each choice of Type. If none knows it, open Card tools, Recordings, Record. Hold the card still at the back for the ten seconds. That gives two files, `.ask.raw` and `.psk.raw`, for the two ways in which cards answer. Both are needed, because nobody knows yet which one yours has. Make a second pair with the card taken away and put back.

**A Sub-GHz signal.** Its frequency comes first. It is often on the back of the remote, and Find in Sub-GHz looks for it. Then choose Record, with that frequency.

- Press the same button three times, shortly, with a second between, about a meter away. Then save it, and do the same for each other button in a file of its own.
- If you see no signal, try the other modulations in Options.

## Write down with it

What the device cannot hear is what makes a recording worth something:

- The maker and the model, as they are on the thing itself, and the country where it was sold.
- For a remote, which button is in which file. For a card, what is printed on it, if that card opens nothing.
- For Sub-GHz, the frequency, the modulation, and how the small switches inside are set, if it has any.
- Whether two presses of one button give the same signal. If they do not, its code changes.
- What the other firmware or another reader says of it, with the name and the version, when you have tried one.
- That you recorded it yourself, or where it comes from and under which license.

Open an [issue](https://github.com/JPSAUD501/oxiflipper/issues) with the files in a `.zip`. What you send becomes a part of this repository, under its GPL 3.0.

## Add a device to a universal remote

The libraries are in [`protocols/infrared/libraries`](../../protocols/infrared/libraries). Each sends one button of many devices, one after the other, so only these names are of use there. Leave out the ones that your remote does not have.

| Library | Buttons |
| --- | --- |
| `tv.ir` | `Power`, `Mute`, `Vol_up`, `Vol_dn`, `Ch_next`, `Ch_prev` |
| `projectors.ir` | `Power`, `Mute`, `Vol_up`, `Vol_dn`, `Play`, `Pause` |
| `audio.ir` | `Power`, `Mute`, `Vol_up`, `Vol_dn`, `Play`, `Pause`, `Next`, `Prev` |
| `bluray_dvd.ir` | `Power`, `Play`, `Pause`, `Fast_fo`, `Fast_ba`, `Ok`, `Eject`, `Subtitle` |
| `fans.ir` | `Power`, `Speed_up`, `Speed_dn`, `Mode`, `Rotate`, `Timer` |
| `leds.ir` | `Power_on`, `Power_off`, `Brightness_up`, `Brightness_dn`, `Red`, `Green`, `Blue`, `White` |
| `monitor.ir` | `POWER`, `SOURCE`, `MENU`, `EXIT` |
| `digital_sign.ir` | `POWER`, `SOURCE`, `PLAY`, `STOP` |
| `ac.ir` | `Off`, `Dh` to dry, `Cool_hi` for the lowest temperature, `Cool_lo` for cooling at 23 °C, `Heat_hi` for the highest temperature, `Heat_lo` for heating at 23 °C |

1. Copy the signals from your `.ir` file to the end of the library, after a line with the maker and the model:

   ```
   # Model: Example TV-100
   #
   name: Power
   type: parsed
   protocol: NEC
   address: 04 00 00 00
   command: 08 00 00 00
   #
   name: Mute
   type: raw
   frequency: 38000
   duty_cycle: 0.330000
   data: 2410 597 1189 599 592 600 1186
   ```

   A `parsed` one is known by its protocol, and the lowest byte of a number is first. A `raw` one has the carrier in hertz, the part of the time in which it is on, and then how many microseconds the light is on, off, on and so on, at most 1,024 times.
2. A button that both plays and pauses is a `Play`. In `projectors.ir`, put `Power` there twice in a row, because most projectors ask for it again before they turn off.
3. Run `cargo libraries tidy`. It takes out what the library had already and says what that was. If all of yours went, the universal remote knew your device.
4. Run `cargo test --package oxiflipper-libraries`. It reads every signal, and fails when one is damaged or there twice.

## How it becomes a test

A test needs a recording and an answer that does not come from us: what is printed on the card, what the switches say, or what another reader made of it. Without that, a test would only prove that our code agrees with itself.

- **Momentum knows it, and we do not, or we say something else.** The recording is a question for [the oracle](../../tools/oracle/README.md). Add it to the signals in [`recorder`](../../tools/oracle/recorder/src), record the answers again, and the tests of that family compare ours with them.
- **Nobody knows it.** The recording goes in a folder `captures` beside the tests of its family, such as `protocols/subghz/tests/captures`, as it came from the device. The test gives it to all the protocols and expects the values that were written down. If there are recordings of two buttons or two cards, use both: one alone fits too many wrong guesses.
- **A protocol comes with both directions.** What it sends is heard again as the same code, also when all lengths are a little off, and what another protocol knows stays with that one.

Keep the shortest piece that still says it, and cut only between two presses.
