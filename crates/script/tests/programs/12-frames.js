// SPDX-License-Identifier: GPL-3.0-only
// Takes a frame of bytes apart, and puts one together.
const crc = bytes => {
  let sum = 0xffff;
  for (const byte of bytes) {
    sum ^= byte;
    for (let bit = 0; bit < 8; bit++) sum = sum & 1 ? (sum >>> 1) ^ 0xa001 : sum >>> 1;
  }
  return sum;
};
const frame = (address, command, value) => {
  const bytes = new Uint8Array(8);
  const view = new DataView(bytes.buffer);
  view.setUint8(0, address);
  view.setUint8(1, command);
  view.setUint32(2, value);
  view.setUint16(6, crc(bytes.subarray(0, 6)), true);
  return bytes;
};
const parse = bytes => {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const isWhole = view.getUint16(6, true) === crc(bytes.subarray(0, 6));
  return { address: view.getUint8(0), command: view.getUint8(1), value: view.getUint32(2), isWhole };
};

const sent = frame(1, 3, 0xdeadbeef);
console.log(Array.from(sent, byte => byte.toString(16).padStart(2, "0")).join(" "));
console.log(JSON.stringify(parse(sent)));
sent[3] ^= 1;
console.log(parse(sent).isWhole);
