/** The radio below 1 GHz: remote controls, sensors and the like. */

export * as default from "./subghz.js";

/** How a signal is on the air: AM or FM, and how wide in kHz. */
export type Modulation = "AM650" | "AM270" | "FM238" | "FM476";

export interface Settings {
  /** Without it the external radio is used when one answers. Oxiflipper only. */
  radio?: "internal" | "external";
}

/** Has to come before everything else. */
export declare function setup(settings?: Settings): Promise<void>;
export declare function end(): void;

/** Listens. `AM650` when it is left out. Only `getRssi` says what is there. */
export declare function setRx(modulation?: Modulation): void;
export declare function setIdle(): void;
export declare function getState(): "RX" | "TX" | "IDLE";
/** How strong the air is, in dBm, or undefined when it does not listen. */
export declare function getRssi(): number | undefined;

/** In Hz. */
export declare function getFrequency(): number;
/** Takes Hz, and gives the frequency that the radio can really have. */
export declare function setFrequency(frequency: number): number;
/** Whether the radio in use is a module on the pins. */
export declare function isExternal(): boolean;

/**
 * Sends a `.sub` file. The person is asked first, and the display shows that it sends.
 *
 * Gives false when the person refused or stopped it.
 *
 * @param repeat how many times. Left out, a recording goes once and a known signal 10 times
 */
export declare function transmitFile(path: string, repeat?: number): Promise<boolean>;
