// Prints each line that comes on pin 14, and answers "ping" on pin 13.

import * as serial from "oxiflipper/serial";

serial.setup("usart", 115200, { dataBits: "8", parity: "none", stopBits: "1" });
print("Listening at 115200 baud. Back ends it.");

while (true) {
  const line = await serial.readln();
  if (line === undefined) continue;
  print(line);
  if (line.trim() === "ping") await serial.write("pong\r\n");
}
