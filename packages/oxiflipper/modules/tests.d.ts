/** A check that fails throws, which ends a script that does not catch it. */

export * as default from "./tests.js";

export declare function fail(message: string): never;
export declare function assert_eq<T>(expected: T, result: T): void;
export declare function assert_float_close(expected: number, result: number, tolerance: number): void;
