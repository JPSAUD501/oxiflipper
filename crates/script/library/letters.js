// SPDX-License-Identifier: GPL-3.0-only
// What `String` has.

function fromCharCode(...units) {
  return $change(new Uint16Array(units), 0);
}
$define(fromCharCode, "length", 1, undefined, 4);

function fromCodePoint(...points) {
  const units = [];
  for (let i = 0; i < points.length; i++) {
    const point = +points[i];
    if (!(point >= 0 && point <= 0x10ffff && point % 1 === 0)) throw new RangeError(`${points[i]} is no letter`);
    if (point > 0xffff) units.push(0xd800 + ((point - 0x10000) >> 10), 0xdc00 + (point & 0x3ff));
    else units.push(point);
  }
  return $change(new Uint16Array(units), 0);
}
$define(fromCodePoint, "length", 1, undefined, 4);

function raw(parts, ...values) {
  if (parts == null || parts.raw == null) throw new TypeError("it takes what a tag gets");
  const texts = Object(parts.raw);
  let all = "";
  for (let i = 0; i + 1 <= texts.length; i++) {
    all += `${texts[i]}`;
    if (i + 2 <= texts.length && i < values.length) all += `${values[i]}`;
  }
  return all;
}
