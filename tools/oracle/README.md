# The oracle

Momentum's own C, built for a computer, as the judge of our protocols. Someone asks it what a signal means or how a
message is sent, and it answers what a Flipper with Momentum would. It is never part of the firmware. Momentum's captures
alone say too little: many come without the values in them, and 20 of the 25 protocols of 125 kHz cards have none.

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
| `lfrfid burn CHIP HOW... [WORD VALUE]...` | the words of a blank card after the app wrote it, and what the field did, in cycles of 8 microseconds. A chip is `t5577` or `em4305`. How is `write NAME DATA`, `write-with-password HEX NAME DATA`, `set-password HEX NAME DATA` or `clear HEX`. The words are what the card has before |
| `lfrfid protocols`, `lfrfid file FILE` | as for infrared, with `.rfid` files |
| `lfrfid_tools t5577 PAGE MASK PASSWORD BLOCKS...` | the field while the blocks of the mask are written. A password of `""` is none |
| `lfrfid_tools em4305 MASK WORDS...` | the same for an EM4305 |
| `lfrfid_tools settings` | the bits of each setting of both chips |
| `lfrfid_tools open_raw FILE` | what a recording (`.ask.raw`, `.psk.raw`) has: each time that the signal is high, and that with the low one after it |
| `lfrfid_tools save_raw FREQUENCY WAVES...` | a recording of those |
| `library codes` | what goes to a terminal for each color, move of the cursor and the like. A move is by 3, and a place is row 3 and column 14 |
| `library digest 8\|8-reflected\|16 GENERATOR KEY BYTES` | the sum with a key for each bit that some sensors send |
| `library spread left\|right COUNT LENGTH BYTES` | so many bits as pulses. On the right, the last bit is the last one of its byte |
| `library manchester HALF BITS` | bits, written as 0 and 1, in a Manchester code |
| `library join PULSES...`, `library filter SHORTEST PULSES...` | the pulses with those of the same level joined, two at a time as a timer gives them, and as the worker of the radio does it with those that are too short |
| `library keys BYTES...` | the keys that a terminal sent, each as its modifiers and its code. After each word nothing comes for a moment |
| `subghz decode all\|NAME PULSES...` | the messages heard: the texts a person reads and the file it is saved as. `"Schrader GG4"` and `POCSAG` are only heard by name, because Momentum leaves them out of its table |
| `subghz encode FILE [KEY [STEP]]` | what a `.sub` file sends while the key is held, and the file after it. A key of 0 to 4 is OK, Up, Down, Left, Right. The step is how far a counter goes, 1 if nobody says |
| `subghz show FILE` | what a person reads after opening it, and the file that saves it again |
| `subghz weather decode all\|NAME PULSES...`, `subghz weather show FILE` | the same for the weather sensors that the firmware has the code of and does not listen for |
| `subghz create NAME SERIAL BUTTON COUNTER [SEED] [MAKER]` | the file of a new remote |
| `subghz by-hand NUMBER` | the files of the remotes that "Add manually" makes in one step, when that is the number that chance gives |
| `subghz keeloq DATA KEY SEED` | the cipher, and the key of one remote for each way of learning |
| `subghz use FILE STEPS...` | the same remote, press after press, in one run of the app. A step is a key (`ok`, `up`, `down`, `left`, `right`), `again` to open the file once more, or `counter N`, `mode N`, `step N` |
| `subghz play FILE` | the pulses that a raw `.sub` file sends |
| `subghz capture PULSES...` | the raw file that the app records, and how long its lines are |
| `subghz binraw PULSES...` | what the protocol BinRAW makes of a signal that nobody knows |
| `subghz protocols`, `subghz keys` | the protocols of the firmware, in order, and our made-up keys |
| `subghz-engine settings FILE` | the frequencies, those to hop through and the presets, with this `setting_user` file |
| `subghz-engine last-settings FILE PRESETS` | the file with the last settings, read and saved again, when there are that many presets |
| `subghz-engine start FREQUENCY LATITUDE LONGITUDE PRESET [REGISTERS]` | the file of a code that was heard so. A latitude of `nan` is none |
| `subghz-engine record PULSES...` | the file of a raw recording |
| `subghz-engine bin-raw WORDS...` | the BinRAW files found in a signal. A word is a pulse, or how loud it is in dBm from then on: `r-75.5` |
| `badusb run usb\|bluetooth LAYOUT SCRIPT EVENTS...` | what a script types: each report with its time, and how it ended. An empty layout is the built-in one. An event is `500:ok`, `pause`, `connect`, `disconnect` or `lamps=1` |
| `badusb press usb\|bluetooth STEPS...` | the report after each `press`, `release`, `press_media`, `release_media`, `press_mouse`, `release_mouse`, `move X Y` or `scroll N` |
| `badusb describe usb\|bluetooth` | how the keyboard describes itself to a computer |
| `nfc file FILE` | the card in an `.nfc` file, the file that saves it again, and if that one opens as the same card |
| `nfc blanks`, `nfc blank NAME` | the blank cards that the app offers, with a made-up UID |
| `nfc parse KIND BYTES` | what is kept of a card's answer. A kind is `ats`, `iso15693_system_info`, `desfire_key_settings` or `desfire_file_settings` |
| `nfc crc KIND BYTES` | the two bytes that go after them. A kind is `iso14443a`, `iso14443b`, `iso13239`, `picopass` or `felica` |
| `nfc crypto1 KEY UID NT NR FRAME [nested]` | the login of a MIFARE Classic reader, and one more frame |
| `nfc nonce NONCE STEPS` | the nonce that comes that many steps later, and if it is one of the weak ones |
| `nfc access BLOCK BITS` | what each key of a MIFARE Classic may do with a block |
| `nfc version BYTES` | which Ultralight or NTAG answers that to GET_VERSION |
| `nfc terms KIND BYTES` | how one may talk to a card. A kind is `ats`, or `atqb` for the three bytes that say it there |
| `nfc slix` | what each model of a SLIX can do |
| `nfc felica KEY CHALLENGE COUNTER BLOCKS DATA` | the session key and the signatures of a FeliCa Lite-S |
| `nfc read PROTOCOL [OPTIONS] card FILE` | how the app reads a card that Momentum itself plays: each frame, and the card it ends with. The options are `write FILE`, `dictionary KEYS` and `password HEX\|amiibo\|xiaomi\|tonie` |
| `nfc read PROTOCOL [OPTIONS] answers ANSWERS...` | the same, with a card whose answers come with the request, in order |
| `nfc scan card FILE`, `nfc scan answers ANSWERS...` | which protocols the app finds |
| `nfc emulate FILE FRAMES...` | what a Flipper that plays the card answers to each frame, and the card after them |
| `nfc describe FILE` | what the plugins read out of a card for a person: NDEF, a balance, a number |
| `ibutton file TEXT` | the key in an `.ibtn` file, what a person reads, and the file that saves it again |
| `ibutton read KIND ROM [MEMORY]` | the key that the app reads. A kind is `ds1990`, `ds1992`, `ds1996`, `ds1971`, or a blank one: `rw1990.1`, `rw1990.2`, `tm01`, `tm2004` |
| `ibutton write id\|copy FILE KIND ROM [MEMORY]` | what is on that key after the app wrote the file to it |
| `ibutton emulate FILE STEPS...` | what a reader hears from a Flipper that plays the key. A step is `reset`, `write HEX`, `read COUNT`, `search ROM`, `wait MICROSECONDS`, `fast` or `slow` |
| `ibutton slots SLOTS... key KIND ROM [MEMORY]` | what a reader of ours sees on that key, one digit for each slot, and the key after them. A slot is `LOW/LOOK/REST` in microseconds, or `LOW/-/REST` when nobody looks |
| `ibutton encode FILE STEPS`, `ibutton decode CYCLES...` | the signal of a Cyfral or a Metakom, in cycles of the processor, 64 in a microsecond |
| `nfc-base ask a\|b DO,DO,... ANSWERS...` | what Momentum's reader says to a card that answers so, and what it makes of it. It can `choose`, get the `ats`, `send=BYTES`, send a part with `more=BYTES`, `wait=BYTES` for a card that asks for time, ask for its `presence`, `deselect` and `halt`. An answer is `BYTES`, `+BYTES` with the checksum added, `-` for silence or `!` for a broken one |
| `nfc-base card FILE FRAMES...` | what the emulated card of a file says to each frame. An app answers each command with the command and `9000` |
| `nfc-ultralight card FILE FRAMES...` | what the emulated Ultralight, NTAG or Type 4 Tag of a file says to each frame, or to each whole command, and the file after it. `wake` is being chosen, and `off` is the field that goes away |
| `nfc-ultralight ultralight read\|keys CARD SECRETS ANSWERS...` | what Momentum's reader asks, and the file it makes of the answers. A secret is a password or a key, and `-` is none. `.` in the answers, or none at all, lets Momentum's own card answer, which is `CARD`. With `-` there is no card |
| `nfc-ultralight ultralight write CARD FILE ANSWERS...` | the same for writing a file, and what is on the card then |
| `nfc-ultralight type4 read\|version CARD ANSWERS...`, `nfc-ultralight type4 write CARD FILE ANSWERS...` | the same for a Type 4 Tag, in whole commands. `version` is how an NTAG 4xx is read |
| `nfc-ultralight password amiibo\|xiaomi UID` | the password that the maker gives to a tag with that number |
| `nfc-ultralight ndef FILE` | what a person reads about the NDEF messages in a card file |
| `nfc-felica read felica\|iso15693\|slix SECRET ANSWERS...` | the whole reading of a card that answers so, and the file of it. A secret is the key of a Lite, the passwords of a SLIX, or `-` |
| `nfc-felica card FILE FRAMES...` | what the emulated FeliCa, ISO15693 or SLIX card of a file says to each frame, and the file after it. `end` is the end of a frame alone, and `off` a field that goes away |
| `nfc-chip SUPPLY STEPS...` | what the driver of the NFC chip tells it. The supply is what the chip measures, in steps of 23.4 mV. A step is `init`, `wake`, `rest`, `watch`, `unwatch`, `reset`, `field`, `stop`, `sleep`, `idle`, `chosen`, `reqa`, `wupa`, `start-only`, `reader=a`, `card=v`, `ask=BYTES`, `ask-number=BYTES`, `hear=BYTES`, `answer=BYTES`, or one of [these](src/nfc_chip.c) with a parity of its own |
| `console CARD WORDS...` | what comes out of the cable by itself, and then after each word that a terminal or a program sends, and what the device did. The card is a file of `crates/storage/tests/files/cards` |
| `nfc-desfire read KIND ANSWERS...` | what Momentum's whole reader says to a card that answers so, if the app takes it for read, and the file that it saves. A kind is `desfire`, `emv` or `st25tb`. A question that has no answer yet gets silence, so whoever plays the card asks again with one answer more each time |
| `nfc-desfire find KIND ANSWERS...` | the same for its scan: if it takes the card for one of this kind |
| `nfc-desfire write BLOCK BYTES ANSWERS...` | how it writes a block of an ST25TB |
| `nfc-cards name application\|country\|currency LIST CODE` | the name that the app has for a number on a bank card, out of that list |
| `cc1101 run inside\|module\|amplifier\|other-select STEPS...` | what the driver of the Sub-GHz chip does to it and to its pins. The steps are at the top of [`src/cc1101.c`](src/cc1101.c) |
| `cc1101 check inside\|module REGION EXTENDED BYPASS HERTZ...` | whether it may send there, with the number of the region that the factory wrote and the two settings |
| `cc1101 real HERTZ...`, `cc1101 strength` | what the chip is really tuned to, and the dBm of each byte that it can say |
| `u2f talk CERTIFICATE CERTIFICATE_KEY KEY COUNTER EVENTS...` | what the security key answers with these files on the card, and the files after it. An empty word is a file that is not there. An event is `500:ok`, or `500:00000001...` for a packet, where the zeros at its end can be left out |
| `u2f describe` | how the security key describes itself to a computer |
| `ccid talk EVENTS...` | what the reader with a smart card in it, and the card of the app `ccid_test`, answer. An event is `3:insert`, `3:remove`, or `3:62000000...` for a packet, where the number is only its time |
| `ccid describe` | how the reader describes itself to a computer, and the requests of its class that it answers |
| `expansion talk opens\|refuses TAKES EVENTS...` | what the Flipper does with a module on the header, from the moment in which its port is open. A session opens or is refused, and takes that many bytes, or all with -1. An event is `500:in:0101` for bytes of the module, `500:noise`, or `500:say:0A..` for what the session says |
| `expansion settings FILE` | the port that the person chose |
| `gps hear LINES` | what is known after these lines of a receiver |
| `gps line LINE` | what is in a line of any kind, also of those that the app does not look at. Numbers with a point are in millionths |
| `gps way LATITUDE LONGITUDE LATITUDE LONGITUDE` | the text about the way from the second place, where the Flipper is, to the first one |
| `bluetooth profile serial COLOR BRANCH` | what the device tells the radio about itself for the phone apps. A color is 0 to 3: unknown, black, white, transparent |
| `bluetooth profile remote NAME` | the same as the remote. An empty name is the usual one |
| `bluetooth pairing METHOD KEEPS` | the same with a way to pair: 0 is none, 1 shows a code, 2 compares codes |
| `bluetooth serial SIZE EVENTS...` | the serial service with a buffer of that size. An event is `phone:200` for bytes that come, `read` when the device took all, `send:200`, `open`, `close`, or `session:00` for what the phone writes |
| `bluetooth battery PERCENT CHARGING` | the two values of the battery |
| `bluetooth beacon LEAST MOST POWER DATA` | a beacon, with its times in milliseconds and its power as a step of the radio |
| `bluetooth keys FILE`, `bluetooth keep DEVICES` | the pairings in a `.bt.keys` file, in hex, and the file of new ones |
| `bluetooth settings FILE`, `bluetooth switch ON` | the same for `.bt.settings` |
| `findmy state PERCENT FILE` | the tag in a state file, what is sent with a battery that full, and the file that saves it again |
| `findmy import nrf\|haystack NETWORK PATH FILE` | the tag in a file of another app. A network is 0 to 2: Apple, Samsung, Tile |
| `packs picture WIDTH HEIGHT FILE`, `packs squeeze BYTES` | the rows of a picture, and what the firmware packs these bytes to |
| `packs icons file PATH BYTES...` | the icon `still` and the one that moves, `moving`, as a pack with these files replaces them |
| `packs slides FILE` | the pictures of a slideshow |
| `packs letters NAME FILE TEXT` | the display with that text in the letters of the file, and its measures. The name is that of the file in a pack, such as `Primary` |
| `packs home file PATH BYTES... SETTINGS... start EVENTS...` | what the home screen shows, with the time of each change. A setting is a word and its value: `pack`, `speed`, `stay`, `all`, `butthurt`, `level`, `letter`, `tired`, `chance` or `card fine\|missing\|broken`. An event is `wait MS`, `key`, `right`, `check`, `next`, `leave`, `return`, or a setting again |
| `old-settings KIND [FILE]` | what Momentum's settings are with that file on the card, by its own names, and the file that it saves of them. With no `FILE` there is none. A kind is `keys`, `bluetooth`, `modules`, `notification`, `desktop`, `power`, `infrared`, `backlight`, `momentum`, `name`, `radio-limits`, `badusb` or `remote` |
| `toolbox sums BYTES` | the MD5 and the CRC-32 of a file |
| `toolbox squeeze WINDOW AHEAD BYTES` | what the packer makes, with the two sizes of heatshrink in bits |
| `toolbox stream gzip\|heatshrink [WINDOW AHEAD] FILE STEPS...` | what comes out of a packed stream. A step is `read COUNT`, `seek PLACE` or `rewind` |
| `toolbox tar STEPS...` | an archive. A step is `folder NAME` or `file NAME BYTES` |
| `toolbox untar PATH FILE NAMES...` | what is in the archive with that path, and the bytes of these files |
| `toolbox varint NUMBER`, `toolbox unvarint BYTES` | a number with seven bits in each byte, without a sign and with one |
| `toolbox without BITS LENGTH EVERY` | the bits, without every so many of them |
| `toolbox color ONE TWO THREE` | the hue, strength and level of a color, and the color of three such numbers |
| `toolbox note NAME` | the frequency of a note |
| `toolbox duration TEXT`, `toolbox quoted TEXT` | how the arguments of a command are read |
| `toolbox name WORD before\|after YEAR MONTH DAY HOUR MINUTE SECOND` | the name of a new file, with that word before or after the date |
| `format file\|buffered FILE STEPS...` | what each step answers, and the file after them. A step has the name of a function of `flipper_format.h` without its prefix, then the key and the values |

