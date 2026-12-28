/** Pictures for the views: those of the firmware, and those of files. */

import type { IconName } from "../../shared/icon-names.js";

export type { IconName };
export * as default from "./icon.js";

declare const icon: unique symbol;

/** A picture that a view can show. */
export interface Icon {
  readonly [icon]: true;
}

/** The name that Momentum's types have for `Icon`. */
export type IconData = Icon;

export declare function getBuiltin(name: IconName): Icon;
/** Reads a picture in the format FXBM, which the tools of Momentum make from a PNG. */
export declare function loadFxbm(path: string): Promise<Icon>;
