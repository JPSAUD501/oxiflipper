# The oracle

Momentum's own C, built for a computer, as the judge of our protocols. Someone asks it what a signal means or how a
message is sent, and it answers what a Flipper with Momentum would. It is never part of the firmware.

The answers that our tests need are recorded in [`crates/golden/recorded`](../../crates/golden/recorded). So `cargo test`
needs neither C nor Momentum. Only someone who wants new answers builds this.

## Use it

On Linux with gcc:

```sh
tools/oracle/fetch.sh           # once: Momentum and its libraries at their pinned commits, in target/oracle
make -C tools/oracle -j8        # builds target/oracle/oracle
make -C tools/oracle -j8 record # asks everything again and writes the recorded files
make -C tools/oracle -j8 record AREAS="infrared format"
```

It reads one request per line and answers each with one line of JSON:

```sh
$ echo 'infrared encode NEC 0x4 0x8' | target/oracle/oracle
{"frames":[[-110000,9000,-4500,560,-560,560,-560,560,-1690, ...
```

A pulse is a number of microseconds: positive while the signal is there, negative while it is not. A `"quoted"` word takes
the escapes `\n \r \t \" \\ \xNN`, and `@path` is the content of a file.

| Request | Answer |
| --- | --- |
| `infrared decode PULSES...` | the messages heard |
| `infrared encode NAME ADDRESS COMMAND [FRAMES] [PRESSES]` | what is sent while the key is held, after that many presses |
| `infrared protocols` | the size, carrier and least number of frames of each protocol |
| `infrared file FILE` | what an `.ir` file holds, and how it is saved again |
| `lfrfid decode ASK\|PSK PULSES...` | the cards heard, as the worker listens |
| `lfrfid encode NAME DATA STEPS` | what a card sends, in cycles of the field (8 microseconds each) |
| `lfrfid show NAME DATA [imperial]` | the texts that a person reads |
| `lfrfid write NAME DATA` | the words that go into a blank T5577 and a blank EM4305 |
| `lfrfid protocols`, `lfrfid file FILE` | as for infrared, with `.rfid` files |
| `subghz decode all\|NAME PULSES...` | the messages heard: the texts a person reads and the file it is saved as |
| `subghz encode FILE [KEY]` | what a `.sub` file sends, and the file after it. A key of 1 to 4 is Up, Down, Left, Right |
| `subghz show FILE` | what a person reads after opening it, and the file that saves it again |
| `subghz create NAME SERIAL BUTTON COUNTER [SEED] [MAKER]` | the file of a new remote |
| `subghz keeloq DATA KEY SEED` | the cipher, and the key of one remote for each way of learning |
| `subghz protocols`, `subghz keys` | the protocols of the firmware, in order, and our made-up keys |
| `badusb run usb\|bluetooth LAYOUT SCRIPT EVENTS...` | what a script types: each report with its time, and how it ended. An empty layout is the built-in one. An event is `500:ok`, `pause`, `connect`, `disconnect` or `lamps=1` |
| `badusb describe usb\|bluetooth` | how the keyboard describes itself to a computer |
| `format file\|buffered FILE STEPS...` | what each step answers, and the file after them. A step has the name of a function of `flipper_format.h` without its prefix, then the key and the values |

An answer can also have:

- `crash` and `at`: Momentum stopped the device there, or took more than 20 seconds.
- `asserts`: a `furi_assert` that does not hold. The firmware people install leaves these checks out and goes on, so the
  oracle does too.
- `undefined`: a place where C does not say what comes out, such as a shift by 32. ARM and x86 differ there, so the answer
  is not to be trusted. The recorder never records one.

## Recorded files

A line `[name]` starts a case, and `key: value` lines follow. A key can be there more than once. Read them with
[`oxiflipper-golden`](../../crates/golden/src/lib.rs). Pulses are written one by one, or as the different values, a slash,
and one digit per pulse that says which value it is.

- **`infrared/protocols`**: what the names say. `frames` is how many are sent at least for one press.
- **`infrared/encode`**: the name is the message. `frame` is what one press sends, with the silence before it. `held` is
  there when a held key sends something else: the second frame, and then the third, which goes on for as long as the key is
  held. `next_press` is there when the next press differs. `heard` is there when Momentum hears something else than what it
  sent.
- **`infrared/decode`**: the messages heard in `pulses`, in order, or none. A signal comes from Momentum's tests, from its
  universal remotes, or is a frame of ours that was stretched (`at 90 percent`) or whose marks are longer or shorter
  (`with marks +100`).
- **`infrared/files`**: the signals read until the end or the first `error`, and the file that saves them again.
- **`lfrfid/protocols`**: the size of the data in bytes, how a reader listens (`ask`, `psk`), and how many times in a row a
  card has to be heard again to be believed (`rereads`).
- **`lfrfid/cards`**: what each card sends, in cycles of the field. `round` goes on for ever. `first_round` is for a card
  that changes its frequency: every bit once from a fresh start, because the oscillator does not start the next round
  where it started this one. Then the texts, `t5577` blocks from 0, and `em4305` words by number. `corrected` is the data
  that Momentum writes instead. `heard` is there when Momentum hears something else than what it sent.