A frame of NFC is hex with its CRC. `/7` after it says how many bits it has, and `:0110` is a parity bit for each byte, where
the protocol chose them itself. In ISO15693, `SOF` and `EOF` are only the start and only the end of a frame. A card can also
answer `silence`, `incomplete` (only the start of a frame came) or `bad-format` (what came is no frame). Among the frames of
`nfc emulate`, `off` takes the field away for a moment.

An answer can also have:

- `refused`: the request is wrong, such as an address that the protocol has no room for. The oracle cuts nothing to fit.
  Momentum itself does, and `subghz create` shows that: button 0x12 of a new KeeLoq becomes 0x2, and counter 0x100041 of a
  FAAC SLH becomes 0x41.
- `crash` and `at`: Momentum stopped the device there, or took more than 20 seconds.
- `asserts`: a `furi_assert` that does not hold. The firmware people install leaves these checks out and goes on, so the
  oracle does too.
- `undefined`: a place where C does not say what comes out, such as a shift by 32. ARM and x86 differ there, so the answer
  is not to be trusted. The recorder never records one.

## Compare our code with it

```sh
cargo oracle                              # every crate that has something to compare
cargo oracle infrared --times 100000      # one of them, with that many inputs
cargo oracle --seed 7                     # other inputs. The same number gives the same ones
```

Recorded answers only say something about inputs that somebody thought of. `cargo oracle` makes inputs, damaged ones too,
asks both, and prints each difference with an input that is as short as it can make it. A crate plugs itself in with a file
`tests/oracle.rs`: [`compare`](compare/src/lib.rs) says how, and [infrared](../../protocols/infrared/tests/oracle.rs) is an
example. It has a list of the differences that we want, each with its reason. Only those that are not on it make the run
fail. An entry that does not look at the answers forgives every mistake in the inputs that it takes. Most of badusb are like
that: those about what a script holds, `REPEAT`, a zero, or a long way of the mouse. Where Momentum crashes, or its C does
not say what comes out, there is nothing to compare, and the run counts it.

`answer_reader` in the same crate lets our own card answer Momentum's reader, frame after frame. For our own reader, ask
`nfc emulate` with the frames so far: the same request always gets the same answers.

To see that a comparison sees something, break our code on purpose and run it. When it finds nothing, its inputs do not
get there, or a difference on the list takes in too much.

[`live`](live) does that for what every NFC card stands on, and for the Ultralight, the NTAG and the Type 4 Tag. It is a
program of its own:

```sh
cargo run --release --package oxiflipper-live -- nfc-base 600 1
cargo run --release --package oxiflipper-live -- nfc-ultralight 100 1
```

The area comes first, then how much to ask, and then a number to start chance from. The program knows each reason to differ
and checks that it is the one. Most are below. Two are choices of ours: our reader asks again where Momentum's gives up, and
we refuse an ATS with more than 64 bytes after its length. In bad air our Ultralight reader has two more: it does not send a
password again when the tag may count the wrong ones, and a question that nobody ever answers is one that the tag does not
know. A difference without a reason is shown with its question, and the program fails.

[Every night](../../.github/workflows/nightly.yml) CI runs `cargo oracle` with 50,000 other inputs for each comparison, and
records everything again with another build. No pull request waits for it.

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
- **`lfrfid/blanks`**: a blank card `before` and `after` the app writes it. `field_cycles` is what the field does for the
  first words: on (positive) and off (negative), in cycles of 8 microseconds.
- **`lfrfid/files`**: the card in the file or `none`, and the file that saves it again. A space in a name is written `_`,
  except inside of files.
- **`lfrfid_tools/t5577`** and **`lfrfid_tools/em4305`**: the name is the place, the data and the password. `field` is for
  how many microseconds the field is on, and below zero for how many it is off.
- **`lfrfid_tools/settings`**: the bits of each setting of a T5577 and an EM4305, in the word that has all of them.
- **`lfrfid_tools/raw`**: the bytes of a recording, and its `waves` until the end or the first error. The writer of these
  files drops the last buffer when a person stops it. In the ones here that buffer is there.
