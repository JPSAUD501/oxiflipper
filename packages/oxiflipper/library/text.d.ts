/*
 * Texts, numbers, regular expressions, JSON and dates.
 *
 * After lib.es5.d.ts, lib.es2015.core.d.ts and the later files of TypeScript 5.8.3, Copyright (c) Microsoft
 * Corporation, Apache-2.0. Changed: only what the device has, and `unknown` in the places of `any`. See NOTICE in
 * this folder.
 */

interface StringIterator<T> extends IteratorObject<T, BuiltinIteratorReturn, unknown> {
  [Symbol.iterator](): StringIterator<T>;
}

interface String {
  readonly length: number;
  readonly [index: number]: string;
  toString(): string;
  valueOf(): string;

  /** The letter at this place, as a text. A negative place counts from the end. */
  at(index: number): string | undefined;
  charAt(index: number): string;
  /** NaN when there is no letter at this place. */
  charCodeAt(index: number): number;
  codePointAt(index: number): number | undefined;
  concat(...texts: string[]): string;
  includes(search: string, from?: number): boolean;
  startsWith(search: string, from?: number): boolean;
  endsWith(search: string, end?: number): boolean;
  indexOf(search: string, from?: number): number;
  lastIndexOf(search: string, from?: number): number;
  /** Letters are compared without case and accents first, then with them. No language is taken. */
  localeCompare(that: string): number;

  match(pattern: string | RegExp): RegExpMatchArray | null;
  /** Every match. The pattern needs the flag `g`. */
  matchAll(pattern: RegExp): RegExpStringIterator<RegExpExecArray>;
  search(pattern: string | RegExp): number;
  replace(search: string | RegExp, value: string): string;
  replace(search: string | RegExp, change: (match: string, ...groups: string[]) => string): string;
  /**
   * After the groups come the place of the match and the whole text, and then the named groups. Who takes these writes
   * their types: `(match, name: string, place: number) => ...`.
   */
  replace(search: string | RegExp, change: (match: string, ...details: never[]) => string): string;
  replaceAll(search: string | RegExp, value: string): string;
  replaceAll(search: string | RegExp, change: (match: string, ...groups: string[]) => string): string;
  replaceAll(search: string | RegExp, change: (match: string, ...details: never[]) => string): string;
  split(separator: string | RegExp, limit?: number): string[];

  slice(start?: number, end?: number): string;
  substring(start: number, end?: number): string;
  /** @deprecated Use `slice`. */
  substr(from: number, length?: number): string;
  padStart(length: number, fill?: string): string;
  padEnd(length: number, fill?: string): string;
  repeat(count: number): string;
  trim(): string;
  trimStart(): string;
  trimEnd(): string;
  /** @deprecated Use `trimStart`. */
  trimLeft(): string;
  /** @deprecated Use `trimEnd`. */
  trimRight(): string;
  toLowerCase(): string;
  toUpperCase(): string;
  toLocaleLowerCase(): string;
  toLocaleUpperCase(): string;
  /** Whether no half of a letter stands alone. */
  isWellFormed(): boolean;
  toWellFormed(): string;

  /** One letter at a time, and not one unit of 16 bits. */
  [Symbol.iterator](): StringIterator<string>;
}

interface StringConstructor {
  new (value?: unknown): String;
  (value?: unknown): string;
  readonly prototype: String;
  fromCharCode(...codes: number[]): string;
  fromCodePoint(...points: number[]): string;
  /** For a template text with its `\` left as they are written. */
  raw(template: { readonly raw: readonly string[] | ArrayLike<string> }, ...values: unknown[]): string;
}

declare var String: StringConstructor;

interface Number {
  toString(radix?: number): string;
  toLocaleString(): string;
  toFixed(digits?: number): string;
  toExponential(digits?: number): string;
  toPrecision(digits?: number): string;
  valueOf(): number;
}

interface NumberConstructor {
  new (value?: unknown): Number;
  (value?: unknown): number;
  readonly prototype: Number;
  readonly MAX_VALUE: number;
  readonly MIN_VALUE: number;
  readonly NaN: number;
  readonly NEGATIVE_INFINITY: number;
  readonly POSITIVE_INFINITY: number;
  readonly EPSILON: number;
  readonly MAX_SAFE_INTEGER: number;
  readonly MIN_SAFE_INTEGER: number;
  isFinite(value: unknown): boolean;
  isInteger(value: unknown): boolean;
  isNaN(value: unknown): boolean;
  isSafeInteger(value: unknown): boolean;
  parseFloat(text: string): number;
  parseInt(text: string, radix?: number): number;
}

declare var Number: NumberConstructor;

interface Math {
  readonly E: number;
  readonly LN10: number;
  readonly LN2: number;
  readonly LOG2E: number;
  readonly LOG10E: number;
  readonly PI: number;
  readonly SQRT1_2: number;
  readonly SQRT2: number;
  abs(x: number): number;
  acos(x: number): number;
  acosh(x: number): number;
  asin(x: number): number;
  asinh(x: number): number;
  atan(x: number): number;
  atan2(y: number, x: number): number;
  atanh(x: number): number;
  cbrt(x: number): number;
  ceil(x: number): number;
  /** How many zeros are before the first one of the 32 bits. */
  clz32(x: number): number;
  cos(x: number): number;
  cosh(x: number): number;
  exp(x: number): number;
  expm1(x: number): number;
  floor(x: number): number;
  /** The nearest number of 32 bits. */
  fround(x: number): number;
  hypot(...values: number[]): number;
  /** Multiplies as whole numbers of 32 bits. */
  imul(x: number, y: number): number;
  log(x: number): number;
  log10(x: number): number;
  log1p(x: number): number;
  log2(x: number): number;
  max(...values: number[]): number;
  min(...values: number[]): number;
  pow(x: number, y: number): number;
  random(): number;
  round(x: number): number;
  sign(x: number): number;
  sin(x: number): number;
  sinh(x: number): number;
  sqrt(x: number): number;
  tan(x: number): number;
  tanh(x: number): number;
  trunc(x: number): number;
  readonly [Symbol.toStringTag]: string;
}

