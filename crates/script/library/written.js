// SPDX-License-Identifier: GPL-3.0-only
// The texts that `Date` takes beside those of the standard. They need more code than all the others, and few scripts have one.

const floor = Math.floor;
const MONTHS = "janfebmaraprmayjunjulaugsepoctnovdec";
const WEEK = "sunmontuewedthufrisat";

const isLetter = (letter) => letter !== undefined && letter.toLowerCase() !== letter.toUpperCase();
const digitAt = (text, at) => {
  const digit = text.charCodeAt(at) - 48;
  return digit >= 0 && digit < 10 ? digit : NaN;
};
// What people and `toString` write: a month as a word or as the first small number, a day, a year, and a time. It gives
// what `parseStandard` in `dates.js` does.
function $written(text) {
  const numbers = [];
  const hours = [];
  let year;
  let month;
  let ahead = null;
  let half = "";
  let ms = 0;
  let at = 0;
  const read = () => {
    let number = 0;
    for (; digitAt(text, at) >= 0; at++) number = 10 * number + digitAt(text, at);
    return number;
  };
  while (at < text.length) {
    const start = at;
    const sign = text[at];
    const before = text[at - 1];
    if (digitAt(text, at) >= 0) {
      const number = read();
      const size = at - start;
      if (text[at] === ":" || before === ":") hours.push(number);
      else if (before === "." && hours.length > 0) ms = floor((1000 * number) / 10 ** size);
      else if (size > 2 && year === undefined) year = before === "-" && text[start - 2] === " " ? -number : number;
      else numbers.push(number);
    } else if (isLetter(sign)) {
      while (isLetter(text[at])) at++;
      const word = text.slice(start, at).toLowerCase();
      const found = MONTHS.indexOf(word.slice(0, 3)) / 3;
      if (word === "am" || word === "pm") half = word;
      else if (word === "z" || word === "gmt" || word === "utc") ahead = 0;
      else if (word.length > 2 && found >= 0 && found % 1 === 0) month = found;
      else if (word !== "t" && (word.length < 3 || WEEK.indexOf(word.slice(0, 3)) % 3 !== 0)) return [NaN];
    } else if (sign === "(") {
      while (at < text.length && text[at++] !== ")");
    } else {
      at++;
      if ((sign === "+" || sign === "-") && (hours.length > 0 || ahead === 0) && digitAt(text, at) >= 0) {
        const number = read();
        const isShort = at - start < 4;
        const minutes = isShort ? 60 * number + (text[at] === ":" && ++at ? read() : 0) : 60 * floor(number / 100) + (number % 100);
        ahead = sign === "-" ? -minutes : minutes;
      }
    }
  }
  if (month === undefined) month = numbers.splice(0, 1)[0] - 1;
  if (year === undefined) {
    year = numbers[1];
    year += year < 50 ? 2000 : 1900;
  } else if (numbers.length > 1) return [NaN];
  const day = numbers.length ? numbers[0] : 1;
  if (hours.length === 0) hours.push(0);
  if (half) hours[0] = (hours[0] % 12) + (half === "pm" ? 12 : 0);
  if (numbers.length > 2 || !(month >= 0 && month < 12 && day > 0 && day < 32 && hours[0] < 25)) return [NaN];
  return [year, month, day, hours[0], hours[1] || 0, hours[2] || 0, ms, ahead];
}