- **`library/digests`**, **`library/pulses`**: the name is the question, as in the table above. `join` keeps the last ones
  to itself, and `filter` starts with the silence before the first one.
- **`library/codes`**: by their names in `cli_ansi.h`.
- **`library/keys`**: `bytes` are those that came at once. A `key` is the sum of its modifiers (2 for Alt, 4 for Ctrl, 8 for
  Meta) and its code: a letter, or 81 to 86 for Left, Right, Up, Down, Home and End, and 00 for one without a name.
- **`subghz/protocols`**: in the order in which they listen. The first one that knows a signal takes it, and all start again.
- **`subghz/keys`**: the keys of makers, **all made up by us**. They open nothing. Real ones are not here and must not come
  here. The real names are all those that `keeloq.c`, `kinggates_stylo_4k.c` and `faac_slh.c` treat in a way of their own,
  but for AN-Motors and HCS101, which have no key. How each one learns is made up too. So are the tables of Nice FloR-S and
  Alutech AT-4N, in [`src/subghz.c`](src/subghz.c): the serial and the counter of a real capture come out wrong, and those of
  a remote we made come out right.
- **`subghz/keeloq`**: the name is the data, the key and the seed.
- **`subghz/captures`**: a message in one of Momentum's captures, cut to the shortest piece that still says it. `brief` is
  its line in the list of what was heard. `file` starts at the line `Protocol`: what comes before is always the same.
  Momentum has no capture of X10, so we made its signals from the description in `x10.c`.
- **`subghz/encode`**: what a remote sends while the key is held: `before`, then `rounds` times `round`, then `end`. When
  the key is let go, the app stops at once, in the middle of a round too, so `rounds` is only the most that it sends. It
  asks for 200 repeats (`subghz_txrx_tx_start`), and in some protocols a repeat has more than one round. Hormann HSM takes
  10 whatever it is asked. The command line and scripts ask for a number of their own. `after` is the file when sending
  changed it, which is how a rolling code goes on. `text` is what a person reads before that, and `heard_text` what
  Momentum reads in the signal. `heard` is there when it is not the file. `heard_later` is what else it hears in the
  same signal, when one that is held can be read as two protocols. `heard_at_percent` says how much shorter or longer
  all pulses can be before nobody hears the remote or another protocol takes it first. Only 60 to 140 was tried, in steps
  of 4, so a range that ends there can go on. `up`, `down`, `left` and `right` are the file while that key is held, where
  it is not the one of OK. When the key is let go, the app puts the first button back (`subghz_scene_transmitter.c`).
- **`subghz/presses`**: how one remote of each protocol goes on. `counter` is the one it starts with, as a person reads
  it, and the others are the counters after each of seven presses. `step` is "Counter Incr." in the radio settings: +1,
  +2 and +3 for everyone, and the others in debug mode, where 65535 is called OVFL and -2147483647 OFEX. `mode` is a
  line `CounterMode` in the file, which does not look at the step. `up` is like `step` with Up in place of OK, where that
  sends a code without a button, to teach a receiver: a FAAC says the last two digits of its counter then. `button` says which button Up, Down, Left and Right
  make of that one, for each button that can be reached from the one in the file. A key that has none sends the first
  button again. A `-` is a message without a button: the programming mode of a FAAC. Without these lines only OK sends.
  KeeLoq has other buttons on the last key for some makers: see `right` in `subghz/encode`.
- **`subghz/uses`**: one remote, press after press. `app` is a step of the table above. `sent` is the key of each code that
  goes out, or its pulses for a protocol that has no key of 64 bits, `text` what the screen says then, and `sent_on_release`
  what still goes out when the key is let go, because the app puts the first button back. `after` is the file when it
  changed. `has_buttons` says whether Up, Down, Left and Right do something.
- **`subghz/raw_played`**: `rest_of_the_file` goes after the line `Protocol: RAW`.
- **`subghz/raw_captured`**: `heard` are the pulses from the radio. `is_the_same` says that the file plays them again.
- **`subghz/binraw`**: Momentum's raw captures without the ones that say something to another protocol. `round` is what the
  saved file sends.
- **`subghz/weather`**: what the weather sensors of the firmware, which it does not listen for, hear in the signals of the
  same names in `apps/weather`, and a `file` as in `subghz/captures`. A case without one is a signal
  that nobody hears. `status` is there when Momentum cannot open the file that it saved, and says why
  (`SubGhzProtocolStatus`).
- **`subghz/files`**: what Momentum takes for a good file.
- **`subghz/tires`**: the first four are messages that a radio heard of a real sensor, from the recordings of rtl_433 that
  [`schrader.golden`](recorder/src/schrader.golden) names, and the others are made up. `sent` is what rtl_433 reads in them,
  or what we put there: the flags, the number, the pressure in pascals and the temperature. `text` and `file` are what
  Momentum hears, `ours` is the file that we write, and `opened` and `saved` what Momentum reads in it and saves again.
- **`subghz/pages`**: the signals of `apps/pocsag`, by the same names, in the decoder that Momentum has in its firmware.
  `opened` and `saved` are what it makes of the file of the app.
- **`subghz-engine/settings`**, **`subghz-engine/last_settings`**: a file, and what Momentum makes of it. A `preset` is its
  registers and its name. The library does not have the presets FM95, FM15k and Pagers: the app adds them after those of
  the file (`subghz.c`).
- **`subghz-engine/starts`**: the whole file of one code, with the preset, the frequency and the place in the name.
- **`subghz-engine/recordings`**: the `pulses` that came, and the file with them. None is shorter than 51 microseconds or
  as long as a second, because Momentum leaves those out.
- **`subghz-engine/bin_raw`**: the captures of `subghz/captures`, cut to 600 pulses, as signals that no protocol knows. The
  radio is quiet, then loud while they come, and quiet again. `sent` is one round of what the file sends. It lacks the last
  pulse when that one runs into the first of the next round. Nothing but `pulses` is there when Momentum finds nothing.
- **`badusb/describe`**: the descriptors by cable, and what a computer reads by Bluetooth. The `address` is as the radio
  has it, last byte first.
- **`badusb/identity`**: who the device says it is after the first line of a script.
- **`badusb/layouts`**: a `.kl` file, every character that it has a key for, and what `STRING` types for them.
- **`badusb/demos`**, **`badusb/commands`**: what a script types. Each word of `typed` is a report without the zeros at its
  end, by Bluetooth too with its number first: 1 for keys, 2 for the mouse, 3 for media. `+100` is a time in milliseconds
  that goes by. A report that repeats the last one of its number is left out. An `event` has its time from the start of
  the script. `line` and `error` count lines as Momentum does, without the empty ones.
- **`nfc/captures`**, **`nfc/files`**: a file and the card in it, or `none`. `saved` starts at the line `Device type`: what
  comes before is always the same. `opened_again` is there when that file gives another card. `short_name` is there when it
  is not the name. The captures are Momentum's, and the others are made up by us.
- **`nfc/blanks`**: the same, for a blank card. The ones with more than 5,000 bytes are left out: they have more zeros.
- **`nfc/answers`**: the kind of answer and its bytes, and the lines of a file that keep it. An ATS comes with the lines of
  ISO14443-3A before it, which are zeros here.
- **`nfc/crypto1`**: the name is the key, the UID, the nonce of the card, the nonce of the reader, and a frame. `nonce` is
  what the card sends in a nested login, `reader` the 8 bytes that the reader sends, `card` the 4 that prove the card. A
  digit of `parity` is the bit that goes after each byte, which is encrypted too. The first case is the example that the
  tool mfkey64 is published with.
- **`nfc/access`**: C1 C2 C3 of the four places of a sector, or of each, and the number of the block. `a` and `b` are the two
  keys. `value` says that Momentum takes it for a block with a value.
- **`nfc/felica`**: the name is the card key, the challenge, the write counter, the blocks and what is in them. `read_mac`
  signs what the card reads out, and `write_mac` a write of the first 16 bytes.
- **`nfc/terms`**: the longest frame, the longest wait in cycles of the field, the bit rates by who talks, and whether a
  block can have an address (NAD) and a number (CID).
- **`nfc/slix`**, **`nfc/crc`**, **`nfc/nonces`**, **`nfc/versions`**: as in the table above.
- **`nfc/radio`**: the times that each protocol gives the chip: how long the field is on before the first question, how
  long the reader waits for an answer, how long between two questions, and how long a card waits before it answers. `fc` is a
  cycle of 13.56 MHz.
- **`nfc/readers`**, **`nfc/made_up_cards`**, **`nfc/bad_answers`**, **`nfc/scans`**: a conversation, with Momentum as the
  reader. `wait` is how long it listens from here on. `app` is what the reader tells the app, or asks it. `field: off` is a
  reset of the card. The cards of the first one are played by Momentum, and `card_file` is what they are.
  Those of `made_up_cards` answer as little as the reader asks. `ends` is `read`, `read in part`, `written`, `failed`, or
  `waits` when it goes on asking.
- **`nfc/emulations`**: the same, with Momentum as the card.
- **`nfc/described`**: a `blank` card of `nfc/blanks` with each line that we `change`, and what a plugin, by its name, tells
  a person about it. We made all these cards up. Every byte that makes no difference to the text was put back, so what is
  left is what the plugin looks at. `\x1B#` starts a bold line, and `\x1B*` one whose letters are all as wide.
- **`nfc/ndef`**: a `message` on a Type 4 Tag, or a `memory` from the first page of data on, on two kinds of card.
- **`ibutton/files`**: `uid`, `details`, `brief` and `error` are the texts of the screens. `after_an_edit` is the number
  once the app has corrected its check.
- **`ibutton/keys`**, **`ibutton/blanks`**, **`ibutton/emulations`**: conversations on the 1-Wire bus with our models of a key
  and of a reader, and what is left on the key.
- **`ibutton/signals`**: `sent` is one round in microseconds, and `after_pulses` how many of them it took to be `heard`.
- **`nfc-base/readers`**, **`nfc-base/cards`**: a conversation, line by line. `reader` is a frame with its checksum, or bytes, a
  slash and the number of bits. After `within` comes how long it waits for the answer, in cycles of the field. `card` is
  the answer, and `did` what the caller gets. `then` is how it ended, or that the card is `asleep`.
