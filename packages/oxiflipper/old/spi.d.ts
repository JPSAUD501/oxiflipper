import type { Data, Settings } from "../modules/spi.js";

export * from "../modules/spi.js";
export * as default from "./spi.js";

/** Takes the bus. Has to come before everything else. `settings` are Oxiflipper only. */
export declare function acquire(settings?: Settings): void;

export declare function write(data: Data, timeout?: number): boolean;
export declare function read(length: number, timeout?: number): ArrayBuffer | undefined;
/** Writes and reads at the same time, so as many bytes come back as went out. */
export declare function writeRead(data: Data, timeout?: number): ArrayBuffer | undefined;
