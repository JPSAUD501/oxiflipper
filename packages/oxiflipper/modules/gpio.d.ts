/** The pins at the top of the device. They work with 3.3 V. */

import type { Contract } from "./event_loop.js";

export * as default from "./gpio.js";

type PinLabel = "pa7" | "pa6" | "pa4" | "pb3" | "pb2" | "pc3" | "pc1" | "pc0";

/** A pin by its number on the case, or by the name beside it. */
export type PinName = 2 | 3 | 4 | 5 | 6 | 7 | 15 | 16 | PinLabel | Uppercase<PinLabel>;

export type Pull = "up" | "down";

export type Mode =
  | {
      direction: "out";
      /** `open_drain` only pulls down, and is what an output is when this is left out. */
      outMode?: "push_pull" | "open_drain";
      pull?: Pull;
    }
  | {
      direction: "in";
      inMode?: "analog" | "plain_digital";
      pull?: Pull;
    }
  | {
      direction: "in";
      /** For `interrupt`. Both words are the same here. */
      inMode: "interrupt" | "event";
      /** Which change counts: `rising` when it is left out. */
      edge?: "rising" | "falling" | "both";
      pull?: Pull;
    };

export interface Pin {
  /** Has to come before everything else. */
  init(mode: Mode): void;
  write(high: boolean): void;
  read(): boolean;
  /** In millivolts, in steps of 10, up to 2500. Needs `inMode: "analog"`. */
  readAnalog(): number;
  /** The level changed, and is this now. Needs `inMode: "interrupt"`. */
  interrupt(): Contract<boolean>;
  /** Only pins 2 and 4 can. */
  isPwmSupported(): boolean;
  /**
   * Switches on and off by itself.
   *
   * @param frequency in Hz
   * @param duty how much of the time it is on, 0 to 100
   */
  pwmWrite(frequency: number, duty: number): void;
  isPwmRunning(): boolean;
  pwmStop(): void;
}

export declare function get(pin: PinName): Pin;