declare var Math: Math;

interface JSON {
  /** Nobody knows what is in the text, so the result has to be looked at before it is used. */
  parse(text: string, revive?: (this: unknown, key: string, value: unknown) => unknown): unknown;
  stringify(
    value: unknown,
    replace?: ((this: unknown, key: string, value: unknown) => unknown) | (string | number)[] | null,
    space?: string | number,
  ): string;
  readonly [Symbol.toStringTag]: string;
}

declare var JSON: JSON;

interface RegExpMatchArray extends Array<string> {
  index?: number;
  input?: string;
  /** The whole match. */
  0: string;
  groups?: { [name: string]: string };
  indices?: RegExpIndicesArray;
}

interface RegExpExecArray extends Array<string> {
  index: number;
  input: string;
  /** The whole match. */
  0: string;
  groups?: { [name: string]: string };
  /** Only with the flag `d`. */
  indices?: RegExpIndicesArray;
}

/** Where each group begins and ends. */
interface RegExpIndicesArray extends Array<[number, number]> {
  groups?: { [name: string]: [number, number] };
}

interface RegExpStringIterator<T> extends IteratorObject<T, BuiltinIteratorReturn, unknown> {
  [Symbol.iterator](): RegExpStringIterator<T>;
}

/** The flags are `d g i m s u y`. The device has neither the flag `v` nor `\p{...}`. */
interface RegExp {
  exec(text: string): RegExpExecArray | null;
  test(text: string): boolean;
  readonly source: string;
  readonly flags: string;
  readonly dotAll: boolean;
  readonly global: boolean;
  readonly hasIndices: boolean;
  readonly ignoreCase: boolean;
  readonly multiline: boolean;
  readonly sticky: boolean;
  readonly unicode: boolean;
  /** Where the next match is looked for, with the flag `g` or `y`. */
  lastIndex: number;
}

interface RegExpConstructor {
  new (pattern: RegExp | string, flags?: string): RegExp;
  (pattern: RegExp | string, flags?: string): RegExp;
  readonly prototype: RegExp;
}

declare var RegExp: RegExpConstructor;

/** The clock of the device has no time zone, so local time and UTC are the same. */
interface Date {
  toString(): string;
  toDateString(): string;
  toTimeString(): string;
  toLocaleString(): string;
  toLocaleDateString(): string;
  toLocaleTimeString(): string;
  toUTCString(): string;
  toISOString(): string;
  toJSON(key?: unknown): string;
  valueOf(): number;
  /** Always 0. */
  getTimezoneOffset(): number;

  getTime(): number;
  getFullYear(): number;
  getMonth(): number;
  getDate(): number;
  getDay(): number;
  getHours(): number;
  getMinutes(): number;
  getSeconds(): number;
  getMilliseconds(): number;
  getUTCFullYear(): number;
  getUTCMonth(): number;
  getUTCDate(): number;
  getUTCDay(): number;
  getUTCHours(): number;
  getUTCMinutes(): number;
  getUTCSeconds(): number;
  getUTCMilliseconds(): number;

  setTime(time: number): number;
  setFullYear(year: number, month?: number, date?: number): number;
  setMonth(month: number, date?: number): number;
  setDate(date: number): number;
  setHours(hours: number, minutes?: number, seconds?: number, milliseconds?: number): number;
  setMinutes(minutes: number, seconds?: number, milliseconds?: number): number;
  setSeconds(seconds: number, milliseconds?: number): number;
  setMilliseconds(milliseconds: number): number;
  setUTCFullYear(year: number, month?: number, date?: number): number;
  setUTCMonth(month: number, date?: number): number;
  setUTCDate(date: number): number;
  setUTCHours(hours: number, minutes?: number, seconds?: number, milliseconds?: number): number;
  setUTCMinutes(minutes: number, seconds?: number, milliseconds?: number): number;
  setUTCSeconds(seconds: number, milliseconds?: number): number;
  setUTCMilliseconds(milliseconds: number): number;

  [Symbol.toPrimitive](hint: "number"): number;
  [Symbol.toPrimitive](hint: "default" | "string"): string;
  [Symbol.toPrimitive](hint: string): string | number;
}

interface DateConstructor {
  new (): Date;
  new (value: number | string | Date): Date;
  /** January is month 0. */
  new (
    year: number,
    month: number,
    date?: number,
    hours?: number,
    minutes?: number,
    seconds?: number,
    milliseconds?: number,
  ): Date;
  (): string;
  readonly prototype: Date;
  parse(text: string): number;
  UTC(
    year: number,
    month?: number,
    date?: number,
    hours?: number,
    minutes?: number,
    seconds?: number,
    milliseconds?: number,
  ): number;
  /** Milliseconds since 1970, by the clock of the device. */
  now(): number;
}

declare var Date: DateConstructor;
