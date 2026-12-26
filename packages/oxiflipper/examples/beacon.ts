// Is an iBeacon for two minutes, for an app that looks for this number.

import * as blebeacon from "oxiflipper/blebeacon";

const id = "0c8f7a52-3f6b-4a1e-9d2c-5b7e1f0a6d34";
const major = 1;
const minor = 2;

const packet = new Uint8Array(30);
// The flags, and then the part of the maker: Apple, an iBeacon, 21 bytes.
packet.set([0x02, 0x01, 0x06, 0x1a, 0xff, 0x4c, 0x00, 0x02, 0x15]);
packet.set(id.replaceAll("-", "").match(/../g)?.map((byte) => Number.parseInt(byte, 16)) ?? [], 9);
const numbers = new DataView(packet.buffer);
numbers.setUint16(25, major);
numbers.setUint16(27, minor);
// How strong it is at one meter, which the app works its distance out from.
numbers.setInt8(29, -59);

blebeacon.setConfig(Uint8Array.of(0xc0, 0x11, 0x22, 0x33, 0x44, 0x55), 20, 100, 150);
blebeacon.setData(packet);
await blebeacon.start();
print("The beacon is on");
await new Promise<void>((done) => setTimeout(done, 2 * 60 * 1000));
await blebeacon.stop();
print("The beacon is off");
