// Asks how many bytes there are and then for the bytes, and gives their CRC-32.

import * as eventLoop from "oxiflipper/event_loop";
import * as gui from "oxiflipper/gui";
import * as byteInput from "oxiflipper/gui/byte_input";
import * as dialog from "oxiflipper/gui/dialog";
import * as numberInput from "oxiflipper/gui/number_input";

function crc32(bytes: Uint8Array): number {
  let crc = 0xffffffff;
  for (const byte of bytes) {
    crc ^= byte;
    for (let bit = 0; bit < 8; bit++) crc = crc & 1 ? (crc >>> 1) ^ 0xedb88320 : crc >>> 1;
  }
  // `>>> 0` makes it a number without a sign.
  return (crc ^ 0xffffffff) >>> 0;
}

const length = numberInput.makeWith({ header: "How many bytes?", minValue: 1, maxValue: 32, defaultValue: 4 });
const bytes = byteInput.makeWith({ header: "The bytes" });
const result = dialog.makeWith({ header: "CRC-32", center: "Again" });

eventLoop.subscribe(length.input, (_subscription, count) => {
  bytes.set("length", count);
  gui.viewDispatcher.switchTo(bytes);
});
eventLoop.subscribe(bytes.input, (_subscription, data) => {
  result.set("text", crc32(new Uint8Array(data)).toString(16).padStart(8, "0"));
  gui.viewDispatcher.switchTo(result);
});
eventLoop.subscribe(result.input, () => gui.viewDispatcher.switchTo(length));
eventLoop.subscribe(gui.viewDispatcher.navigation, () => eventLoop.stop());

gui.viewDispatcher.switchTo(length);
await eventLoop.run();
