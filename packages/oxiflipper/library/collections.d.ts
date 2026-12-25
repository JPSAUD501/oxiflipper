/*
 * Lists, maps and sets.
 *
 * After lib.es5.d.ts, lib.es2015.collection.d.ts, lib.es2023.array.d.ts, lib.esnext.collection.d.ts and the like of
 * TypeScript 5.8.3, Copyright (c) Microsoft Corporation, Apache-2.0. Changed: only what the device has, and `unknown`
 * in the places of `any`. See NOTICE in this folder.
 */

interface ArrayLike<T> {
  readonly length: number;
  readonly [index: number]: T;
}

interface ConcatArray<T> {
  readonly length: number;
  readonly [index: number]: T;
  join(separator?: string): string;
  slice(start?: number, end?: number): T[];
}

type FlatArray<List, Depth extends number> = {
  done: List;
  again: List extends ReadonlyArray<infer Inner>
    ? FlatArray<Inner, [-1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20][Depth]>
    : List;
}[Depth extends -1 ? "done" : "again"];

interface ReadonlyArray<T> {
  readonly length: number;
  readonly [index: number]: T;
  toString(): string;
  toLocaleString(): string;

  /** The item at this place. A negative one counts from the end. */
  at(index: number): T | undefined;
  concat(...items: ConcatArray<T>[]): T[];
  concat(...items: (T | ConcatArray<T>)[]): T[];
  join(separator?: string): string;
  slice(start?: number, end?: number): T[];
  indexOf(item: T, from?: number): number;
  lastIndexOf(item: T, from?: number): number;
  includes(item: T, from?: number): boolean;

  every<S extends T>(
    test: (value: T, index: number, list: readonly T[]) => value is S,
    thisArg?: unknown,
  ): this is readonly S[];
  every(test: (value: T, index: number, list: readonly T[]) => unknown, thisArg?: unknown): boolean;
  some(test: (value: T, index: number, list: readonly T[]) => unknown, thisArg?: unknown): boolean;
  forEach(visit: (value: T, index: number, list: readonly T[]) => void, thisArg?: unknown): void;
  map<U>(change: (value: T, index: number, list: readonly T[]) => U, thisArg?: unknown): U[];
  filter<S extends T>(keep: (value: T, index: number, list: readonly T[]) => value is S, thisArg?: unknown): S[];
  filter(keep: (value: T, index: number, list: readonly T[]) => unknown, thisArg?: unknown): T[];
  reduce(join: (soFar: T, value: T, index: number, list: readonly T[]) => T): T;
  reduce(join: (soFar: T, value: T, index: number, list: readonly T[]) => T, first: T): T;
  reduce<U>(join: (soFar: U, value: T, index: number, list: readonly T[]) => U, first: U): U;
  reduceRight(join: (soFar: T, value: T, index: number, list: readonly T[]) => T): T;
  reduceRight(join: (soFar: T, value: T, index: number, list: readonly T[]) => T, first: T): T;
  reduceRight<U>(join: (soFar: U, value: T, index: number, list: readonly T[]) => U, first: U): U;
  find<S extends T>(
    test: (value: T, index: number, list: readonly T[]) => value is S,
    thisArg?: unknown,
  ): S | undefined;
  find(test: (value: T, index: number, list: readonly T[]) => unknown, thisArg?: unknown): T | undefined;
  findIndex(test: (value: T, index: number, list: readonly T[]) => unknown, thisArg?: unknown): number;
  findLast<S extends T>(
    test: (value: T, index: number, list: readonly T[]) => value is S,
    thisArg?: unknown,
  ): S | undefined;
  findLast(test: (value: T, index: number, list: readonly T[]) => unknown, thisArg?: unknown): T | undefined;
  findLastIndex(test: (value: T, index: number, list: readonly T[]) => unknown, thisArg?: unknown): number;
  flatMap<U, This = undefined>(
    change: (this: This, value: T, index: number, list: T[]) => U | ReadonlyArray<U>,
    thisArg?: This,
  ): U[];
  flat<List, Depth extends number = 1>(this: List, depth?: Depth): FlatArray<List, Depth>[];

  toReversed(): T[];
  toSorted(compare?: (first: T, second: T) => number): T[];
  toSpliced(start: number, remove: number, ...items: T[]): T[];
  toSpliced(start: number, remove?: number): T[];
  /** A copy with another item at this place. */
  with(index: number, value: T): T[];

  entries(): ArrayIterator<[number, T]>;
  keys(): ArrayIterator<number>;
  values(): ArrayIterator<T>;
  [Symbol.iterator](): ArrayIterator<T>;
}

interface Array<T> {
  length: number;
  [index: number]: T;
  toString(): string;
  toLocaleString(): string;

