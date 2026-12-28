# The `.sub` file

A `.sub` file is a saved remote, a recording, or one message of a weather sensor, a tire sensor or a pager. Both firmwares read and write it. This page is for who writes such a file with a program of their own. It is **Read** in both firmwares, and what upstream itself wrote is among the files that our tests open.

## The text

Each line is `Key: value`. A line that starts with `#` is a comment, and a key that nobody knows is passed over.

- **Numbers** are decimal. **Bytes** are two hexadecimal digits each, with a space between them. **Decimals** have six digits after the point, and `nan` is none. **Switches** are `true` or `false`.
- **Write the fields in the order of the tables.** Upstream looks for each one only after the one before it. We take any order.
- **Write each field once.** Of a number or a text that is there twice, the first counts for us. A second `Key`, `Custom_preset_data` or `Msg` is an error.
- **A wrong value** closes the file. We say which line and which field it is, also when this kind of signal does not need that field. Upstream says "Cannot parse file" or "Error in protocol parameters description", and passes over fields that it does not need.
- **When a remote with a rolling code is sent**, its new code is written into the file. We change only those lines, and all others stay as they are, with the comments.

## How a file starts

```
Filetype: Flipper SubGhz Key File
Version: 1
Frequency: 433920000
Preset: FuriHalSubGhzPresetOok650Async
Lat: nan
Lon: nan
```

| Field | Value | Missing or wrong |
| --- | --- | --- |
| `Filetype` | `Flipper SubGhz Key File`, or `Flipper SubGhz RAW File` for a recording. Both firmwares open either with either name. Sensors and pages have names of their own, below | Not opened |
| `Version` | `1` | Not opened |
| `Frequency` | In hertz | Not opened. Upstream also does not open a file with a frequency that it may not send. We open it and do not send it |
| `Preset` | `FuriHalSubGhzPresetOok270Async` (AM270), `FuriHalSubGhzPresetOok650Async` (AM650), `FuriHalSubGhzPreset2FSKDev238Async` (FM238), `FuriHalSubGhzPreset2FSKDev476Async` (FM476) or `FuriHalSubGhzPresetCustom` | Not opened |
| `Custom_preset_module` | `CC1101`, only for a custom preset | Both write it, and neither reads it |
| `Custom_preset_data` | Only for a custom preset, and needed there. Up to 47 registers of the CC1101, each an address and a value, then `00 00`, then the 8 bytes of the power table | Not opened. We also refuse an address above `2E`, because that is an order to the chip and no register. Upstream does not check them |
| `Lat`, `Lon` | Where it was heard, in degrees. Both write `nan` when no GPS module said it. A recording does not have them | Optional. `0` for both is no place either. Upstream finds them only right after the preset. `Latitute` (spelled so) and `Longitude` are older names, which both still read |

## Remotes

After the start:

```
Protocol: Princeton
Bit: 24
Key: 00 00 00 00 00 95 D5 D4
TE: 400
Guard_time: 30
```

| Field | Value | Missing or wrong |
| --- | --- | --- |
| `Protocol` | A name of the next table, letter by letter | Not opened |
| `Bit` | How many bits the code has | Not opened. We refuse a number that the protocol does not have. Upstream does so for most of them, but not for CAME |
| `Key` | 8 bytes. The code ends with the last bit, and the bits before it are 0. A Hormann BiSecur has all of its 22 bytes here | Not opened. Upstream passes over the bytes that are too many, and we do not |