- **`nfc-base/files`**: two files as they are saved, whole, and what the names of versions 2 and 3 are called now.
- **`nfc-ultralight/tags`**: a tag of each model, with something on every page. The other files name one of these as their
  `tag`, and `with` is a line of its file that is another one there. So are `after`, and `new` for what is to be written.
- **`nfc-ultralight/cards`**, **`nfc-ultralight/readers`**: conversations as in `nfc-base`, with Momentum's own card in both. A
  `wake` is a card that is chosen, and `off` a field that goes away. `secrets` are the passwords or keys that the reader was
  given.
- **`nfc-ultralight/type-4`**: the same in whole commands, and `goodbye`. The cards of the last three are not Momentum's.
- **`nfc-ultralight/messages`**: what is in the `memory` of a card from an address on, with zeros everywhere else, and the
  `text` that a person reads.
- **`nfc-felica/felica-cards`**, **`nfc-felica/tags`**, **`nfc-felica/slix-tags`**: a conversation as in `nfc-base/cards`, with the
  `file` of the card before it. The cards are made up.
- **`nfc-felica/readings`**: a reading in the same way, the `secret` that the person knew, and the file that is `saved`.
- **`nfc-chip/transfers`**: what `do` made the driver tell the chip. Each `spi` is one transfer, with what it `gives` back.
  The chip only remembers what it is told, says at once that it did it, and starts with the registers of its data sheet.
  `ticks` are the pulses that the driver plays itself, on a clock of 64 MHz. `heard` is what the caller gets, `error` the
  number of a `FuriHalNfcError`. As a card of ISO15693, `hear` has a bit for each place where a pause can be, and as its
  reader one for each half of a bit. The start of the chip is there once, in the first cases.
- **`nfc-desfire/desfire`**, **`nfc-desfire/emv`**, **`nfc-desfire/st25tb`**: made-up cards. `says` is a command and what the
  card answers, in the order in which a reader comes to them, because the same command has another answer in another
  application. To everything else it says what is in `otherwise`, and `-` is a card that leaves then. A `reader` is as in
  `nfc-base`. `found` is what the scan says, and `success` that the app takes the card for read and gets the file in `saved`.
  The numbers of the bank cards start as those of no bank do.
- **`nfc-cards/cards`**: a card made up from what the parser looks at, and what the person sees. `with` is what is other than
  in the `file` before. The rows start with the name of the parser.
- **`nfc-cards/names`**: the names in Momentum's own lists. The files of Metroflip in `apps` come from its own C, by way of
  [`record.py`](../codes/metroflip/record.py).
- **`cc1101/transfers`**: each `event` is what happened next. A line of hex is one time that the chip was selected, and each
  word in it one call to the bus: an address and what is written there, or an order. What is read is written `00`.
  `switch` is the pin of the antenna, `c3` the one of a module's amplifier, `a4` the select pin that is kept high for the
  other chip, `> step` is where a step starts, and `<` the packet that the driver gives. What comes before the first step
  is how the driver starts.
- **`cc1101/rules`**: `answers` has one word for each of the `hertz`.
- **`cc1101/numbers`**: `real` is what the chip is tuned to for each of the `hertz`, and `event` the three registers. `dbm` is
  the strength for a byte of 0, 1 and so on up to 255.
- **`u2f/describe`**: the descriptors by cable.
- **`u2f/talks`**: the files before, with a certificate that we made up, then what happens: `in` is a packet to the key with its
  time in milliseconds, `out` one from it, `agrees` a press of OK while a question is on the screen, and `shown` what the
  app hears of. Zeros at the end of a packet are left out. `key_after` and the like are files that changed. The keys of the
  chip are made up too: 32 times `22` for the one of the factory, and 32 times `11` for the one of the device. Of the 48
  bytes of `Data` Momentum sets 32, and the others are written here as zeros. The files of `files that Oxiflipper made`
  are ours.
- **`ccid/describe`**: the descriptors, and `clocks`, what it says when a computer asks for them. The two other requests of
  the class are refused, so they have no line.
- **`ccid/talks`**: `card` is the card that goes in or out, `in` a whole message of the computer, and `out` one packet back,
  where `nothing` is an empty one. The card is the one of the app `ccid_test`.
- **`console/shell`**, **`console/device`**, **`console/files`**: what a terminal `send`s, and what it was `said`, until nothing
  more comes for a second. `did` is what the device did. The greeting is left out. The facts of the device are made up,
  the same ones as in `crates/device/tests/asked/fake.rs`.
- **`console/messages`**: the same behind `start_rpc_session`, in hex.
- **`expansion/settings`**: `port` is 0 for USART, 1 for LPUART, and more for none.
- **`expansion/talks`**: `in` is what the module sends, with its time in milliseconds, `noise` is something that is no byte,
  and `say` a message of the session. `session` is there when it is refused, or takes only that many bytes. All that
  follows is what Momentum does. `out` is a frame, `speed` the port that goes on at another one, `heard` what the
  session gets, and `end` the time at which it lets go of the port. `made-up` ones do what a module may, and most of them
  have one or two things go wrong on the way.
- **`gps/lines`**: what is known after them. A place that is not known is left out.
- **`gps/reports`**: what is in one `line` of another kind, as in the table above. What the line leaves out is not there, or is
  a zero where Momentum makes it one: the satellites, in the order `number elevation azimuth strength`, and the zone.
- **`gps/ways`**: how far it is and in which direction, as the screen says it.
- **`bluetooth/profile`**, **`bluetooth/pairing`**, **`bluetooth/battery`**, **`bluetooth/beacon`**: each `asked` is one
  thing that Momentum asks of the radio, in order. Numbers of services and texts are as a person reads them, and values
  and addresses as the radio has them. The times are in its units of 0.625 ms. The keys and the address are of the Flipper
  in [`computer.c`](shim/computer.c), whose number in the chip is made up.
- **`bluetooth/serial`**: the `events` as in the table above, and also `received`, when the bytes get to the session, and
  `start over`, when the phone asks for that.
- **`bluetooth/keys`**, **`bluetooth/switch`**: a file that was `read` and what is in it, or the `file` that was made. The
  bytes of the devices are made up: only the second core knows what they mean.
- **`findmy/state`**: the file that was `read` with the battery at so many `percent`, what is in it, what is `asked` of the
  radio, and the `file` after it. The tags are made up.
- **`findmy/import`**: the network that the person had `chosen`, the `name` and the `text` of a file, and the tag in it or
  the `error` that the person reads.
- **`packs/pictures`**, **`packs/slides`**: a `file` and its `rows`, first dot first. **All packs here are made up by us**, and the packed
  ones were packed by the C.
- **`packs/letters`**: a small `font`, the `path` that it has in a pack, a `text` on the display from dot 20 with its line on
  row 40, and the measures.
- **`packs/icons`**: the files of a pack, and for each icon that it replaces the width, the height, the pictures in a second and how many
  there are.
- **`packs/packer`**: the files of a theme `from` its maker, and what the packer turned them `to`. Made by
  [`packer.py`](packer.py), which runs Momentum's own script.
- **`packs/home`**: the files of a card, where `pictures` is a folder and how many it has, then the `script`. Each `shown` is what the home
  screen shows from that millisecond on: the animation, the picture, and the bubble if there is one.
- **`old-settings/*`**: a `file` as it was on the card, in hex when it is not text, what each value `is` after Momentum read it, and
  the file that it `saved` again. The files are made up, from those that it saves itself.
- **`toolbox/sums`**, **`toolbox/bits`**, **`toolbox/varints`**, **`toolbox/names`**: as in the table above.
- **`toolbox/packed`**: a `file` with a stream, and then each `read` of it: the place after it, and the bytes. The first is all of
  it, the second its start after going back there, and the third its second half after leaving out what was between.
- **`toolbox/archives`**: a `file` with its `path`, which says how it is packed, if Momentum reads it `whole`, and then its
  folders and files in order. Those `made by us` come from `crates/archive`.
- **`toolbox/colors`**: three numbers, then their hue, strength and level, and then the color of the three as such numbers.
- **`toolbox/notes`**: the frequency in hundredths of a hertz, and the name. Zero is that it is none.
- **`toolbox/words`**: how long each `duration` is in milliseconds, and the first `word` of a text and the `rest`.
- **`format/steps`**: each `step`, its `answer`, and the file `after` them when it changed.

They were made by GPL-3.0 code out of GPL-3.0 captures, and are GPL-3.0 as we are.

## What makes it answer as a Flipper

- 32 bits, unsigned `char`, short enums and floats that never become doubles.
- Memory that starts as zeros, and Momentum's own `printf`, which rounds in its own way.
- Each request has a process of its own, so none sees what another one left.
- Chance gives 1, 2, 3 and so on, and the clock always says the same.

The Sub-GHz chip is a pretend one, that writes down what it is told and has done it at once. Nothing is on the air.

A thread takes its turn when the one before it [waits](shim/worker.c), and the clock only goes by then. For Bad KB and U2F,
[a computer](shim/computer.c) takes each report at once. So the times are those that the script asks for, and not how
fast a real computer listens. It never answers `SET_REPORT`, because the interface refuses it. [The header](shim/header.c)
gives each byte to the worker of the expansion modules or of the GPS as it comes, and a frame is out at once. A worker that
starts a thread of its own gets [a second one](shim/worker.c), and the two run in turns.

A made-up case has a number, and it is the same each time. `MANY=20000 make -C tools/oracle record AREAS=expansion` makes
more of them, for a test to try once. They do not belong in git.

The command line has all of the shell, the messages, the storage service and FatFs, on a card that is blocks in memory.
[Its threads](console/host.c) take turns, and each goes on until it waits. Only the commands that act on what is there
are in it: not `gpio`, `i2c`, `loader` or `crypto`, nor what unpacks archives. `help` therefore has fewer names.

Bluetooth has no second core here. [`stack.c`](shim/stack.c) stands for it: it writes down what is asked, as a line, and says
yes to all. ST's headers are used as they are, at the commit that Momentum pins, and are not in this repository.

The home screen has [a clock, a card and a battery of its own](src/packs.c). The animations that Momentum keeps inside of the firmware are
pictures of ours there, with the same names. Its choice of an animation can divide by zero. The chip answers 0 and goes on, a computer
stops, so the oracle answers for it. For that, `animation_manager.c` is compiled without two checks of gcc: see the [`Makefile`](Makefile).

C also lets a program read past an array or before a variable is set, and the oracle does not see that. Such an answer
changes with the build. So this has to leave no difference in git:

