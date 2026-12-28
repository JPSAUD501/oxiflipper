/**
 * Chips on two wires: SDA on pin 15, SCL on pin 16.
 *
 * An address is the one of the data sheet, of 7 bits, shifted by one to the left: 0x68 is written `0x68 << 1`. No chip
 * answers at an odd one. Times are in milliseconds, and 1 when they are left out. One call gives at most 258 bytes and
 * reads at most 256.
 */

import type { Bytes } from "../shared/bytes.js";

export * as default from "./i2c.js";

export type Data = readonly number[] | Bytes;

/** Whether a chip answers at this address. */
export declare function isDeviceReady(address: number, timeout?: number): Promise<boolean>;
/** Gives false when no chip took it. */
export declare function write(address: number, data: Data, timeout?: number): Promise<boolean>;
/** Gives undefined when no chip answered. */
export declare function read(address: number, length: number, timeout?: number): Promise<ArrayBuffer | undefined>;
/** Writes, such as the number of a register, and reads without letting go of the wires. */
export declare function writeRead(
  address: number,
  data: Data,
  length: number,
  timeout?: number,
): Promise<ArrayBuffer | undefined>;
