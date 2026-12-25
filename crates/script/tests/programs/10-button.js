// SPDX-License-Identifier: GPL-3.0-only
// Counts how often a button is pressed, and reacts to what is written.
import { Pin } from "oxiflipper/gpio";

const button = new Pin("PA7");
let last = 0;
let presses = 0;
for (let i = 0; i < 7; i++) {
  const level = button.read();
  if (level && !last) presses++;
  last = level;
}
const led = new Pin("PB3", { mode: "out" });
const off = led.on("change", level => console.log("led", level ? "on" : "off"));
[1, 0].forEach(level => led.write(level));
off();
led.write(1);
try {
  button.write(1);
} catch (error) {
  console.log(`${error.name}: ${error.message}`);
}
console.log(presses, "presses", button.volts().toFixed(2), "V");
