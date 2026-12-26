# What a computer reads of Momentum

Each file is what `scripts/usb-test/computer.py` printed for one role of Momentum `mntm-012`, the released binary, in
the emulator. The Flipper there is called `usbmom-1`.

- `serial`: at start, and again after each of the others ended.
- `keyboard`: Bad KB with a script that names nobody. `keyboard-named`: one that starts with
  `ID 1234:5678 Made By:A Keyboard`.
- `security-key`: U2F.
- `disk`: Mass Storage with an image called `small.img`.
- `serial-twice`: the configuration is `cdc_cfg_desc_dual` in the same binary, and the rest is `serial`'s. It could not be
  read over the cable: this release takes the second port back as soon as the bridge asks for it.
- `card-reader`: `ccid_device_desc` and `ccid_cfg_desc` in the same binary, because only a debug app that is not in the
  release is this. There, one that nobody named has no maker and no product in the first.
