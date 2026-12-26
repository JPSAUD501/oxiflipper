# The `.sub` file

A `.sub` file is a saved remote or a recording. Both firmwares read and write it, and upstream describes most of it. This page has what that description leaves out.

## `CounterMode`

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
