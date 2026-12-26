// SPDX-License-Identifier: GPL-3.0-only
// `Date`. `$clock` is what the device knows: the time, and how many minutes the time of the place is ahead of UTC at a moment.
// A moment is so many milliseconds since the start of 1970 in UTC. Its parts are a list: the year, the month from 0, the day
// from 1, hours, minutes, seconds, milliseconds, and the day of the week.

const abs = Math.abs;
const floor = Math.floor;
const trunc = Math.trunc;
const MONTHS = "JanFebMarAprMayJunJulAugSepOctNovDec";
const WEEK = "SunMonTueWedThuFriSat";

const clip = (time) => (abs(time) <= 8.64e15 ? trunc(time) + 0 : NaN);
const toLocal = (time) => time + $clock(time) * 60000;
// Where the clocks change, a time can be there twice, or not at all. Then the clock from before the change counts.
const toUtc = (local) => {
  const before = $clock(local - 86400000);
  const after = $clock(local + 86400000);
  const early = local - before * 60000;
  const late = local - after * 60000;
  return $clock(early) !== before && $clock(late) === after ? late : early;
};

// A year begins in March here, so that the day that only some have is its last one. From the first of that month in the year
// 0 it is 719468 days to 1970, and 400 years have 146097.
const join = (parts) => {
  const later = parts[1] - 2;
  const more = floor(later / 12);
  const year = parts[0] + more;
  const days = 365 * year + floor(year / 4) - floor(year / 100) + floor(year / 400);
  const day = days + floor((153 * (later - 12 * more) + 2) / 5) + parts[2] - 1 - 719468;
  return day * 86400000 + parts[3] * 3600000 + parts[4] * 60000 + parts[5] * 1000 + parts[6];
};
const split = (time) => {
  const day = floor(time / 86400000);
  const rest = time - day * 86400000;
  const ages = floor((day + 719468) / 146097);
  const days = day + 719468 - ages * 146097;
  const year = floor((days - floor(days / 1460) + floor(days / 36524) - floor(days / 146096)) / 365);
  const left = days - 365 * year - floor(year / 4) + floor(year / 100);
  const month = floor((5 * left + 2) / 153);
  return [
    ages * 400 + year + (month > 9 ? 1 : 0),
    (month + 2) % 12,
    left - floor((153 * month + 2) / 5) + 1,
    floor(rest / 3600000),
    floor(rest / 60000) % 60,
    floor(rest / 1000) % 60,
    rest % 1000,
    ((day % 7) + 11) % 7,
  ];
};

const from = (given) => {
  const parts = [NaN, 0, 1, 0, 0, 0, 0];
  for (let i = 0; i < given.length && i < 7; i++) parts[i] = trunc(given[i]);
  if (parts[0] >= 0 && parts[0] < 100) parts[0] += 1900;
  return join(parts);
};

const pad = (number, size) => ("00000" + number).slice(-size);
const name = (names, index) => names.slice(3 * index, 3 * index + 3);
const clock = (parts) => pad(parts[3], 2) + ":" + pad(parts[4], 2) + ":" + pad(parts[5], 2);
const yearText = (year) => (year < 0 ? "-" : "") + (abs(year) > 9999 ? abs(year) : pad(abs(year), 4));
const text = (time, hasDay, hasClock) => {
  if (time !== time) return "Invalid Date";
  const parts = split(toLocal(time));
  const day = name(WEEK, parts[7]) + " " + name(MONTHS, parts[1]) + " " + pad(parts[2], 2) + " " + yearText(parts[0]);
  if (!hasClock) return day;
  const ahead = $clock(time);
  const zone = " GMT" + (ahead < 0 ? "-" : "+") + pad(floor(abs(ahead) / 60), 2) + pad(abs(ahead) % 60, 2);
  return (hasDay ? day + " " : "") + clock(parts) + zone;
};