```sh
make -C tools/oracle -B -j8 record OPTIMIZE=-O0 UNSET=zero
make -C tools/oracle -B -j8 # the usual build again. Without -B, make sees nothing to do
```

### What is a model

Some answers come from Momentum's code and from something that we wrote to stand opposite to it. If that is wrong, so is the
answer, and only a device can say. Each model is only as good as this:

- **The NFC chip** ([`radio.c`](shim/radio.c)) hands frames over without time. We do not use the one of Momentum's unit
  tests, because it only knows UIDs of 7 bytes and drops parities and errors. A frame that is cut and a card that is taken
  away are what the request says they are, and what two cards sound like that answer at once is not in here.
- **A blank T5577 or EM4305** ([`lfrfid_blank.c`](src/lfrfid_blank.c)) reads the bits from the gaps in the field, by the
  datasheets. Assumed: it obeys block 0 as soon as it is written, takes a frame with a password when it asks for none, and
  does not mind how long the field stays on for the programming. An EM4305 that wants a login ignores what is written.
- **An iButton and its reader** ([`ibutton_key.c`](src/ibutton_key.c)) follow the times of the 1-Wire bus. What a TM2004
  says first is assumed, and Momentum does not look at it. `ibutton decode` takes the levels as they are given: how the
  comparator of a Flipper sees a Cyfral or a Metakom is not in here.
- **The sub-GHz app** ([`subghz_use.c`](src/subghz_use.c)) is what `subghz_scene_transmitter.c` and the menu of the signal
  settings do, in our words, around Momentum's encoders.
- **The SD card** gives a file in no time. Momentum has room for 2,048 pulses and starts to read a line when 512 places are
  free, so a longer line may find no place. It waits 100 milliseconds for one, and as long before it sends the first pulse,
  so `subghz play` then loses number 2,049 of the file. It does with 3,000 pulses in lines of 683, 750 or 1,500, and not in
  lines of 600 or 1,000. A Flipper takes a moment to read, so it may not lose it. Momentum itself writes 512 in a line, and
  no recorded case has more.
- **The cipher of the Flipper** ([`hardware.c`](shim/hardware.c)) has made-up keys for U2F, and changes nothing for the
  keystore of sub-GHz.

What it does not have: the other workers, the way a plugin finds out what card it has and asks for its blocks with keys of its own (`verify` and `read`), a
MIFARE Classic in `nfc read`, `emulate` and `describe`, and the radios but for what the Sub-GHz chip and the NFC chip are
told. `nfc-base` calls the functions of the pollers and the listeners one by one, so the order is the one that the request
gives, and not the one of their state machines: `nfc read` and `nfc emulate` have that. `nfc-ultralight` runs those of its
family whole, and leaves out how the card is chosen. `nfc-felica` runs those of its families as they are. There, a search
for any system gets no answer, because the chip of the Flipper answers it and not the program, and the check of a Lite's
memory (CRC_CHECK) is not asked for. And `nfc-chip` has no time and no air: nothing is late, and nobody answers but the
request.

ARM can join a multiplication and an addition of floats into one step with one rounding, and x86 does not, so the last
digit of a float can differ. `strtof` is glibc's.

To add a library, list its files in the [`Makefile`](Makefile), an area in [`src`](src) and its questions in
[`recorder`](recorder/src). A call to the hardware does not link until someone decides in [`shim`](shim) what it does.

## Where Momentum looks wrong

Each has an input that shows it. We decide case by case whether to do the same.

### Infrared

- **A held key of SIRC with many ones is heard once.** `infrared encode SIRC20 0x1FFF 0x7F` with a few frames, given back
  to `infrared decode`, gives one message.
- **So is a held key of many remotes of Pioneer.** It wants more than 26,000 us of silence to hear a code end, and its own
  recordings of remotes have 25,400 to 25,600. `audio 421 Play` of `infrared/decode` has two codes, and `audio 578 Vol_up`
  three.
- **A held key of NEC42ext with 40 ones or more is not heard at all.** The code fills almost all of the 110 ms that it has,
  and leaves less than the 4,000 us that end it. `infrared encode NEC42ext 0x3FFFFFF 0xFFFF 3` shows it. Ours does the
  same: no remote is known that sends such a code.
- **A second code after a broken one of Pioneer can crash the decoder.** The first has 32 bits that do not check, and a long
  pause comes after it. `cargo oracle infrared` finds some in every run.
- **RC5X loses the highest bit of a command.** It says that a command has 7 bits, and sends and hears 6.
  `infrared encode RC5X 0x1F 0x7F` is heard as `0x3F`.
- **A signal without a command takes the one of the signal after it.** The search for `command` does not stop at the next
  `name`. The case `no command` of `infrared/files` reads two signals as one, `NEC 0x4 0x2`, that nobody wrote.
- **One bad signal hides all that come after it.** A protocol that is not known ends the list, as in the case
  `a protocol that nobody knows`.
- **`repeat` is not set for a signal that comes from a file.** `infrared_signal_read_message` leaves what was in memory.
  Only the command line shows that field, so it does no harm today.

### 125 kHz cards

- **"Write and set password" can lock a card with a password that nobody knows.** It writes block 0 first, which turns the
  password on, and block 7 only then. A card that had something in block 7 now wants that as its password, and refuses the
  rest. See `a T5577 with something in block 7 gets a password` in `lfrfid/blanks`. The model decides that block 0 counts at
  once.
- **A 32-bit Radio Key is sent with another facility code.** `protocol_securakey_encoder_start` takes the low 7 bits of
  the code from bit 3 of the data, and they are at bit 9. The card `02652DAB16E0` (code 613) goes out, and into a blank
  card, as `02092DAB16E0` (code 521).
- **An IoProxXSF card with many ones in a row is not heard.** The reader counts 6 waves per bit where there are 6.4, so it
  finds one bit too many in a run of 11 or 12. `0100FF80` and `0101FFF0` are such cards. The parts of the card are
  separated by a one, which joins them.
- **Both parities of a Pyramid card are chance.** `protocol_pyramid_get_parity` counts from a number that nobody set, and
  `protocol_pyramid_add_wiegand_parity` skips 12 bytes where it wants to skip 12 bits, so it reads 9 bytes past its array of
  3. The checksum is over the wrong bit, so Momentum hears the card, but a door that looks at the parity does not have to.
  `lfrfid write Pyramid 1A008564` gave `082A9245` or `082A91A7` as block 4, and the second one is right. This is the one file
  that the [`Makefile`](Makefile) corrects, so the recorded cards have the right parities.
- **The first bit of a Gallagher card is missing on an EM4305.** `protocol_gallagher_write_data` starts one bit too far,
  so what the blank sends is no Gallagher card, and Momentum does not read it back.
- **The digits of most HID cards are wrong.** `protocol_hid_generic_string_cat_protocol_bits` goes on four bits behind the
  first digit, also when that one has fewer. The 42 bits of `5800856402FC` are `1800856402F`, and it shows `100215900BF`.
- **One clean Idteck card in about twenty is read as another.** The decoders that expect the wave in the wrong place count
  nine bits in a clean run of eight or more, so they hear a round of 65. Idteck has no parity, no checksum and no start
  that has to come again, so the wrong number passes, comes first, and is the same in each round. `4944544BA3C2D00E` is
  believed as `4944544BA3C2D007`, and 44 of 999 random ones went the same way.
- **One PAC/Stanley card in 35 is never read.** `protocol_pac_stanley_decoder_feed` takes no pulse beyond 4,000 us. The last
  letter is a checksum, and where it is 0x7E its six ones, its parity, its last bit and the eight ones of the next start are
  one pulse of 4,096 us. `PAC/Stanley FB158F00` is such a card. So were 288 of 10,000 random ones, and none of them was
  heard.
- **Some InstaFob cards are read as a Noralsy card.** `InstaFob 00107060FFFBF3BB` is `Noralsy BB0000000000000000000000`, and
  `InstaFob 00107060777614C9` is `Noralsy BB0A64800000000000000000`, again and again. The decoder of Noralsy looks at twelve
  bits and at sums, and the zeros of an InstaFob add up.
- **A Pyramid card may be heard as an AWID too.** `Pyramid 1AA223EF` gives `AWID 253B2838B000000000` in between, so neither
  comes often enough in a row.
- **Some cards are written well and never found again.** The app compares what it reads with the bytes as they were typed,
  and not all of those reach the card. An AWID of a length that nobody has gets 26 and loses its last six bits, an FDX-A
  gets its parities, a Keri its first bit, and an Idteck and an InstaFob the start that all of them have. Indala26, Paradox,
  Gallagher and Radio Key have bits in the file that the card has no place for. `lfrfid write AWID 5800856402FC31EA7D` gives
  the blocks of `1A00856402FC31EA40`, which Momentum reads, and still says that the card cannot be written.
- **A card that nobody can read is written all the same.** Noralsy, Nexwatch and GProxII have sums that the write does not
  correct. `lfrfid write Noralsy 000000000000000000000000` gives the blocks of a card that Momentum never hears.
- **A write that sets a password cannot be tried again.** `lfrfid_worker_mode_write_and_set_pass_process` sends every block
  with the password 0, first the one that locks the card and last the one that holds the password. From then on the card
  ignores 0, so a block that was lost in between stays lost, however long the app goes on.
- **An InstaFob that gets a password sends it to everybody.** It uses all blocks, and the password replaces the last.
- **A raw recording loses its end, and its header decides how much memory is taken.** `lfrfid_raw_read_worker_thread` stops
  without the buffer that is not full yet, and `lfrfid_raw_file_read_header` allocates as much as the file says.

### Sub-GHz

- **KeeLoq remotes of two ways of learning never change their code.** Those of types 7 and 8 (magic serial 2 and 3) are heard
  and shown well, but `subghz_protocol_keeloq_gen_data` has no case for them. It sends the code that it heard once more,
  which a receiver takes for a copy. See `KeeLoq of Test_Serial_2`: there is no `after`. A new one gets a key of zeros.
- **A KeeLoq maker whose key is stored backwards is heard and then sent with the wrong key.** For a key of type 0, the search
  also tries its bytes in the other order, and does not remember that it had to. See `KeeLoq of Test_Any that learns as 1,
  with the key backwards`: its `after` is the one of the case without that. `star_line.c` has the same lines.
