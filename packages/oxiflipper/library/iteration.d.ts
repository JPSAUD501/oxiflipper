/*
 * Iterators, generators and promises.
 *
 * After lib.es2015.iterable.d.ts, lib.es2015.promise.d.ts, lib.esnext.iterator.d.ts and the like of TypeScript 5.8.3,
 * Copyright (c) Microsoft Corporation, Apache-2.0. Changed: only what the device has, and `unknown` in the places of
 * `any`. See NOTICE in this folder.
 */

interface IteratorYieldResult<T> {
  done?: false;
  value: T;
}

interface IteratorReturnResult<Return> {
  done: true;
  value: Return;
}

type IteratorResult<T, Return = unknown> = IteratorYieldResult<T> | IteratorReturnResult<Return>;

interface Iterator<T, Return = unknown, Next = unknown> {
  next(...[value]: [] | [Next]): IteratorResult<T, Return>;
  return?(value?: Return): IteratorResult<T, Return>;
  throw?(error?: unknown): IteratorResult<T, Return>;
}

interface Iterable<T, Return = unknown, Next = unknown> {
  [Symbol.iterator](): Iterator<T, Return, Next>;
}

interface IterableIterator<T, Return = unknown, Next = unknown> extends Iterator<T, Return, Next> {
  [Symbol.iterator](): IterableIterator<T, Return, Next>;
}

/** The iterators that the device makes itself, with methods that take one value at a time and build no list. */
interface IteratorObject<T, Return = unknown, Next = unknown> extends Iterator<T, Return, Next> {
  [Symbol.iterator](): IteratorObject<T, Return, Next>;
  readonly [Symbol.toStringTag]: string;

  map<U>(change: (value: T, index: number) => U): IteratorObject<U, undefined, unknown>;
  filter<S extends T>(keep: (value: T, index: number) => value is S): IteratorObject<S, undefined, unknown>;
  filter(keep: (value: T, index: number) => unknown): IteratorObject<T, undefined, unknown>;
  take(limit: number): IteratorObject<T, undefined, unknown>;
  drop(count: number): IteratorObject<T, undefined, unknown>;
  flatMap<U>(
    change: (value: T, index: number) => Iterator<U, unknown, undefined> | Iterable<U, unknown, undefined>,
  ): IteratorObject<U, undefined, unknown>;
  reduce(join: (soFar: T, value: T, index: number) => T): T;
  reduce(join: (soFar: T, value: T, index: number) => T, first: T): T;
  reduce<U>(join: (soFar: U, value: T, index: number) => U, first: U): U;
  toArray(): T[];
  forEach(visit: (value: T, index: number) => void): void;
  some(test: (value: T, index: number) => unknown): boolean;
  every(test: (value: T, index: number) => unknown): boolean;
  find<S extends T>(test: (value: T, index: number) => value is S): S | undefined;
  find(test: (value: T, index: number) => unknown): T | undefined;
}

type BuiltinIteratorReturn = intrinsic;

interface ArrayIterator<T> extends IteratorObject<T, BuiltinIteratorReturn, unknown> {
  [Symbol.iterator](): ArrayIterator<T>;
}

interface Generator<T = unknown, Return = unknown, Next = unknown> extends IteratorObject<T, Return, Next> {
  next(...[value]: [] | [Next]): IteratorResult<T, Return>;
  return(value: Return): IteratorResult<T, Return>;
  throw(error: unknown): IteratorResult<T, Return>;
  [Symbol.iterator](): Generator<T, Return, Next>;
}

interface AsyncIterator<T, Return = unknown, Next = unknown> {
  next(...[value]: [] | [Next]): Promise<IteratorResult<T, Return>>;
  return?(value?: Return | PromiseLike<Return>): Promise<IteratorResult<T, Return>>;
  throw?(error?: unknown): Promise<IteratorResult<T, Return>>;
}

interface AsyncIterable<T, Return = unknown, Next = unknown> {
  [Symbol.asyncIterator](): AsyncIterator<T, Return, Next>;
}

interface AsyncIterableIterator<T, Return = unknown, Next = unknown> extends AsyncIterator<T, Return, Next> {
  [Symbol.asyncIterator](): AsyncIterableIterator<T, Return, Next>;
}

