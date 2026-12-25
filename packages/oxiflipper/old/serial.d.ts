import type { Data } from "../modules/serial.js";

export * from "../modules/serial.js";
export * as default from "./serial.js";

export declare function write(...data: Data[]): void;

/**
 * One letter for each byte, or undefined when nothing came in time.
 *
 * Here and below, no `timeout` waits for ever. It counts in milliseconds, from the call.
 */
export declare function read(length: number, timeout?: number): string | undefined;
export declare function readBytes(length: number, timeout?: number): ArrayBuffer | undefined;
/** Up to the end of the line, which is not in the text. */
export declare function readln(timeout?: number): string | undefined;
/** Whatever is there, as soon as there is something. */
export declare function readAny(timeout?: number): string | undefined;

/**
 * Waits for a text or for bytes, and drops what comes before.
 *
 * Gives the position of the one that came, which is 0 for a single one, or undefined when none came in time.
 */
export declare function expect(
  patterns: string | readonly number[] | readonly string[] | readonly (readonly number[])[],
  timeout?: number,
): number | undefined;
