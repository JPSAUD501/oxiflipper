/*
 * What scripts expect everywhere, and what is not in the standard of the language.
 */

/**
 * `warn` and `error` write on the page of the script, after `!`. `log`, `info` and `debug` show nowhere yet, because the log
 * of the device has no way in for a script: `print` is for what the person reads.
 */
interface Console {
  log(...values: unknown[]): void;
  info(...values: unknown[]): void;
  warn(...values: unknown[]): void;
  error(...values: unknown[]): void;
  debug(...values: unknown[]): void;
}

declare var console: Console;

/** Calls the function once, after this many milliseconds. Gives the number that `clearTimeout` takes. */
declare function setTimeout(callback: () => void, milliseconds?: number): number;
/** Calls the function each time that this many milliseconds went by. Gives the number that `clearInterval` takes. */
declare function setInterval(callback: () => void, milliseconds?: number): number;
declare function clearTimeout(timer: number | undefined): void;
declare function clearInterval(timer: number | undefined): void;
/** Calls the function as soon as the code that runs now came to its end. */
declare function queueMicrotask(callback: () => void): void;

/** A copy all the way down of plain values, lists, `Map`, `Set`, `Date` and blocks of bytes. */
declare function structuredClone<T>(value: T): T;

/** Bytes, written as a text of one letter for each, to base64. */
declare function btoa(bytes: string): string;
/** Base64 to a text with one letter for each byte. */
declare function atob(base64: string): string;

/** A text to its bytes in UTF-8. */
interface TextEncoder {
  encode(text?: string): Uint8Array;
}

interface TextEncoderConstructor {
  new (): TextEncoder;
  readonly prototype: TextEncoder;
}

declare var TextEncoder: TextEncoderConstructor;

/** Bytes in UTF-8 to their text. No other encoding is here. */
interface TextDecoder {
  decode(bytes?: ArrayBuffer | ArrayBufferView): string;
}

interface TextDecoderConstructor {
  new (encoding?: "utf-8" | "utf8"): TextDecoder;
  readonly prototype: TextDecoder;
}

declare var TextDecoder: TextDecoderConstructor;
