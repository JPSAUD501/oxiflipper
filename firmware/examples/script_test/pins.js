// SPDX-License-Identifier: GPL-3.0-only
// The code of the pins comes once, however often a pin is read.

let pin = require("gpio").get("pc3");
pin.init({ direction: "in" });
let high = 0;
for (let i = 0; i < 1000; i++) if (pin.read()) high++;
print(high, "of 1000");
