// Lists the addresses of all chips on the two wires of I2C.

import * as i2c from "oxiflipper/i2c";

const found: string[] = [];
// The addresses before and after these mean other things.
for (let address = 0x08; address < 0x78; address++) {
  // The module takes the address as it goes on the wire, one bit further to the left.
  if (await i2c.isDeviceReady(address << 1, 5)) found.push(`0x${address.toString(16).padStart(2, "0")}`);
}

print(found.length === 0 ? "No chip answered. Are SDA and SCL the right way round?" : found.join("\n"));