const digitAt = (text, at) => {
  const digit = text.charCodeAt(at) - 48;
  return digit >= 0 && digit < 10 ? digit : NaN;
};
// `2026-12-26T10:00:30.5+03:00`, from which the end can be missing. It gives the parts, and then how many
// minutes the clock there is ahead of UTC, or `null` for that of the place. For a text of another form it gives nothing.
const parseStandard = (text) => {
  let at = 0;
  const has = (sign) => text[at] === sign && ++at > 0;
  const read = (count) => {
    let number = 0;
    while (count-- > 0) number = 10 * number + digitAt(text, at++);
    return number;
  };
  const sign = has("+") ? 1 : has("-") ? -1 : 0;
  const parts = [sign ? sign * read(6) : read(4), 0, 1, 0, 0, 0, 0];
  if (has("-")) {
    parts[1] = read(2) - 1;
    if (has("-")) parts[2] = read(2);
  }
  let ahead = 0;
  let isThis = sign !== 0;
  if (has("T")) {
    if (parts[0] >= 0) isThis = true;
    parts[3] = read(2);
    parts[4] = has(":") ? read(2) : NaN;
    if (has(":")) {
      parts[5] = read(2);
      if (has(".")) {
        parts[6] = 100 * read(1);
        for (let size = 10; digitAt(text, at) >= 0; size /= 10) parts[6] += floor(size * read(1));
      }
    }
    const side = has("+") ? 1 : has("-") ? -1 : 0;
    if (side) {
      ahead = 60 * read(2);
      has(":");
      ahead = side * (ahead + read(2));
    }
    else if (!has("Z")) ahead = null;
  }
  // A number that is none is above no other.
  const isWhole = parts[3] < 24 || (parts[3] === 24 && !(parts[4] + parts[5] + parts[6] > 0));
  const isRight = parts[1] < 12 && parts[1] >= 0 && parts[2] < 32 && parts[2] > 0 && parts[4] < 60 && parts[5] < 60;
  const isZero = sign < 0 && parts[0] === 0;
  if (at !== text.length || !isWhole || !isRight || isZero || parts[0] !== parts[0] || ahead !== ahead) {
    return isThis ? [NaN] : undefined;
  }
  parts.push(ahead);
  return parts;
};
const parse = (text) => {
  const found = parseStandard(text) || $written(text);
  const time = join(found);
  return clip(found[7] === null ? toUtc(time) : time - found[7] * 60000);
};

class Date {
  #time;