interface AsyncIteratorObject<T, Return = unknown, Next = unknown> extends AsyncIterator<T, Return, Next> {
  [Symbol.asyncIterator](): AsyncIteratorObject<T, Return, Next>;
}

interface AsyncGenerator<T = unknown, Return = unknown, Next = unknown> extends AsyncIteratorObject<T, Return, Next> {
  next(...[value]: [] | [Next]): Promise<IteratorResult<T, Return>>;
  return(value: Return | PromiseLike<Return>): Promise<IteratorResult<T, Return>>;
  throw(error: unknown): Promise<IteratorResult<T, Return>>;
  [Symbol.asyncIterator](): AsyncGenerator<T, Return, Next>;
}

interface PromiseLike<T> {
  then<Kept = T, Failed = never>(
    kept?: ((value: T) => Kept | PromiseLike<Kept>) | null,
    failed?: ((reason: unknown) => Failed | PromiseLike<Failed>) | null,
  ): PromiseLike<Kept | Failed>;
}

interface Promise<T> {
  then<Kept = T, Failed = never>(
    kept?: ((value: T) => Kept | PromiseLike<Kept>) | null,
    failed?: ((reason: unknown) => Failed | PromiseLike<Failed>) | null,
  ): Promise<Kept | Failed>;
  catch<Failed = never>(
    failed?: ((reason: unknown) => Failed | PromiseLike<Failed>) | null,
  ): Promise<T | Failed>;
  finally(done?: (() => void) | null): Promise<T>;
  readonly [Symbol.toStringTag]: string;
}

interface PromiseFulfilledResult<T> {
  status: "fulfilled";
  value: T;
}

interface PromiseRejectedResult {
  status: "rejected";
  reason: unknown;
}

type PromiseSettledResult<T> = PromiseFulfilledResult<T> | PromiseRejectedResult;

interface PromiseWithResolvers<T> {
  promise: Promise<T>;
  resolve: (value: T | PromiseLike<T>) => void;
  reject: (reason?: unknown) => void;
}

interface PromiseConstructor {
  readonly prototype: Promise<unknown>;
  new <T>(
    start: (resolve: (value: T | PromiseLike<T>) => void, reject: (reason?: unknown) => void) => void,
  ): Promise<T>;

  resolve(): Promise<void>;
  resolve<T>(value: T): Promise<Awaited<T>>;
  resolve<T>(value: T | PromiseLike<T>): Promise<Awaited<T>>;
  reject<T = never>(reason?: unknown): Promise<T>;
  /** A promise together with the two functions that end it. */
  withResolvers<T>(): PromiseWithResolvers<T>;

  /** All the values, or the first failure. */
  all<T extends readonly unknown[] | []>(values: T): Promise<{ -readonly [Key in keyof T]: Awaited<T[Key]> }>;
  all<T>(values: Iterable<T | PromiseLike<T>>): Promise<Awaited<T>[]>;
  /** How each one ended. It never fails. */
  allSettled<T extends readonly unknown[] | []>(
    values: T,
  ): Promise<{ -readonly [Key in keyof T]: PromiseSettledResult<Awaited<T[Key]>> }>;
  allSettled<T>(values: Iterable<T | PromiseLike<T>>): Promise<PromiseSettledResult<Awaited<T>>[]>;
  /** The first one that does not fail, or an `AggregateError`. */
  any<T extends readonly unknown[] | []>(values: T): Promise<Awaited<T[number]>>;
  any<T>(values: Iterable<T | PromiseLike<T>>): Promise<Awaited<T>>;
  /** The first one that ends, well or not. */
  race<T extends readonly unknown[] | []>(values: T): Promise<Awaited<T[number]>>;
  race<T>(values: Iterable<T | PromiseLike<T>>): Promise<Awaited<T>>;
}

declare var Promise: PromiseConstructor;

/** The type that `declare let P: PromiseConstructorLike` and an async function look for. */
declare type PromiseConstructorLike = new <T>(
  start: (resolve: (value: T | PromiseLike<T>) => void, reject: (reason?: unknown) => void) => void,
) => PromiseLike<T>;
