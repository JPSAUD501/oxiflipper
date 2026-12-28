/**
 * Chips on the bus SPI: MOSI on pin 2, MISO on pin 3, CS on pin 4, SCK on pin 5.
 *
 * Times are in milliseconds, and 1 when they are left out, beside what the bytes themselves take.
 */

import type { Bytes } from "../shared/bytes.js";

export * as default from "./spi.js";

export type Data = readonly number[] | Bytes;

export interface Settings {
  /** In Hz. The device takes the nearest speed that is not higher. */
  speed?: number;
  /** When the clock rests high (2, 3), and whether the second edge counts (1, 3). */
  mode?: 0 | 1 | 2 | 3;
  /** Whether the pin CS goes down for the chip. */
  select?: boolean;
}

/** Takes the bus. Has to come before everything else. `settings` are Oxiflipper only. */
export declare function acquire(settings?: Settings): Promise<void>;
export declare function release(): void;

export declare function write(data: Data, timeout?: number): Promise<boolean>;
export declare function read(length: number, timeout?: number): Promise<ArrayBuffer | undefined>;
/** Writes and reads at the same time, so as many bytes come back as went out. */
export declare function writeRead(data: Data, timeout?: number): Promise<ArrayBuffer | undefined>;