  /** The item at this place. A negative one counts from the end. */
  at(index: number): T | undefined;
  push(...items: T[]): number;
  pop(): T | undefined;
  shift(): T | undefined;
  unshift(...items: T[]): number;
  splice(start: number, remove?: number): T[];
  splice(start: number, remove: number, ...items: T[]): T[];
  reverse(): T[];
  /** In place, by text when there is no `compare`. Equal ones keep their order. */
  sort(compare?: (first: T, second: T) => number): this;
  fill(value: T, start?: number, end?: number): this;
  copyWithin(target: number, start: number, end?: number): this;

  concat(...items: ConcatArray<T>[]): T[];
  concat(...items: (T | ConcatArray<T>)[]): T[];
  join(separator?: string): string;
  slice(start?: number, end?: number): T[];
  indexOf(item: T, from?: number): number;
  lastIndexOf(item: T, from?: number): number;
  includes(item: T, from?: number): boolean;

  every<S extends T>(test: (value: T, index: number, list: T[]) => value is S, thisArg?: unknown): this is S[];
  every(test: (value: T, index: number, list: T[]) => unknown, thisArg?: unknown): boolean;
  some(test: (value: T, index: number, list: T[]) => unknown, thisArg?: unknown): boolean;
  forEach(visit: (value: T, index: number, list: T[]) => void, thisArg?: unknown): void;
  map<U>(change: (value: T, index: number, list: T[]) => U, thisArg?: unknown): U[];
  filter<S extends T>(keep: (value: T, index: number, list: T[]) => value is S, thisArg?: unknown): S[];
  filter(keep: (value: T, index: number, list: T[]) => unknown, thisArg?: unknown): T[];
  reduce(join: (soFar: T, value: T, index: number, list: T[]) => T): T;
  reduce(join: (soFar: T, value: T, index: number, list: T[]) => T, first: T): T;
  reduce<U>(join: (soFar: U, value: T, index: number, list: T[]) => U, first: U): U;
  reduceRight(join: (soFar: T, value: T, index: number, list: T[]) => T): T;
  reduceRight(join: (soFar: T, value: T, index: number, list: T[]) => T, first: T): T;
  reduceRight<U>(join: (soFar: U, value: T, index: number, list: T[]) => U, first: U): U;
  find<S extends T>(test: (value: T, index: number, list: T[]) => value is S, thisArg?: unknown): S | undefined;
  find(test: (value: T, index: number, list: T[]) => unknown, thisArg?: unknown): T | undefined;
  findIndex(test: (value: T, index: number, list: T[]) => unknown, thisArg?: unknown): number;
  findLast<S extends T>(test: (value: T, index: number, list: T[]) => value is S, thisArg?: unknown): S | undefined;
  findLast(test: (value: T, index: number, list: T[]) => unknown, thisArg?: unknown): T | undefined;
  findLastIndex(test: (value: T, index: number, list: T[]) => unknown, thisArg?: unknown): number;
  flatMap<U, This = undefined>(
    change: (this: This, value: T, index: number, list: T[]) => U | ReadonlyArray<U>,
    thisArg?: This,
  ): U[];
  flat<List, Depth extends number = 1>(this: List, depth?: Depth): FlatArray<List, Depth>[];

  toReversed(): T[];
  toSorted(compare?: (first: T, second: T) => number): T[];
  toSpliced(start: number, remove: number, ...items: T[]): T[];
  toSpliced(start: number, remove?: number): T[];
  /** A copy with another item at this place. */
  with(index: number, value: T): T[];

  entries(): ArrayIterator<[number, T]>;
  keys(): ArrayIterator<number>;
  values(): ArrayIterator<T>;
  [Symbol.iterator](): ArrayIterator<T>;
}

interface ArrayConstructor {
  new <T>(length: number): T[];
  new <T>(...items: T[]): T[];
  <T>(length: number): T[];
  <T>(...items: T[]): T[];
  readonly prototype: unknown[];
  isArray(value: unknown): value is unknown[];
  of<T>(...items: T[]): T[];
  from<T>(source: Iterable<T> | ArrayLike<T>): T[];
  from<T, U>(source: Iterable<T> | ArrayLike<T>, change: (value: T, index: number) => U, thisArg?: unknown): U[];
}

declare var Array: ArrayConstructor;

interface MapIterator<T> extends IteratorObject<T, BuiltinIteratorReturn, unknown> {
  [Symbol.iterator](): MapIterator<T>;
}

interface ReadonlyMap<K, V> {
  readonly size: number;
  get(key: K): V | undefined;
  has(key: K): boolean;
  forEach(visit: (value: V, key: K, map: ReadonlyMap<K, V>) => void, thisArg?: unknown): void;
  entries(): MapIterator<[K, V]>;
  keys(): MapIterator<K>;
  values(): MapIterator<V>;
  [Symbol.iterator](): MapIterator<[K, V]>;
}

