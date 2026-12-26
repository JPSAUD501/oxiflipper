/** Checks that end the script when they fail. Only in test builds of the firmware, and on a computer. */

export * as default from "./tests.js";

export declare function fail(message: string): never;
export declare function assert_eq<T>(expected: T, result: T): void;
export declare function assert_float_close(expected: number, result: number, tolerance: number): void;
