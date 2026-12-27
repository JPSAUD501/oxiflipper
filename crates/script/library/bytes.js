// SPDX-License-Identifier: GPL-3.0-only
// What makes bytes of texts, and texts of bytes.

const NAMES = ["utf-8", "utf8", "unicode-1-1-utf-8", "unicode11utf8", "unicode20utf8", "x-unicode20utf8"];
const LETTERS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

const wrong = (what) => {
  const error = new Error(what);
  error.name = "InvalidCharacterError";
  throw error;
};
// How many bytes at the end are the start of a letter whose rest may still come.
const openAt = (bytes) => {
  for (let size = 1; size <= 3 && size <= bytes.length; size++) {
    const byte = bytes[bytes.length - size];
    if ((byte & 0xc0) !== 0x80) return size < (byte >= 0xf0 ? 4 : byte >= 0xe0 ? 3 : byte >= 0xc0 ? 2 : 1) ? size : 0;
  }
  return 0;
};

class TextEncoder {
  get encoding() {
    return "utf-8";
  }

  encode(text = "") {
    return new Uint8Array($change(`${text}`, 6));
  }

  encodeInto(text, bytes) {
    text = `${text}`;
    let all = this.encode(text);
    if (all.length > bytes.length) {
      let end = bytes.length;
      while (end > 0 && (all[end] & 0xc0) === 0x80) end--;
      all = all.slice(0, end);
      text = $change(all, 4);
    }
    bytes.set(all);
    return { read: text.length, written: all.length };
  }
}

class TextDecoder {
  #isFatal;
  #hasMark;
  #isAtStart = true;
  #rest = null;

  constructor(name = "utf-8", how = {}) {
    if (!NAMES.includes(`${name}`.trim().toLowerCase())) throw new RangeError("only utf-8 is known here");
    how = how ?? {};
    this.#isFatal = !!how.fatal;
    this.#hasMark = !!how.ignoreBOM;
  }

  get encoding() {
    return "utf-8";
  }

  get fatal() {
    return this.#isFatal;
  }

  get ignoreBOM() {
    return this.#hasMark;
  }

  decode(from = new ArrayBuffer(0), how = {}) {
    const isBuffer = $kin(from) === ArrayBuffer;
    if (!isBuffer && !ArrayBuffer.isView(from)) throw new TypeError("it takes a buffer or what looks at one");
    let bytes = isBuffer ? new Uint8Array(from) : new Uint8Array(from.buffer, from.byteOffset, from.byteLength);
    const rest = this.#rest;
    if (rest) {
      const all = new Uint8Array(rest.length + bytes.length);
      all.set(rest);
      all.set(bytes, rest.length);
      bytes = all;
    }
    const isOpen = !!(how ?? {}).stream;
    const open = isOpen ? openAt(bytes) : 0;
    this.#rest = open > 0 ? bytes.slice(bytes.length - open) : null;
    let text = $change(bytes.subarray(0, bytes.length - open), this.#isFatal ? 5 : 4);
    if (text === undefined) {
      this.#rest = null;
      this.#isAtStart = true;
      throw new TypeError("these bytes are no utf-8");
    }
    const isAtStart = this.#isAtStart;
    this.#isAtStart = !isOpen || (isAtStart && text === "");
    if (isAtStart && !this.#hasMark && text[0] === "﻿") text = text.slice(1);
    return text;
  }
}

function btoa(text) {
  text = `${text}`;
  const size = text.length;
  const all = new Uint8Array(((size + 2 - ((size + 2) % 3)) / 3) * 4);
  for (let i = 0, to = 0; i < size; i += 3) {
    let bits = 0;
    for (let k = i; k < i + 3; k++) {
      const unit = k < size ? text.charCodeAt(k) : 0;
      if (unit > 255) wrong("btoa takes a text whose letters are bytes");
      bits = (bits << 8) | unit;
    }
    for (let k = 0; k < 4; k++) all[to++] = k > size - i ? 61 : LETTERS.charCodeAt((bits >> (18 - 6 * k)) & 63);
  }
  return $change(all, 2);
}

function atob(text) {
  text = `${text}`;
  const units = [];
  for (let i = 0; i < text.length; i++) {
    const unit = text.charCodeAt(i);
    if (unit !== 32 && unit !== 9 && unit !== 10 && unit !== 12 && unit !== 13) units.push(unit);
  }
  if (units.length % 4 === 0) for (let i = 0; i < 2 && units[units.length - 1] === 61; i++) units.pop();
  if (units.length % 4 === 1) wrong("this is no base64");
  const all = new Uint8Array((units.length * 3) >> 2);
  let bits = 0;
  let count = 0;
  let to = 0;
  for (let i = 0; i < units.length; i++) {
    const unit = units[i];
    const value =
      unit > 64 && unit < 91 ? unit - 65 : unit > 96 && unit < 123 ? unit - 71 : unit > 47 && unit < 58 ? unit + 4 :
      unit === 43 ? 62 : unit === 47 ? 63 : -1;
    if (value < 0) wrong("this is no base64");
    bits = ((bits << 6) | value) & 0xffff;
    count += 6;
    if (count >= 8) {
      count -= 8;
      all[to++] = bits >> count;
    }
  }
  return $change(all, 2);
}