interface Map<K, V> {
  readonly size: number;
  get(key: K): V | undefined;
  set(key: K, value: V): this;
  has(key: K): boolean;
  delete(key: K): boolean;
  clear(): void;
  forEach(visit: (value: V, key: K, map: Map<K, V>) => void, thisArg?: unknown): void;
  entries(): MapIterator<[K, V]>;
  keys(): MapIterator<K>;
  values(): MapIterator<V>;
  [Symbol.iterator](): MapIterator<[K, V]>;
  readonly [Symbol.toStringTag]: string;
}

interface MapConstructor {
  new (): Map<unknown, unknown>;
  new <K, V>(entries?: Iterable<readonly [K, V]> | null): Map<K, V>;
  readonly prototype: Map<unknown, unknown>;
  groupBy<K, T>(items: Iterable<T>, key: (item: T, index: number) => K): Map<K, T[]>;
}

declare var Map: MapConstructor;

/** Keeps its keys in memory for as long as it lives itself. */
interface WeakMap<K extends WeakKey, V> {
  get(key: K): V | undefined;
  set(key: K, value: V): this;
  has(key: K): boolean;
  delete(key: K): boolean;
  readonly [Symbol.toStringTag]: string;
}

interface WeakMapConstructor {
  new <K extends WeakKey = WeakKey, V = unknown>(entries?: Iterable<readonly [K, V]> | null): WeakMap<K, V>;
  readonly prototype: WeakMap<WeakKey, unknown>;
}

declare var WeakMap: WeakMapConstructor;

type WeakKey = object;

interface SetIterator<T> extends IteratorObject<T, BuiltinIteratorReturn, unknown> {
  [Symbol.iterator](): SetIterator<T>;
}

/** What the operations of a set take: a set, or a map for its keys. */
interface ReadonlySetLike<T> {
  readonly size: number;
  has(value: T): boolean;
  keys(): Iterator<T>;
}

interface ReadonlySet<T> {
  readonly size: number;
  has(value: T): boolean;
  forEach(visit: (value: T, same: T, set: ReadonlySet<T>) => void, thisArg?: unknown): void;
  union<U>(other: ReadonlySetLike<U>): Set<T | U>;
  intersection<U>(other: ReadonlySetLike<U>): Set<T & U>;
  difference<U>(other: ReadonlySetLike<U>): Set<T>;
  symmetricDifference<U>(other: ReadonlySetLike<U>): Set<T | U>;
  isSubsetOf(other: ReadonlySetLike<unknown>): boolean;
  isSupersetOf(other: ReadonlySetLike<unknown>): boolean;
  isDisjointFrom(other: ReadonlySetLike<unknown>): boolean;
  entries(): SetIterator<[T, T]>;
  keys(): SetIterator<T>;
  values(): SetIterator<T>;
  [Symbol.iterator](): SetIterator<T>;
}

interface Set<T> {
  readonly size: number;
  add(value: T): this;
  has(value: T): boolean;
  delete(value: T): boolean;
  clear(): void;
  forEach(visit: (value: T, same: T, set: Set<T>) => void, thisArg?: unknown): void;
  union<U>(other: ReadonlySetLike<U>): Set<T | U>;
  intersection<U>(other: ReadonlySetLike<U>): Set<T & U>;
  difference<U>(other: ReadonlySetLike<U>): Set<T>;
  symmetricDifference<U>(other: ReadonlySetLike<U>): Set<T | U>;
  isSubsetOf(other: ReadonlySetLike<unknown>): boolean;
  isSupersetOf(other: ReadonlySetLike<unknown>): boolean;
  isDisjointFrom(other: ReadonlySetLike<unknown>): boolean;
  entries(): SetIterator<[T, T]>;
  keys(): SetIterator<T>;
  values(): SetIterator<T>;
  [Symbol.iterator](): SetIterator<T>;
  readonly [Symbol.toStringTag]: string;
}

interface SetConstructor {
  new <T = unknown>(values?: Iterable<T> | null): Set<T>;
  readonly prototype: Set<unknown>;
}

declare var Set: SetConstructor;

/** Keeps its values in memory for as long as it lives itself. */
interface WeakSet<T extends WeakKey> {
  add(value: T): this;
  has(value: T): boolean;
  delete(value: T): boolean;
  readonly [Symbol.toStringTag]: string;
}

interface WeakSetConstructor {
  new <T extends WeakKey = WeakKey>(values?: Iterable<T> | null): WeakSet<T>;
  readonly prototype: WeakSet<WeakKey>;
}

declare var WeakSet: WeakSetConstructor;