- **`lfrfid/decode`**: the `pulses` of a round, in microseconds, went in `rounds` times. Each `heard` is one time that a card
  was recognized. They are computed from what a card sends, and not captured. For a PSK card they are the phase, which is
  what a reader gives.
- **`lfrfid/files`**: the card in the file or `none`, and the file that saves it again. A space in a name is written `_`,
  except inside of files.
- **`subghz/protocols`**: in the order in which they listen. The first one that knows a signal takes it, and all start again.
- **`subghz/keys`**: the keys of makers, **all made up by us**. They open nothing. Real ones are not here and must not come
  here. A real name is there when Momentum treats that name in a way of its own. The tables of Nice FloR-S and Alutech AT-4N
  are made up too, in [`src/subghz.c`](src/subghz.c), so the serial and the counter of a real capture come out wrong, and
  those of a remote we made come out right.
- **`subghz/keeloq`**: the name is the data, the key and the seed.
- **`subghz/captures`**: a message in one of Momentum's captures, cut to the shortest piece that still says it. `brief` is
  its line in the list of what was heard. `file` starts at the line `Protocol`: what comes before is always the same.
- **`subghz/encode`**: what a remote sends for one press: `before`, then `rounds` times `round`, then `end`. `after` is the
  file when sending changed it, which is how a rolling code goes on. `text` is what a person reads before that, and
  `heard_text` what Momentum reads in the signal. `heard` is there when it is not the file. `heard_at_percent` says how much
  shorter or longer all pulses can be, in steps of 4. `up`, `down`, `left` and `right` are the file after another button.
- **`subghz/files`**: what Momentum takes for a good file.
- **`badusb/describe`**: the descriptors by cable, and what a computer reads by Bluetooth. The `address` is as the radio
  has it, last byte first.
- **`badusb/identity`**: who the device says it is after the first line of a script.
- **`badusb/layouts`**: a `.kl` file, every character that it has a key for, and what `STRING` types for them.
- **`badusb/demos`**, **`badusb/commands`**: what a script types. Each word of `typed` is a report without the zeros at its
  end, by Bluetooth too with its number first: 1 for keys, 2 for the mouse, 3 for media. `+100` is a time in milliseconds
  that goes by. A report that repeats the last one of its number is left out. An `event` has its time from the start of
  the script. `line` and `error` count lines as Momentum does, without the empty ones.
- **`format/steps`**: each `step`, its `answer`, and the file `after` them when it changed.

They were made by GPL-3.0 code out of GPL-3.0 captures, and are GPL-3.0 as we are.

## What makes it answer as a Flipper

- 32 bits, unsigned `char`, short enums and floats that never become doubles.
- Memory that starts as zeros, and Momentum's own `printf`, which rounds in its own way.
- Each request has a process of its own, so none sees what another one left.

Bad KB is the one worker that is here, with [a clock](shim/worker.c) that only goes by while it waits, and [a
computer](shim/computer.c) that takes each report at once. So the times are those that the script asks for, and not how
fast a real computer listens. It never answers `SET_REPORT`, because the interface refuses it.

What it does not have: the other workers, raw `.sub` files as they are sent, the sensors that Momentum compiles and leaves out of
its list (weather, TPMS, POCSAG), the radios and anything that waits. ARM can join a multiplication and an addition of
floats into one step with one rounding, and x86 does not, so the last digit of a float can differ. `strtof` is glibc's.

To add a library, list its files in the [`Makefile`](Makefile), an area in [`src`](src) and its questions in
[`recorder`](recorder/src). A call to the hardware does not link until someone decides in [`shim`](shim) what it does.

## Where Momentum looks wrong

Each has an input that shows it. We decide case by case whether to do the same.

### Infrared

- **RC5X loses the highest bit of a command.** It says that a command has 7 bits, and sends and hears 6.
  `infrared encode RC5X 0x1F 0x7F` is heard as `0x3F`.
- **A signal without a command takes the one of the signal after it.** The search for `command` does not stop at the next
  `name`. The case `no command` of `infrared/files` reads two signals as one, `NEC 0x4 0x2`, that nobody wrote.
- **One bad signal hides all that come after it.** A protocol that is not known ends the list, as in the case
  `a protocol that nobody knows`.
- **`repeat` is not set for a signal that comes from a file.** `infrared_signal_read_message` leaves what was in memory.
  Only the command line shows that field, so it does no harm today.

### 125 kHz cards

- **A 32-bit Radio Key is sent with another facility code.** `protocol_securakey_encoder_start` takes the low 7 bits of
  the code from bit 3 of the data, and they are at bit 9. The card `02652DAB16E0` (code 613) goes out, and into a blank
  card, as `02092DAB16E0` (code 521).
- **An IoProxXSF card with many ones in a row is not heard.** The reader counts 6 waves per bit where there are 6.4, so it
  finds one bit too many in a run of 11 or 12. `0100FF80` and `0101FFF0` are such cards. The parts of the card are
  separated by a one, which joins them.

### Sub-GHz