- **Letting go of Up, Down, Left or Right moves the counter two more times in a file with `CounterMode`.** To put the first
  button back, the app sends twice for a moment with a step of 0 (`subghz_scene_transmitter.c`), and the modes do not look
  at the step. `subghz encode FILE 0 0` with the file of `KeeLoq with CounterMode 1` goes from `0041` to `FFFE`. Only the
  modes that keep the counter where it is are safe from that.
- **Counting backwards does not work for FAAC SLH and Hay21, and stops at 0 for most others.** The first two cut the
  step to the size of their counter, so -1 is a large number: see `step -1` in `subghz/presses`.
- **A Princeton file without `Guard_time` stops after 10 repeats, with the key still held.** That is half a second for the
  case `princeton`. The search for `Guard_time` runs to the end of the file, so `Repeat`, which the app adds as the last
  line, is not found any more. `made-up Princeton with its Guard_time` goes on for 200.
- **A new Phoenix V2 remote loses the last digit of its serial.** The app takes 8 digits, and the signal has room for 7.
  `0x1A345678` is shown on the screen, and `0x1A345670` goes out.
- **Some protocols do not hear their own signal when it is 4 percent off.** Marantec24 needs it no longer, Feron and Nero
  Sketch no shorter (`heard_at_percent`). Remotes differ by more than that.
- **An Elplast remote that is 4 percent slow is taken for a BETT.** Both have 18 bits, and BETT listens first. Alone, Elplast
  still hears it. See `heard_at_percent` of `made-up Elplast`.
- **The command line shows zeros for Hörmann BiSecur.** `get_string` prints fields that only `get_string_brief` works out,
  and `subghz rx` never calls that one. The app does.
- **The lines of a `.sub` file have to be in order.** With `Key` before `Bit` it says that there is no `Key`.
- **Letting go of Up on a FAAC SLH sends a code of a remote with serial 0.** The app sends twice to get back from the
  programming message, and the first time the library does not know yet whose remote it is. See `sent_on_release` of
  `Faac SLH` in `subghz/uses`.
- **"Edit counter" sends.** It is a few presses with steps of its own, so the receiver nearby hears two codes that nobody
  asked for (`subghz_scene_signal_settings.c`).
- **An empty line, a comment or a zero ends a raw file early,** and a number that is not one takes the rest of its line with
  it. Pulses over a second become 100 microseconds. See `subghz/raw_played`.
- **A BinRAW can be nothing.** `bett_raw` is saved as 2 bits, and `vauno_en8822c_raw` sends 20 seconds of silence.

### iButton

- **A `.ibtn` file with a protocol that nobody knows crashes the app.** `ibutton_protocols_load` goes on with the number
  "invalid", for which there is no code. `ibutton file` with `Protocol: DS1999` shows it.
- **The number of a DS1992 only goes to a TM2004,** though it is of the same kind as the one of a DS1990. See
  `the id of a DS1992 to a rw1990.1`.
- **A key with memory that a Flipper plays does not answer to its own number,** and cannot be written. A reader that calls it
  with MATCH ROM hears nothing. And a DS1990 that is played answers a search for another key to its end.
- **After a command that it does not know, a played key takes a zero for a reset,** because a zero of 60 microseconds is
  long enough for one at overdrive speed. So it says that it is there while the reader still writes.
- **A copy goes to whatever key is there.** The memory of a DS1992 is written over the start of the one of a DS1996.
- **A Dallas key whose number starts with a zero is not read.** `onewire_host_search` takes that byte for a sign that nothing
  answered: `ibutton read ds1990 000000000000015E`.
- **A Metakom whose parity is wrong is saved and sent, and nobody hears it.**

### The Sub-GHz chip

Our driver does otherwise in all of these, and [its tests](../../crates/cc1101/tests/chip/momentum.rs) have the differences
that show in the chip at the end.

- **Nobody looks if the chip holds the frequency.** `cc1101_calibrate` starts a calibration, and FSCAL1 is never read after
  it. The data sheet's errata has the value that says that it failed.
- **The two presets with packets write a length of 0,** which the data sheet forbids, and `PKTCTRL0` says that the packet
  has its own. See `0600` in `inside, GFSK, receive`. The chip then takes packets that are longer than its memory.
- **A preset from a file can start to send.** `furi_hal_subghz_load_registers` writes any address, and
  `cc1101 run inside custom 350000000000000000000000` sends `35`, the order to go on the air. It needs no permission.
- **The chip inside stays joined to the antenna** after a signal and in sleep: see the last `switch` of
  `inside, AM270, send, sleep`.
- **The frequency analyzer looks for packets.** It leaves `PKTCTRL0` as a reset does, so what looks like the start of a
  packet can stop the chip in the middle of a look.
- **A chip that stops answering stops the device,** with a crash for the one inside. The module's
  `cc1101_ext_set_frequency` waits without end.
- **A module that works is taken for missing.** `subghz_device_cc1101_ext_is_connect` wants a part number that is not 0,
  once the module was started, and 0 is the part number of a CC1101.
- **A packet of 64 bytes is written past the end of its buffer** (`cc1101_write_fifo`). Seen in the source.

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
- **`REPEAT` after a comment repeats the comment,** and after two empty lines it repeats nothing. One `REPEAT` after
  another never ends: `a`, `REPEAT 2`, `REPEAT 1`.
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

And a script that waits for the button of the Flipper cannot be paused in Momentum.

### NFC

- **Locked blocks of an old ISO15693 file are lost.** `iso15693_3_load_security_legacy` copies from the new card to the old
  data, and not the other way. See `ISO15693-3 of version 3, with locked blocks` in `nfc/files`: 1 and 3 are locked, and none
  after it was opened.
- **The access rights that a DESFire file has besides the first are off by one byte.** `mf_desfire_file_settings_parse`
  copies from the byte with their number. `nfc parse desfire_file_settings 008000E02000000211223344` keeps `02 11 22 33`
  where the card said `11 22 33 44`.
- **A DESFire file with `PICC Max Keys: 00` stops the device.** `simple_array_init` does not take a size of zero. Momentum
  writes no such file itself, unless a card says that it has no key.
- **An old MIFARE Classic file loses everything when it is saved again.** With `Data format version: 1` all keys and blocks
  count as not read, so a card that is opened and renamed is written as `??`. See `Mifare Classic of version 2`.
- **Only the first record of a DESFire record file is read.**
- **An emulated ISO15693 card that was told to be quiet stays quiet,** also after the field was off. It says yes to Lock AFI
  and Lock DSFID, and locks nothing.
- **A locked NTAG213 counts as read** with 4 of its 45 pages.
- **A Type 4 Tag or an EMV card that was read and saved does not open as the same card.** See `opened_again`.
- **A SLIX with a wrong password is asked for ever,** and so is an empty field while the app looks for a card.
- **Reading more blocks of an emulated FeliCa than it has reads past the end of them** (`felica_listener_i.c`, line 302).
- **A card of a bus is told by one key.** An Ultralight whose page 4 starts with `45 D9` is an "All-In-One". Momentum's own
  capture of an empty Ultralight 21 is one.
- **A text of NDEF with an accent is shown as hex,** and one whose language has more than two letters starts with the rest of
  the language: `-BROla`. A contact is only shown as one if its kind is `text/vcard`, not `text/x-vCard`, and a card with
  one record that is not understood says nothing at all of the others.
- **An empty block stops the device.** `iso14443_4_layer_decode_response` copies what comes after the first byte, and
  `bit_buffer_copy_right` does not take nothing. `nfc-base ask a choose,ats,send=00A4 0400 DEADBEEF22 +20 +0578807100 +02` is a
  card that does it to the reader, and `+E080 +02` a reader that does it to an emulated card.
- **The rest of a long answer goes to the next command.** The reader does not know that more comes, so it drops the first
  part. See `an answer in two parts` in `nfc-base/readers`: the answer to `01` is the end of the one to `00A4`.
- **A card that asks for time gets 5 seconds, however little it asks for.** `iso14443_4a_poller_send_block_pwt_ext` takes the
  larger of two times where it means the smaller. In type B, a card that asks for time is one that failed.
- **An emulated card does not say its last answer again.** It takes R(NAK) for a question and sends one back, so an answer
  that got lost is lost. See `an answer that was lost` in `nfc-base/cards`. The standard asks for the last block again, or
  for R(ACK) when the last one of the reader did not come. Before there is any, a card that is asked for its last block says
  nothing, and Momentum's sends R(NAK) here too: see `nothing to say again`.
- **An emulated card answers for another one.** It never looks at the number in R(ACK) and R(NAK), so two cards at one reader
  talk at the same time. See `a block for another card`. A bit rate that is offered to another number gets a yes too, when
  the card in the file takes no numbers: see `a bit rate for a card without numbers`, where the number is the right one.
- **An emulated card takes for a block what is none.** The masks for R and S look at two bits each, so `C301` is a goodbye and
  `AFE54690` gets R(NAK). See `what is no block`. The standard has the card stay silent.
- **An emulated card says goodbye with whatever came after it.** See `a goodbye and more`. The answer to a goodbye has nothing
  in it.
- **An emulated card goes to sleep at `5000` while it takes blocks.** That is a command of ISO14443-3, and no block. A card
  that takes blocks leaves with a goodbye only, or without the field.
- **An emulated card forgets the address FE.** `iso14443_4_layer.c` has that number for "no address", so the answer to
  `+06FEF911` comes without it, from a card with `TC(1): 01`.
- **An emulated card gives an app half of a command.** See `a command in two parts`: the first is answered as if it were all.
- **An emulated card agrees to a bit rate and then stays with the old one.** See `a faster bit rate`.
- **A number whose check byte is wrong is believed.** See `a number with a wrong check` in `nfc-base/readers`.
- **Some cards of type B are not chosen.** One that has a byte more in its answer, and one that says how long a chain it
  takes. Both are in `nfc-base/readers`, and in ISO14443-3.
- **A question of more than 31 bytes to a card of ISO15693 stops the device.** The driver codes it into 128 bytes, four for
  each. `nfc-chip 200 init wake reader=v field ask=…` with 32 bytes does it.
- **An emulated card of ISO15693 does not hear a reader that says a byte with each pause.** `zero_found` is never false
  again after the first silence, so the next pause is a mistake. See `one of 256` in `nfc-chip/transfers`. The standard has
  both codings, and a reader can choose.
- **An emulated card of FeliCa works with other settings than the driver wants.** To become one it puts all registers back,
  and what `furi_hal_nfc_init` set is gone: how much the field is loaded, the voltages at which a field is there and is
  gone, and that the chip may get hot. See `a card of FeliCa`.
