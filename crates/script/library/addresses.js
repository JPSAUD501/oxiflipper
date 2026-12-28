// SPDX-License-Identifier: GPL-3.0-only
// What makes a text a part of an address, and the way back.

const MARKS = "-_.!~*'()";
// What has a meaning in an address, so a whole one keeps it.
const KEPT = ";/?:@&=+$,#";
const HEX = "0123456789ABCDEF";

const isWord = (byte) => (byte > 47 && byte < 58) || (byte > 64 && byte < 91) || (byte > 96 && byte < 123);
const wrong = () => {
  throw new URIError("URI malformed");
};

const encode = (text, kept) => {
  const from = $change(`${text}`, 7);
  if (from === undefined) wrong();
  const bytes = new Uint8Array(from);
  const all = [];
  for (let i = 0; i < bytes.length; i++) {
    const byte = bytes[i];
    if (isWord(byte) || (byte < 128 && kept.includes(chr(byte)))) all.push(byte);
    else all.push(37, HEX.charCodeAt(byte >> 4), HEX.charCodeAt(byte & 15));
  }
  return $change(new Uint8Array(all), 2);
};

const digit = (text, at) => {
  const letter = at < text.length ? HEX.indexOf(text[at].toUpperCase()) : -1;
  return letter < 0 ? wrong() : letter;
};
const decode = (text, kept) => {
  text = `${text}`;
  const all = [];
  let bytes = [];
  const end = () => {
    const letters = $change(new Uint8Array(bytes), 5);
    all.push(letters === undefined ? wrong() : letters);
    bytes = [];
  };
  for (let at = 0; at < text.length; ) {
    let next = at;
    if (text[at] === "%") {
      const byte = digit(text, at + 1) * 16 + digit(text, at + 2);
      at += 3;
      if (byte > 127 || !kept.includes(chr(byte))) {
        bytes.push(byte);
        continue;
      }
    } else {
      at = text.indexOf("%", at);
      if (at < 0) at = text.length;
    }
    end();
    all.push(text.slice(next, at));
  }
  end();
  return all.join("");
};

function encodeURIComponent(text) {
  return encode(text, MARKS);
}

function encodeURI(text) {
  return encode(text, MARKS + KEPT);
}

function decodeURIComponent(text) {
  return decode(text, "");
}

function decodeURI(text) {
  return decode(text, KEPT);
}