| Bits | Protocols |
| --- | --- |
| 1 to 42 | `CAME`, which also has the codes of other makers that sound like it |
| 7 to 9 | `Cham_Code` |
| 8 | `LinearDelta3` |
| 10 | `Linear` |
| 12 | `Ansonic`, `Holtek_HT12X` |
| 12 to 24 | `Nice FLO` |
| 18 | `BETT`, `Clemsa`, `Elplast`, `Legrand` |
| 21 | `Hay21` |
| 24 | `GateTX`, `Marantec24`, `MegaCode`, `Princeton` |
| 25 | `SMC5326` |
| 28 | `Roger` |
| 32 | `Feron`, `Intertechno_V3` (36 with a brightness), `Magellan`, `X10` |
| 34 | `GangQi` |
| 36 | `Mastercode` |
| 36 to 64 | `Dickert_MAHS` |
| 37 | `Doitrand` |
| 40 | `Dooya`, `Holtek`, `Nero Sketch` |
| 42 | `Hollarm`, `Security+ 1.0` |
| 44 | `Hormann HSM` |
| 48 | `Honeywell`, `iDo 117/111` |
| 49 | `Marantec` |
| 52 | `Nice FloR-S` (72 for a Nice One), `Phoenix_V2` |
| 54 | `CAME TWEE` |
| 56 | `Nero Radio` (or 57), `Somfy Telis` |
| 61 | `KIA Seed` |
| 62 | `CAME Atomo`, `Security+ 2.0` |
| 62 to 64 | `Honeywell Sec` |
| 64 | `Faac SLH`, `KeeLoq`, `Power Smart`, `Revers_RB2`, `Star Line` |
| 72 | `Alutech AT-4N` |
| 80 | `Somfy Keytis` |
| 89 | `KingGates Stylo4k` |
| 176 | `Hormann BiSecur` |
| Any | `Scher-Khan` |

### What some of them need more

These come after `Key`, in this order.

