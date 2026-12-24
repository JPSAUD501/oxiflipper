# Architecture

```mermaid
flowchart LR
  subgraph computer["Builds and is tested on a computer"]
    ui["crates/ui<br>screens, languages, brand"]
    sim["crates/simulator<br>draws the screens"]
    later["one crate per protocol family<br>or file format, as they come"]
  end
  fw["firmware<br>the chip and its peripherals"]
  sim --> ui
  fw --> ui
  fw --> later
```

The arrows point at what a crate depends on. Nothing depends on `firmware`.

## One boundary: hardware or not

Everything that can be decided without the hardware lives in a crate that builds on a computer. `firmware` reads the hardware, hands over values, and carries out what comes back. A decoder takes the lengths of pulses and returns what it recognized. The code that times those pulses is in `firmware`.

This is what makes the project testable. A protocol is checked against captures in milliseconds, a screen is checked by looking at an image, and the part that needs a device stays small.

## Decisions

**Embassy, with no operating system.** Each task is an `async` function, and waiting for a key, a timer or a transfer lets the others run. Upstream gives each task a thread with a stack of its own, which is where much of its RAM goes. The price is that a task that never waits holds up the rest. So timing that cannot slip, such as the edges of a signal, belongs to a timer, a DMA channel or an interrupt.

**One state, drawn whole.** `System` holds what the person is looking at. A key changes it and it draws a full frame. A frame is 1 KB, so there is nothing to gain from tracking what changed, and a screen cannot be left half drawn.

**No `.fap` apps.** Running apps made for other firmwares means offering their C interface, with thousands of functions and the memory model behind them, and that would decide our architecture for us. What we keep compatible is the person's files, which are the part they cannot get back.

**Files stay compatible.** The formats are described in upstream's `documentation/file_formats`. They are part of our contract with the person.

**The radio stack stays as it is.** It is a closed binary from ST that already comes on the device. We talk to it and never replace it. The Embassy crate for it, `embassy-stm32-wpan`, has only an empty release on crates.io (**Verified**, December 2026), so Bluetooth will mean pinning a revision of Embassy's repository.