- **The driver waits for ever for the end of an answer.** `furi_hal_nfc_wait_for_specific_irq` has a limit, and the wait
  between the start and the end of a frame in `nfc_poller_trx_state_machine` has none. ST's library knows of frames so
  damaged that the chip never says that they are over. Seen in the source.
- **What does not fit in a card file goes away without a word.** A byte too many, a word with more than two letters
  (`4FyFD` is `4F`), and all that an ATS says when its `T0` is not there. We say what is wrong and in which line. And the
  lines have to be in order, as in a `.sub` file: with `SAK` before `ATQA` it does not open. Ours does.
- **Block 0 counts as a block with a value.** `nfc access 0 FF0F00`: nobody may write it, and Momentum takes that for a sign
  of a value block.
- **A DESFire that refuses the last question is lost whole.** The reader says `5000` then, which a card that takes blocks does
  not hear, wants to choose it again, and gets no answer: see `records` in `nfc-desfire/desfire`. What any application but
  the last refuses is forgotten without a word, and so are the files that come after it there.
- **The records of a DESFire are never read.** It asks for as many of them as one has bytes, so the card refuses. The one
  that is read is a file with records of one byte, and of that only the newest.
- **Some DESFire cards stop the device.** One with an application without keys, one with an empty file that anybody may read,
  and one that does not tell the settings of a file, which then cannot be saved. `live` makes all three.
- **The second rights of a DESFire file hide its data.** They are read from one byte too early, as above, so nobody sees that
  anyone may read it: see `two applications`.
- **The bank card that is read is the last one of the list,** and not the one that the card wants to be taken first: `two
  applications, the first one first`. When the last one does not open, nothing is read.
- **A bank card that leaves is saved as a whole one:** `a card that leaves` in `nfc-desfire/emv`. So is a card that is none:
  `a card without a list of applications`.
- **What a bank card said is lost on the way to the file.** A name ends at its first space. The tries of the PIN are written
  as four bytes, of which two are the counter of the card (`16973827` is 3 tries and 259 uses). The counters and the payments
  have no line. The profile is lost when it comes without a tag. The reader stops at the record with the number, and after
  that looks only into files 2 and 3 for the name.
- **A card number with 15 digits is not found** when only the second track has it: `a number with 15 digits`. The end of the
  number is looked for in the first half of a byte.
- **The 16th payment of a bank card stops the device.** There is room for 16, and the check comes too early.
- **An ST25TB of a kind that is not known stops the device** (`st25tb_get_type_from_uid`), and one block that does not come
  loses all the others: `a card that leaves after 9 blocks` in `nfc-desfire/st25tb`.
- **Of two ST25TB at once none is read.** It asks all for a name at the same time and has no way to sort them out (read in
  `st25tb_poller_select`).

Of the Ultralight, the NTAG and the Type 4 Tag, where `live` knows each of these as a reason to differ:

- **The emulated Ultralight C says yes to any key.** See the first proof in `Mifare Ultralight C with a list of keys`. The reader
  notices, but whoever only wants to write does not have to. A card whose `AUTH1` only guards writing is guarded from reading
  too.
- **Three questions stop the device, or never end.** AUTHENTICATE to a tag that has no key, with another second byte than 0:
  `wake +1A01` with an NTAG213. FAST_READ of 64 pages or more: `wake +3A0040` with an NTAG215. And any reading of an NTAG that
  shows its number and its counter too near to the end of its pages, where the search for a place goes on for ever.
- **A counter that is full gets no answer,** where a tag says no.
- **A page after the last one is believed.** The check lets one more through, for reading and for writing.
- **An emulated NTAG I2C has things in other places than a real one.** Its registers are on the pages where Momentum's reader
  keeps them, what is written to its fast memory is lost, and its second sector is guarded like the first one. That of a
  Plus 2K hides pages E5 and E6 as if the password were there.
- **A damaged frame sends the emulated tag to sleep,** and one that wakes up can still be in the sector from before.
- **The reader takes four pages at a time and keeps one from an Ultralight C, an NTAG203 and an NTAG I2C,** and gives up at the
  first page that it may not read. It takes the zeros that a tag shows for a password to be one.
- **Three kinds are written only halfway.** The writer has no last step for an Ultralight C, an NTAG203 or an NTAG I2C, so it goes
  on until someone stops it. With one locked page it writes none: `NTAG213 with a locked page, written`.
- **A Type 4 Tag keeps a message that is written in two parts, and not one that starts at the second byte.** `00D6000100` takes
  that byte for the first one of the length, and one byte at the start is taken for four. The length only grows.
- **The locks of a Type 4 Tag do not count,** and an answer of more than 246 bytes that a reader asks for has no room.
- **One bad record hides the whole message.** So do a record in chunks and a Bluetooth device with a name. See `text: none` in
  `nfc-ultralight/messages`. A text whose language has more than two letters starts with the rest of them.
- **A message on a MIFARE Classic 4K after sector 16 is looked for in the first sectors:** `on a MIFARE Classic 4K in sector 17`.

### The command line

[The test](../../crates/device/tests/asked/momentum.rs) has a list of the cases where we chose another answer.

- **A message with an empty name reaches the code as no text at all.** `StatRequest`, `ListRequest`, `InfoRequest` and
  `GetRequest` of a property with nothing in them end the oracle in `string_set_str` or `strcmp`. What a Flipper reads
  at address 0 is not known.
- **`storage write` does not end on an empty line.** Ctrl+C counts only when something waits to be written. If not, it
  goes into the file as a letter, also after exactly 512 of them. See `a text that is not typed`.
- **After `exit` nothing answers** until the cable is pulled out.
- **Files with a name in another language are missing in the messages,** and a program that copies the card does not know.
  `storage list` prints their names in code page 850. See `names in other languages`.
- **Each part of a file that cannot be written gets an answer,** all with the number of the same request. See `the parts
  after an error`.
- **The first byte after the end of a session is lost,** and the prompt waits for it: `console CARD
  "start_rpc_session\r" "\x05\x08\x01\x9A\x01\x00" "date\r"` runs `ate`.
- **`storage info /ext` loses up to 512 KB,** because it divides before it multiplies.
- **The usage of `power 5v` says `power_otg`,** which is no command, and the one of `led` shows only the number when the
  color is wrong.

### FeliCa, ISO15693 and SLIX

Our own code does otherwise in all of these. The tests `momentum.rs` of [FeliCa](../../protocols/felica/tests/momentum.rs),
[ISO15693](../../protocols/iso15693/tests/momentum.rs) and [SLIX](../../protocols/slix/tests/momentum.rs) have the recorded
cases, with what we answer instead, and `live nfc-felica` knows the others. What is right comes from Sony's manual of the
Lite-S and from the datasheets of NXP.

A FeliCa Lite-S:

- **REG is written half.** When one of its two numbers is lower and the other is not, Momentum lowers the one and says yes.
- **The counter counts too much, and warns too early.** The challenge and the login are no writes that stay, and count. The
  warning begins after 4135 writes and not after 10000: `0x1027` has the bytes of `0x2710` in the other order.
- **Its reader takes that warning for a no.** The right key of a card that was written often counts as a wrong one. The same
  happens when the counter is at its end, though the card has proved its key by then.
- **A card that is closed never takes a new key,** also when its configuration allows that with a proof. `SYS_C` can be written,
  and nobody can do that to a real one.
- **A new configuration is not read back** until the field was gone. So a permission that was taken away by mistake seems
  to be there still.
- **MAC, the proof of the older kind, is zeros,** and a question for no block gets silence.
- **CRC_CHECK is read from behind the end of the memory:** `felica_listener_get_block_index` gives 41 where there are 28.
- **It is always in the first time slot,** so two of them at one reader talk at the same time.

An ISO15693 tag:

- **It is quiet the wrong way round.** After STAY QUIET it answers what is asked of everybody, and nothing that is asked of it
  by its number. It also goes quiet when everybody is told to.
- **A search finds it when it should not, and not when it should.** The length of the number is in bits and is taken for bytes,
  it answers in the first of 16 slots whatever its number, and a search for another application gets a frame with nothing in
  it. An AFI that stands for a whole family finds none.
- **It reads one block too many,** and a question that ends at the last block is refused.
- **It writes several blocks somewhere else,** and says that it did it. A write that ends behind the last block stops the device
  (`iso15693_3.c:340`).
- **An answer that waits is lost.** With the option flag a tag waits for the end that the reader sends, and then sends an empty
  answer. When that end does not come, the answer to the next question waits for it.
- **AFI and DSFID want two bytes,** so what a real reader sends is refused. And there is one error for everything.

A SLIX:

- **A hidden tag is not hidden.** It is silent in a search, and answers all else.
- **A wrong password costs nothing.** The tag should be deaf until the field was gone. `furi_hal_nfc_listener_idle` does nothing
  in ISO15693, so a reader can try one after another.
- **A new password is kept backwards.** `slix_listener_set_password_handler` turns the bytes around and
  `slix_listener_write_password_handler` does not, so the new one never opens the tag.
- **Every tag is told more than it should hear.** All passwords can be said to every tag at once, and not only the one for
  privacy. A new one can be given so too.
- **Every model has the commands of a SLIX2,** with a signature of zeros, and none knows EAS, the bit for the gate of a shop.
- **Its reader stops at the first block behind a password,** and the ones after it are not in the file.

### Cards of transport companies

Our own code does otherwise in all of these. [Its test](../../protocols/cards/tests/momentum.rs) has the cases, with what we
say instead.

- **An All-In-One of a layout that it does not know has 137 rides,** always: `a type that nobody knows`.
- **An ITSO card can be missed or have another number.** The digits are written without the zero before them, so everything
  after moves by one: `the first byte is below 16` and `the ninth byte is below 16`.
- **A Clipper card shows the time of Greenwich** and says so. The trips were made in San Francisco.
- **A Ventra ticket remembers the one before it,** because what was read stays in global variables.
- **The serial number of an arcade card is wrong when it starts with 10 or more.** Two digits are kept as one number, and
  `parse_access_code` then takes the halves of its byte for them, and can look behind the end of the table. No recorded case
  has such a number.

### U2F

Our own code does otherwise in all of these. [Its test](../../protocols/u2f/tests/momentum.rs) has a list of the cases,
with what we answer instead.