- **KeeLoq remotes of two ways of learning never change their code.** Those of types 7 and 8 (magic serial 2 and 3) are heard
  and shown well, but `subghz_protocol_keeloq_gen_data` has no case for them. It sends the code that it heard once more,
  which a receiver takes for a copy. See `KeeLoq of Test_Serial_2`: there is no `after`. A new one gets a key of zeros.
- **A new Phoenix V2 remote loses the last digit of its serial.** The app takes 8 digits, and the signal has room for 7.
  `0x1A345678` is shown on the screen, and `0x1A345670` goes out.
- **Some protocols do not hear their own signal when it is 4 percent off.** Marantec24 needs it no longer, Feron and Nero
  Sketch no shorter (`heard_at_percent`). Remotes differ by more than that.
- **The command line shows zeros for Hörmann BiSecur.** `get_string` prints fields that only `get_string_brief` works out,
  and `subghz rx` never calls that one. The app does.
- **The lines of a `.sub` file have to be in order.** With `Key` before `Bit` it says that there is no `Key`.

### Bad KB

Our own code does otherwise in all of these. [Its test](../../protocols/badusb/tests/scripts/momentum.rs) has a list of
the cases, with what we type instead.

- **A button of the mouse stays down.** `furi_hal_hid_mouse_release(0)` takes no bit away, so by cable `HOLD LEFTCLICK`
  outlives the script, also when it is stopped. By Bluetooth it does not.
- **A word that nobody knows is typed as its first letter.** `HELLO` types `h`, and `CTRL ALT DEL` types Ctrl+Alt+D. The
  error that it writes for the person is never shown.
- **A command without a value reads its own name.** `STRING` types `TRING`, `HOLD` holds `o`, and `ID 1234:abcd` names the
  device `234` and `abcd`. `MOUSEMOVE 10` reads past the end of the line.
- **Num Lock is key 0x83,** *Locking Num Lock*, which is above the 101 of its own descriptor. So `ALTCHAR` does nothing for
  Num Lock. It also never hears of the lamps, because the interface refuses `SET_REPORT`.
- **F13 to F24 are above 101 too,** so a computer can ignore them.
- **What is held is lost.** With `HOLD SHIFT`, `STRING aBc` types `ABc`, because the Shift of the `B` takes the held one
  with it. `SYSRQ` lets go of everything. `HOLD CTRL SHIFT` holds only Ctrl.
- **`CTRL LEFTCLICK` types Ctrl+L,** and `CTRL +` on an American layout is Ctrl and `=`.
- **A long way of the mouse is cut off.** `MOUSEMOVE 300 -200` moves by 44 and 56. `MOUSEMOVE  10 20`, with two spaces,
  moves by 10 and 10.
- **A seventh key is lost without a word** when six are held and a text is typed.
- **`REPEAT` after a comment repeats the comment,** and one `REPEAT` after another never ends: `a`, `REPEAT 2`, `REPEAT 1`.
- **`SYSRQ` takes the key from the layout.** Linux knows it by its place, so `SYSRQ b` is another request on other
  layouts.
- **A script from Windows has `\r` in its Bluetooth name,** and one that starts with a byte order mark loses its first line.
- **The names of an `ID` are what follows the first space of the line.** `ID 1234: abcd Maker:Product` names the maker
  `abcd Maker`, and with two spaces before `Maker` there are no names. A tab or a space too many elsewhere does the like.
- **Each byte of a USB name is a letter,** so `ID 1234:abcd Câmera:X`, written in UTF-8, is `CÃ¢mera` to the computer.
- **A letter that is not typed takes time.** With `STRING_DELAY 50`, `STRING aéb` waits twice for the `é`, once for each
  byte.
- **Held keys stay down in a pause.**

In these, Momentum takes what our own code does not:

- **A command that needs more than 128 bytes of its line,** such as `DELAY` with 200 zeros before the number. What only
  follows a command can have any length, and so can a text.
- **An identity whose numbers have a sign or more than four digits,** not counting zeros before them. Momentum keeps the
  last four of `ID 12345:abcde`. Of a USB name that is not UTF-8, we say what comes before the first wrong byte.

### Flipper Format

- **A buffered file ends too early after a write.** `buffered_file_stream_eof` compares the size of its cache with a
  yes or no (`size >= at_end`), so it says "the end" while anything waits to be written. With
  `"A: 1\nB: 22222\nC: 3\n"`, after `read_uint32 A 1` and `write_uint32 X 7`, `read_uint32 C 1` finds nothing. The same
  steps with `format file` give 3.
- **A new key is glued to a last line that has no end.** `insert_or_update_uint32 C 3` in `"A: 1\nB: 2"` leaves
  `B: 2C: 3`, and loses C.
- **An empty value takes the next line.** In `"B:\nC: x\n"`, `read_string B` gives `C: x`. With no space after the colon,
  the first letter is lost: `Filetype:Flipper test` is read as `lipper test`.
- **Numbers are read halfway.** `5x` is 5, `1.5` is 1 and `0x10` is 10.
- **`realloc` reads past the end of the old block when it grows.** `furi/core/memmgr.c` copies as many bytes as the new
  size. Seen in the source: the oracle does not check memory.
