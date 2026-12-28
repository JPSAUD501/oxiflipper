import type { Settings } from "../modules/subghz.js";

export * from "../modules/subghz.js";
export * as default from "./subghz.js";

/** Has to come before everything else. */
export declare function setup(settings?: Settings): void;

/**
 * Sends a `.sub` file, and waits until all of it is out. The page of the script says that it transmits, and OK there is the
 * yes for the whole run: nothing more is asked. Back stops it at once.
 *
 * Gives false when Back stopped it and the script went on after that. It is not sent again by itself. A file that cannot be
 * sent, or not in the region of the device, is an error.
 *
 * @param repeat how many times. Left out or 0, a recording goes once, a known signal 10 times, and one that is different at
 * each press once: CAME Atomo, CAME TWEE, Hormann HSM, Nice FloR-S and Power Smart. The times of a recording are 200 ms apart
 */
export declare function transmitFile(path: string, repeat?: number): boolean;
