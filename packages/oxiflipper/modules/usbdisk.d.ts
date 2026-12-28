/** Shows an image of a drive to a computer, as a USB stick. */

import type { Contract } from "./event_loop.js";

export * as default from "./usbdisk.js";

/** Makes an empty image. `size` is in bytes, up to 2 GB. */
export declare function createImage(path: string, size: number): Promise<void>;
export declare function start(path: string): Promise<void>;
export declare function stop(): Promise<void>;
/** Whether the computer said that it is done with the drive. */
export declare function wasEjected(): boolean;
/** The computer said that it is done with the drive. Oxiflipper only. */
export declare const ejected: Contract;