| Protocol | Field | Value | Missing or wrong |
| --- | --- | --- | --- |
| Princeton, SMC5326, Holtek_HT12X, Legrand | `TE` | How long the shortest pulse is, in microseconds | Not opened |
| Princeton | `Guard_time` | The silence after each code, in lengths of `TE`, from 15 to 72 | 30 |
| KeeLoq | `Seed` | 4 bytes, for a maker whose remotes have a seed, such as BFT | Optional. Without it nobody can read the counter of such a remote |
| KeeLoq, Star Line | `Manufacture` | Whose remote it is, by the name of its key on the card, or `Unknown` | Optional. The maker is looked for then. When the card has no key of that name upstream writes `Unknown` over it, and we keep it. A name of more than 31 letters is `Unknown` for us |
| Faac SLH | `Seed` | 4 bytes, `00 00 00 00` when nobody knows it | Not opened |
| Faac SLH | `AllowZeroSeed` | `true` when the seed is known, so that one of zero counts too | A seed of zero is one that nobody knows. Upstream only looks whether the line is there, so leave it out and do not write `false` |
| Alutech AT-4N | `CRC` | The last 8 of the 72 bits, as a decimal number | Not opened |
| Nice FloR-S with 72 bits | `Data` | The last 20 bits, as one decimal number, such as `563670` | Not opened |
| KingGates Stylo4k | `Data` | What comes after the first 53 bits, as 8 bytes | Not opened |
| Security+ 2.0 | `Secplus_packet_1` | 8 bytes, the first of the two packets of a code. `Key` is the second | Not opened |
| Somfy Keytis | `Duration_Counter` | What the remote counts while its button is held, as a decimal number | Not opened |
| Four of them | `CounterMode` | See [below](#countermode) | 0 |
| All, and BinRAW | `Repeat` | How often a press sends the code at least, up to 200. A paired agent says its own number. Neither firmware writes it | Once. Upstream writes 200 over it before each send, so the one in the file never counts there |

`Data` is something else in each kind of file: two forms here, and the whole message for a sensor.

### `CounterMode`

A remote with a rolling code has a counter, which goes up by one on each press. Some receivers that lost it take it again after certain numbers. `CounterMode` says which numbers one saved remote goes through:

```
CounterMode: 1
```

It stands after the fields of the signal, and only when it is not 0. Without it the counter goes up by the step that is chosen for all remotes. The numbers are hexadecimal, and those of a cycle come again and again. **Read** in upstream, and compared with what its code sends.

| Protocol | 0 | 1 | 2 | 3 | 4 | 5 | 6 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| KeeLoq | the step | 0000, 0001, FFFE, FFFF | adds 3333 | 8006, 8007, 0006, 0007 | 807B, 807C, 007B, 007C | 0000, FFFF | stays |
| CAME Atomo | the step | 0000, 0001, FFFE, FFFF | 807B, 807C, 007B, 007C | stays | | | |
| Alutech AT-4N | the step | 0000, 0001, FFFE, FFFF | 0000 to 0005 | | | | |
| Nice FloR-S | the step | 0001, FFFE | 0000, 0001 | | | | |

No other protocol reads the field. For a number that is not in the table upstream takes the last one of its row. We show it with a question mark and do not send the remote until somebody chooses another, because a counter that moves in a way nobody asked for can lose the receiver.

## Signals that no protocol knows

After the start:

```
Protocol: BinRAW
Bit: 72
TE: 559
Bit_RAW: 72
Data_RAW: 00 00 00 00 16 59 65 92 5B
```

| Field | Value | Missing or wrong |
| --- | --- | --- |
| `Bit` | The bits of all blocks together, up to 4096 | Upstream does not open it. We add them up ourselves |
| `TE` | How long one bit is, in microseconds | Not opened |
| `Bit_RAW` | The bits of the block in the next line | Not opened |
| `Data_RAW` | The block. A 1 is a carrier for one `TE`, and a 0 is silence. It ends with the last bit of its last byte. When `Bit_RAW` is not a multiple of 8, the first bits of the first byte mean nothing | Not opened. Upstream takes the blocks before the wrong one |

The last two come again for each block. There are at most 20, with 512 bytes in all, and they are sent one after the other. The page of upstream says that they are "aligned to the left", but its code reads them as it says here.

## Recordings

The file starts with `Filetype: Flipper SubGhz RAW File`, and has no `Lat` and `Lon`. Then:

```
Protocol: RAW
RAW_Data: 400 -800 400 -999999 800
```

`RAW_Data` has lengths in microseconds. A positive one is a carrier, a negative one is silence, they take turns, and the first is positive. A line has at most 512 of them, and as many lines as it takes go on from each other. `Protocol` has to come before them.

A length is at most 1000000. Upstream plays a longer one as 100 microseconds, and we play it as one second. We pass over a 0.

## Weather sensors

```
Filetype: Flipper Weather Station Key File
Version: 1
Frequency: 433920000
Preset: FuriHalSubGhzPresetOok650Async
Protocol: Oregon2
Id: 7456
Bit: 32
Data: 00 00 00 00 1D 20 20 F4
Batt: 1
Hum: 79
Ts: 1735689600
Ch: 2
Btn: 255
Temp: -11.500000
VarBits: 24
VarData: 48 97 18 51
```

An external app of upstream writes and opens these files, and so do we. We also open them with `Flipper SubGhz Key File`. Upstream's own Sub-GHz app opens them with neither.

We need `Protocol`, `Bit`, `Data` and `Ts`, and work the values out of `Data` again, so a wrong value beside a right message does no harm. Upstream needs every field, in this order, and shows what they say.

| Field | Value | When nobody knows it |
| --- | --- | --- |
| `Id` | The number of the sensor. We read it only for an EMOS E601x, whose `Data` does not have it | |
| `Bit` | How many bits the message has, from the next table. Another number is refused | |
| `Data` | The message, 8 bytes, which end with its last bit. For the two that are longer, the part with the values | |
| `Batt` | `0` is fine, `1` is low | `255` |
| `Hum` | Percent. We read it only for a LaCrosse_TX | `255` |
| `Ts` | When it was heard, in seconds since 1970 on the clock of the device | |
| `Ch` | The channel | `255` |
| `Btn` | `1` when somebody pressed its button, `0` when not | `255` |
| `Temp` | In °C. We read it only for a LaCrosse_TX, which says it and the humidity in two messages | `-273.000000` |
| `VarBits` | Only Oregon2 and Oregon3: how many bits came after the 32 that all their models have, without the sum | `0`, for a model that nobody knows |
| `VarData` | Only Oregon2 (4 bytes) and Oregon3 (8 bytes): those bits as one number, with the **lowest byte first**, unlike everywhere else in these files | All `00` |

Without the last two we open an Oregon as one of a model that nobody knows, with no temperature. When we know the place, `Lat` and `Lon` are the last lines, after all that upstream reads.

| Bits | Sensors |
| --- | --- |
| 29 | `Wendox W6726` |
| 32 | `Acurite-606TX`, `Oregon-v1`, `Oregon2`, `Oregon3` |
| 36 | `BL999`, `Bresser-3CH` (or 40), `Nexus-TH`, `Solight TE44` |
| 37 | `Auriol HG06061`, `GT-WT02`, `ThermoPRO-TX4` |
| 40 | `Acurite-609TXC`, `Acurite-986`, `inFactory-TH`, `TX141THBv2` (or 41) |
| 41 | `GT-WT03` |
| 42 | `Auriol AHFL`, `Kedsum-TH`, `Vauno-EN8822C` |
| 44 | `LaCrosse_TX` |
| 48 | `Ambient_Weather` |
| 56 | `Acurite 592TXR` |
| 64 | `Acurite 5n1` |
| 72 | `TX8300` |
| 120 | `EMOS E601x` |

Upstream's app refuses the files that it wrote itself for a LaCrosse_TX, an EMOS E601x and a TX141THBv2 with 41 bits. We open those too.

## Tire sensors

As for a weather sensor, but with `Filetype: Flipper Tire Pressure Monitoring System Key File` and these fields. Here too we need `Protocol`, `Bit`, `Data` and `Ts` and work out the rest, and upstream needs all of them.

| Field | Value |
| --- | --- |
| `Protocol` | `Schrader GG4`, the only one |
| `Id` | The number of the sensor, 28 bits. Upstream takes the four flags before it for a part of it |
| `Bit` | `64` |
| `Data` | The message, 8 bytes |
| `Batt` | `255`, because the sensor does not say it |
| `Pressure` | In bar. Upstream writes one that is 6.9 times too high |
| `Ts` | When it was heard, as for a weather sensor |
| `Temp` | In °C. Upstream writes a number of twenty digits for one below 0, and we open that file |

## Pages

```
Filetype: Flipper POCSAG Pager Key File
Version: 1
Frequency: 439987500
Preset: FuriHalSubGhzPreset2FSKDev476Async
Protocol: POCSAG
Ric: [P512]\x1B#RIC: 8\x1B# | \x1B#Alert:\x1B# 
Message: Pump 3 stopped 
MsgLen: 15
PocsagVer: 512
Msg: 50 75 6D 70 20 33 20 73 74 6F 70 70 65 64 20
```

`\x1B` stands for the one byte `1B` on this page. What is between two `\x1B#` is bold. We open a page without `Frequency` and `Preset` too.

| Field | Value | Missing or wrong |
| --- | --- | --- |
| `Protocol` | `POCSAG` | Not opened |
| `Ric` | The speed, the address, which is below 2097152, and the kind of page, all in this form. The kinds are `\x1B#Num:\x1B#` for function A, `\x1B#Alert\x1B#` for B, `\x1B#Alert:\x1B#` for C and `\x1B#Msg:\x1B#` for D | Not opened without it. We refuse another form, but the speed may be missing. Upstream shows whatever is there, and says "Addr: 0" beside it |
| `Message` | The text with a space after it, in one line | We do not read it, and upstream does not open the file without it |
| `MsgLen` | How many bytes `Msg` has, with the space | Not opened |
| `PocsagVer` | `512`, `1200` or `2400` bits per second | 1200 when it is missing. We refuse another number |
| `Msg` | The same text and space, byte by byte | Not opened when there are fewer than `MsgLen` says. What is more is passed over |
