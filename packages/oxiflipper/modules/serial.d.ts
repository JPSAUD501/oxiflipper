/** The serial port on the pins. */

import type { Bytes } from "../shared/bytes.js";
import type { Contract } from "./event_loop.js";

export * as default from "./serial.js";

/** How each byte is on the wire. Without it: 8 bits, no parity, 1 stop bit. */
export type Framing<StopBits extends string = "0.5" | "1" | "1.5" | "2"> = (
  | { dataBits?: "7" | "8"; parity?: "none" | "even" | "odd" }
  | { dataBits: "6"; parity: "even" | "odd" }
  | { dataBits: "9"; parity?: "none" }
) & { stopBits?: StopBits };

/** `usart` is on the pins 13 and 14. Has to come before everything else. */
export declare function setup(port: "usart", baudRate: number, framing?: Framing): void;
/** `lpuart` is on the pins 15 and 16. Has to come before everything else. */
export declare function setup(port: "lpuart", baudRate: number, framing?: Framing<"1" | "2">): void;
/** Gives the port back, so that `setup` can take one again. */
export declare function end(): void;

/** A number is one byte, and a letter goes as UTF-8. */
export type Data = string | number | readonly number[] | Bytes;

export declare function write(...data: Data[]): Promise<void>;

/**
 * One letter for each byte, or undefined when nothing came in time. `length` is 512 at most.
 *
 * Here and below, no `timeout` waits for ever. It counts in milliseconds, from the call.
 */
export declare function read(length: number, timeout?: number): Promise<string | undefined>;
export declare function readBytes(length: number, timeout?: number): Promise<ArrayBuffer | undefined>;
/** Up to the end of the line, which is not in the text. */
export declare function readln(timeout?: number): Promise<string | undefined>;
/** Whatever is there, as soon as there is something. */
export declare function readAny(timeout?: number): Promise<string | undefined>;

/**
 * Waits for a text or for bytes, and drops what comes before.
 *
 * Gives the position of the one that came, which is 0 for a single one, or undefined when none came in time.
 */
export declare function expect(
  patterns: string | readonly number[] | readonly string[] | readonly (readonly number[])[],
  timeout?: number,
): Promise<number | undefined>;

/** Something came. Oxiflipper only. */
export declare const data: Contract;