  constructor(year, month, date, hours, minutes, seconds, ms) {
    if (new.target === undefined) return text($clock(), true, true);
    const count = arguments.length;
    if (count === 0) this.#time = $clock();
    else if (count > 1) this.#time = clip(toUtc(from(arguments)));
    else if (typeof year === "object" && year !== null && #time in year) this.#time = year.#time;
    else {
      // An object is asked once what it is, and a text shows by the 0 behind it.
      const value = year + 0;
      this.#time = typeof value === "string" ? parse(value.slice(0, -1)) : clip(value);
    }
  }

  static now() {
    return $clock();
  }
  static parse(text) {
    return parse(`${text}`);
  }
  static UTC(year, month, date, hours, minutes, seconds, ms) {
    return clip(from(arguments));
  }

  #part(isLocal, index) {
    return split(isLocal ? toLocal(this.#time) : this.#time)[index];
  }
  getTime() {
    return this.#time;
  }
  valueOf() {
    return this.#time;
  }
  getTimezoneOffset() {
    return this.#time - this.#time - $clock(this.#time);
  }
  getFullYear() {
    return this.#part(true, 0);
  }
  getMonth() {
    return this.#part(true, 1);
  }
  getDate() {
    return this.#part(true, 2);
  }
  getHours() {
    return this.#part(true, 3);
  }
  getMinutes() {
    return this.#part(true, 4);
  }
  getSeconds() {
    return this.#part(true, 5);
  }
  getMilliseconds() {
    return this.#part(true, 6);
  }
  getDay() {
    return this.#part(true, 7);
  }
  getUTCFullYear() {
    return this.#part(false, 0);
  }
  getUTCMonth() {
    return this.#part(false, 1);
  }
  getUTCDate() {
    return this.#part(false, 2);
  }
  getUTCHours() {
    return this.#part(false, 3);
  }
  getUTCMinutes() {
    return this.#part(false, 4);
  }
  getUTCSeconds() {
    return this.#part(false, 5);
  }
  getUTCMilliseconds() {
    return this.#part(false, 6);
  }
  getUTCDay() {
    return this.#part(false, 7);
  }

  // Gives so many parts another value, from the first one on. What the script is asked for on the way changes nothing here.
  #change(isLocal, first, most, given) {
    let time = this.#time;
    const others = [trunc(given[0])];
    for (let i = 1; i < given.length && i < most; i++) others.push(trunc(given[i]));
    const isNone = time !== time;
    if (isNone && first > 0) return time;
    const parts = split(isNone ? 0 : isLocal ? toLocal(time) : time);
    for (let i = 0; i < others.length; i++) parts[first + i] = others[i];
    time = join(parts);
    return (this.#time = clip(isLocal ? toUtc(time) : time));
  }
  setTime(time) {
    this.#time;
    return (this.#time = clip(+time));
  }
  setFullYear(year, month, date) {
    return this.#change(true, 0, 3, arguments);
  }
  setMonth(month, date) {
    return this.#change(true, 1, 2, arguments);
  }
  setDate(date) {
    return this.#change(true, 2, 1, arguments);
  }
  setHours(hours, minutes, seconds, ms) {
    return this.#change(true, 3, 4, arguments);
  }
  setMinutes(minutes, seconds, ms) {
    return this.#change(true, 4, 3, arguments);
  }
  setSeconds(seconds, ms) {
    return this.#change(true, 5, 2, arguments);
  }
  setMilliseconds(ms) {
    return this.#change(true, 6, 1, arguments);
  }
  setUTCFullYear(year, month, date) {
    return this.#change(false, 0, 3, arguments);
  }
  setUTCMonth(month, date) {
    return this.#change(false, 1, 2, arguments);
  }
  setUTCDate(date) {
    return this.#change(false, 2, 1, arguments);
  }
  setUTCHours(hours, minutes, seconds, ms) {
    return this.#change(false, 3, 4, arguments);
  }
  setUTCMinutes(minutes, seconds, ms) {
    return this.#change(false, 4, 3, arguments);
  }
  setUTCSeconds(seconds, ms) {
    return this.#change(false, 5, 2, arguments);
  }
  setUTCMilliseconds(ms) {
    return this.#change(false, 6, 1, arguments);
  }

  toString() {
    return text(this.#time, true, true);
  }
  toDateString() {
    return text(this.#time, true, false);
  }
  toTimeString() {
    return text(this.#time, false, true);
  }
  // There is one language here, so these are the same.
  toLocaleString() {
    return text(this.#time, true, true);
  }
  toLocaleDateString() {
    return text(this.#time, true, false);
  }
  toLocaleTimeString() {
    return text(this.#time, false, true);
  }
  toUTCString() {
    if (this.#time !== this.#time) return "Invalid Date";
    const parts = split(this.#time);
    const day = name(WEEK, parts[7]) + ", " + pad(parts[2], 2) + " " + name(MONTHS, parts[1]) + " " + yearText(parts[0]);
    return day + " " + clock(parts) + " GMT";
  }
  toISOString() {
    if (this.#time !== this.#time) throw new RangeError("Invalid time value");
    const parts = split(this.#time);
    const year = parts[0];
    const isShort = year >= 0 && year <= 9999;
    const first = isShort ? pad(year, 4) : (year < 0 ? "-" : "+") + pad(abs(year), 6);
    return first + "-" + pad(parts[1] + 1, 2) + "-" + pad(parts[2], 2) + "T" + clock(parts) + "." + pad(parts[6], 3) + "Z";
  }
  get [Symbol.toStringTag]() {
    return "Date";
  }
  toJSON(key) {
    const time = this.valueOf();
    return typeof time === "number" && time - time !== 0 ? null : this.toISOString();
  }

  [Symbol.toPrimitive](hint) {
    const isNumber = hint === "number";
    if ((!isNumber && hint !== "string" && hint !== "default") || typeof this !== "object") throw new TypeError("Invalid hint");
    for (let i = 0; i < 2; i++) {
      const act = isNumber === (i === 0) ? this.valueOf : this.toString;
      const value = typeof act === "function" ? act.call(this) : this;
      if (value === null || (typeof value !== "object" && typeof value !== "function")) return value;
    }
    throw new TypeError("Cannot convert object to primitive value");
  }
}
