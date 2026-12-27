import type { Icon } from "../../modules/gui/icon.js";

export * from "../../modules/gui/icon.js";
export * as default from "./icon.js";

/** Reads a picture in the format FXBM, which the tools of Momentum make from a PNG. */
export declare function loadFxbm(path: string): Icon;