- **A touch goes to whoever asks next.** The person agrees to register at one site, and if another program asks first, it is
  registered at that one. See `a touch for another site`. A request that only checks a key uses the touch up.
- **A key file that cannot be read is replaced by a new key,** and every registration is lost without a word: `a damaged
  key`. A counter file that cannot be read starts again from 0, and a site that remembers more locks the key out.
- **It asks for a touch before it looks whose key it is,** so with two keys plugged in this one asks for the other's sites:
  `a key of someone else`.
- **Any consent but the usual one signs without asking.** The specification knows only 8 for that. The signature does say
  that nobody agreed.
- **The length and the class of a message do not count.** Half a registration is answered with a question.
- **It has one error for all, `1`, and often none.** A program that comes in between ends the message of the first one, and
  neither hears of it. A message that stops is waited for without end.
- **It does as if it had no lock, and has half of one.** `LOCK` gets no answer. When the time is over, one more request is
  refused, and all later locks end at once, because nobody takes back the signal that the time is over (read in `u2f_hid.c`).
- **Starting over on a channel is refused.** Google's own test of a key asks for it.
- **A signature leaves even when the counter could not be saved.** Read in `u2f_authenticate`, which does not look at what
  `u2f_data_cnt_write` says.

### The smart card reader

Our own code does otherwise in all of these. [Its test](../../protocols/ccid/tests/momentum.rs) has a list of the cases,
with what we answer instead.

- **A message of an unknown kind gets no answer and stays in the buffer.** The next one goes behind it: `a message that
  nobody knows, and one more`. Nothing looks if there is room, so a computer can write past the end (Read).
- **A message that was cut waits for the next one,** and takes it for its own end: `a command that was cut, and one more
  message`.
- **A computer that asks for T=1 stops the device.** `SetParameters` ends in a `furi_check`. It has no recorded case,
  because the oracle stops too.
- **An empty slot answers as if all went well.** A card can be turned on that is not there, and says hello with nothing.
- **A card that was turned off stays on.** See `a card is turned off`.
- **The parameters are not the ones that were set,** and their length is wrong: `the parameters of T=0`.
- **An error has the data of the answer before in front of it:** `an error after some data`.
- **A command that wants 256 bytes gets none.** They are written as 0, and it reads that as no room: `instruction 02 with
  room for 256`. And of data it takes 254 bytes, not 255.
- **It says that it gives the card no voltage at all.** The 0 was meant to be 5 V.

### Expansion modules

Our own code does otherwise in all of these. [Its test](../../protocols/expansion/tests/modules/momentum.rs) has the cases,
with what we do instead.

- **A module that is refused a session hears nothing.** The module gives up after a quarter of a second, calls again, and
  asks the same, for ever. See `a session that is refused`. The protocol has a status for it.
- **It confirms what the session did not take.** With the inbox of the session full, it hears nothing for a quarter of a
  second. Then the connection is over and the rest is lost, and the module was told that it arrived: `a session that takes
  no more`.
- **A status that crosses with the end of a session breaks the connection.** The module confirms the last message, and has
  just asked to close: `a status comes when its session is closed`.
- **In the middle of a frame it hears neither noise nor silence.** `expansion_worker_receive_callback` gives what came
  before as if it were all, so it waits half a second instead of a quarter, and a frame with a hole can go on. See
  `noise in the middle of data`. The signal to stop is lost there too (Read).
- **The 5 V stay on when the module is gone.** See `5 V are on when the module goes`.

### GPS

Our own code does otherwise in all of these. [Its test](../../protocols/gps/tests/momentum.rs) has the cases, with what we
say instead.

- **A place that the receiver takes back stays.** With a `V` in RMC, or a quality of 0 in GGA, it goes on as if the Flipper
  were there. See `the position is lost, and a GGA says 0`.
- **It believes anything that looks like a number:** 97 degrees, 61 minutes, 300 satellites, the 25th hour. Without `N` or
  `S`, the latitude is 0.
- **A line without an end stops it for good, and it writes one byte past its buffer.** That is so for 1024 bytes without a
  new line, which is what a receiver at another speed can send. `gps hear` with such a line says `undefined`.
- **The direction is wrong away from the equator.** It takes a degree to the east for as long as one to the north. In
  Helsinki, what lies 1 km north and 1 km east is found, and what lies 1 km north and 2 km east is said to be in the east.
  Over the date line it is the opposite direction. The same place is in the east.

### Bluetooth

- **Two values are read from the wrong place.** The information of a keyboard is the address of the four bytes and not the
  bytes, so a computer reads where they are in memory (`hid_service.c`, `ble_svc_hid_update_info`). The state of the session
  is one byte and is sent as four (`serial_service.c`, `ble_svc_serial_update_rpc_char`).
- **A long branch cuts off the date** of the software revision, and the phone apps look for it there: `long branch`.
- **More bytes than there was room for are lost,** with a line in the log. The phone hears of nothing: `too much`.
- **The battery never says that it is almost empty.** It says that it cannot tell.
- **Whoever is near can read the reports of the keyboard.** They ask for no encryption: `permissions 00`.

### FindMy

- **A tag of Apple goes out with the wrong kind of address.** The two top bits say that it is a random one, and the radio is
  told that it is public.
- **One bad line loses everything.** A state file with an address that is one byte short starts over with a tag of nobody:
  `without an address`. A number that nobody can choose is taken as it is.
- **Text that is not Base64 has a size of chance.** `base64_decode` does not set it, and the import looks at it. So no case
  of `findmy/import` has such text.

### Asset packs and the home screen

Our own code does otherwise in all of these. [Its test](../../crates/packs/tests/momentum.rs) has a list of the cases, with what we show
instead. What a pack is, and what we decided, is in [its page](../../docs/architecture/packs.md).

- **A picture that is too large stops the device.** The decoder has room for 1,028 bytes, and nothing looks at the size before.
- **A picture that ends early shows what was in memory.** A packed one keeps the end of the picture before it. For a plain one the screen
  reads past the file.
- **One line out of order hides the rest.** `manifest.txt` ends there without a word: `a wrong one in the list`. A `meta.txt` like that does
  not play at all: `keys in another order`. So does one with a single wrong bubble.
- **A text of more than 100 bytes stops the device,** when it is the last bubble of its animation: `a text that is too long`. The
  bubble stays without its text, and the check in `elements_bubble_str` fails when it has to be drawn.
- **More than 20 sets of bubbles keep the animation from playing**: `a bubble too many`.
- **Animations without a weight are not left to chance.** With only zeros it divides by zero, and always takes the first of its list, or
  the second while that one plays: `no weights`.
- **Coming back from an app starts the animation again, with its active part**: `coming back`.
- **`Active cycles: 0` plays one step of the active part.**
- **The active part goes wrong with more than 255 steps** in all its cycles together, because they are counted in a byte. The
  speed that a person asks for is cut to a byte too: 300% of 100 pictures in a second is 44.
- **A font with a wrong table of long codes is searched for ever.** A length of 0 in it never ends the loop.
- **How far letters go below their line is always 0.** `asset_packs.c` takes the larger one of 0 and a number that is never above it.
- **A text whose last letter the font does not have is measured wrong,** by what the letter before it left behind.

`compare` asks both about whole packs, as they are and damaged. The packs of others stay out of git, so it is not in `cargo test`:

```sh
cargo run --release --package oxiflipper-packs --example compare CARD MORE SEED ROUNDS
```

Momentum's own packer, `scripts/asset_packer.py`, makes both folders out of its sources, with `pillow` and `heatshrink2`:

- **`CARD`** has the animations of `assets/dolphin/external`, each made by `pack_anim` and with their `manifest.txt` beside them, and
  the two packs of `assets/packs`, made by `pack`.
- **`MORE`** has the five fonts of the firmware, made by `pack_font`. It takes a `.c` file with one font, so each is cut out of
  `lib/u8g2/u8g2_fonts.c`, and has the name that it has in a pack: `helvB08_tr` is `Primary`, `haxrcorp4089_tr` is `Secondary`,
  `profont11_mr` is `Keyboard`, `profont22_tn` is `BigNumbers` and `5x7_tr` is `BatteryPercent`.

[`packer.py`](packer.py) also packs a folder of themes by itself, to be compared with what `oxi theme pack` makes of the same one.
The two packs of the release come out the same in all of their 591 files. What the packer does wrong:

- **The pictures of an icon that moves go by letters,** so `frame_10.png` comes before `frame_2.png`.
- **A picture of an animation keeps the zeros of its number,** and no device looks for `frame_01.bm`.
- **A PNG with grays of 16 bits comes out nearly white,** because the numbers are cut and not made smaller.
- **One file that cannot be read ends it all,** with the words of Python. The theme that was there is gone by then, and half of the
  new one is in its place.

With the folders above, `compare` reads 1,562 good pictures, 720 scripts of 60 animations, 1,350 lists, 216 texts and 677 widths, whatever the seed.

### Files of settings

Our own code does otherwise in all of these. [Its test](../../crates/old-settings/tests/momentum.rs) has a list of the cases.

- **An option before the one that was read last is lost.** Momentum looks for each option from there on. In `another order`, with
  the lines of its own file turned around, about half of the options are as on a new device. In the file of the radio limits the second
  choice does not count when the first is not there: `only the second`.
- **It cannot read the colors that it writes.** A color with any blue comes back as another one: `the first colors, as it writes them`
  and `a color with blue`.
- **A switch that is neither `true` nor `false` is off,** also when it is on in a new device: `a switch that is neither`.
- **Numbers that no screen offers are kept**, such as a pin that is not there or a brightness that is no number:
  `values that it never writes`.

### The toolbox

**Read** in its C, and asked where an answer is possible:

- An archive packed with heatshrink that is cut short never ends: `compress_decode_stream_chunk_heatshrink` goes round for
  ever when nothing more comes.
- An archive may name a file `../../x`, and it is written there.
- A name of 100 bytes is read back without its last one. A longer one, which other programs keep in two parts, is read
  without its first part, so the file is written elsewhere.
- Numbers with a sign go wrong from half of their range on: twice one of them does not fit in 32 bits.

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
- **A float above a thousand million is saved a little wrong.** The printf works out the exponent with constants cut to
  single precision, so `write_float A -2000000000` writes `-1.999997e+09`.
- **`realloc` reads past the end of the old block when it grows.** `furi/core/memmgr.c` copies as many bytes as the new
  size. Seen in the source: the oracle does not check memory.
