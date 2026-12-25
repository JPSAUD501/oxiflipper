/** The numbers of Momentum's scripts. `Math` has all of it, and is there without an import. */

export * as default from "./math.js";

/** Whether they are not further apart than `tolerance`. */
export declare function isEqual(first: number, second: number, tolerance: number): boolean;
export declare function abs(x: number): number;
export declare function acos(x: number): number;
export declare function acosh(x: number): number;
export declare function asin(x: number): number;
export declare function asinh(x: number): number;
export declare function atan(x: number): number;
export declare function atan2(y: number, x: number): number;
export declare function atanh(x: number): number;
export declare function cbrt(x: number): number;
export declare function ceil(x: number): number;
/** How many zeros are before the first one of the 32 bits. */
export declare function clz32(x: number): number;
export declare function cos(x: number): number;
export declare function exp(x: number): number;
export declare function floor(x: number): number;
export declare function log(x: number): number;
export declare function max(first: number, second: number): number;
export declare function min(first: number, second: number): number;
export declare function pow(base: number, exponent: number): number;
/** 0 to 1, and never 1 itself. */
export declare function random(): number;
export declare function sign(x: number): number;
export declare function sin(x: number): number;
export declare function sqrt(x: number): number;
export declare function trunc(x: number): number;
export declare const PI: number;
export declare const E: number;
export declare const EPSILON: number;
