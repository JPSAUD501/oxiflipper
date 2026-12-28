/** The radio below 1 GHz: remote controls, sensors and the like. */

export * as default from "./subghz.js";

/** How a signal is on the air: AM or FM, and how wide in kHz. */
export type Modulation = "AM650" | "AM270" | "FM238" | "FM476";

export interface Settings {
  /** Without it the external radio is used when one answers. An external one that does not is an error. Oxiflipper only. */
  radio?: "internal" | "external";
}

/** Has to come before everything else. It is at 433.92 MHz then, and does nothing. */
export declare function setup(settings?: Settings): Promise<void>;
/** Lets go of the radio, which the end of the script does too. After that it can be set up again. */
export declare function end(): void;

/** Listens. `AM650` when it is left out. Only `getRssi` says what is there. */
export declare function setRx(modulation?: Modulation): void;
export declare function setIdle(): void;
/** Never `TX`: the script waits while it sends, and the radio is `IDLE` after that. */
export declare function getState(): "RX" | "TX" | "IDLE";
/** How strong the air is, in dBm, or undefined when it does not listen. */
export declare function getRssi(): number | undefined;

/** In Hz. After `transmitFile` it is the one of the file. */
export declare function getFrequency(): number;
/** Takes Hz, and gives the frequency that the radio can really have. It must not listen meanwhile. */
export declare function setFrequency(frequency: number): number;
/** Whether the radio in use is a module on the pins. */
export declare function isExternal(): boolean;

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
export declare function transmitFile(path: string, repeat?: number): Promise<boolean>;
