/*
 * Blocks of bytes, and lists of numbers over them.
 *
 * After lib.es5.d.ts, lib.es2015.iterable.d.ts, lib.es2023.array.d.ts and the like of TypeScript 5.8.3, Copyright (c)
 * Microsoft Corporation, Apache-2.0. Changed: only what the device has, one description for all lists of numbers, and
 * the calls without `new` that Momentum's scripts make. See NOTICE in this folder.
 */

interface ArrayBuffer {
  readonly byteLength: number;
  slice(start?: number, end?: number): ArrayBuffer;
  readonly [Symbol.toStringTag]: "ArrayBuffer";
}

interface ArrayBufferConstructor {
  new (byteLength: number): ArrayBuffer;
  /** @deprecated Works on this device only, for the scripts of Momentum. Write `new ArrayBuffer(...)`. */
  (byteLength: number): ArrayBuffer;
  readonly prototype: ArrayBuffer;
  /** Whether it is a list of numbers over a block of bytes, or a `DataView`. */
  isView(value: unknown): value is ArrayBufferView;
}

declare var ArrayBuffer: ArrayBufferConstructor;

/** There is one kind of block: nothing here is shared between threads. */
type ArrayBufferLike = ArrayBuffer;

interface ArrayBufferView<Buffer extends ArrayBuffer = ArrayBuffer> {
  readonly buffer: Buffer;
  readonly byteLength: number;
  readonly byteOffset: number;
}

/** What all lists of numbers have. It is a type only: the device has no value with this name. */
interface TypedArray<Tag extends string, Same, Copy, Buffer extends ArrayBuffer> extends ArrayBufferView<Buffer> {
  readonly BYTES_PER_ELEMENT: number;
  readonly length: number;
  [index: number]: number;
  readonly [Symbol.toStringTag]: Tag;
  toString(): string;
  toLocaleString(): string;
  valueOf(): Same;

  at(index: number): number | undefined;
  /** Copies these numbers in, from the place `offset` on. */
  set(numbers: ArrayLike<number>, offset?: number): void;
  fill(value: number, start?: number, end?: number): this;
  copyWithin(target: number, start: number, end?: number): this;
  reverse(): this;
  /** By value, and not by text as in `Array`. */
  sort(compare?: (first: number, second: number) => number): this;
  /** A part of the same bytes. `slice` copies them. */
  subarray(start?: number, end?: number): Same;
  slice(start?: number, end?: number): Copy;
  toReversed(): Copy;
  toSorted(compare?: (first: number, second: number) => number): Copy;
  with(index: number, value: number): Copy;

  indexOf(value: number, from?: number): number;
  lastIndexOf(value: number, from?: number): number;
  includes(value: number, from?: number): boolean;
  join(separator?: string): string;
  every(test: (value: number, index: number, list: this) => unknown, thisArg?: unknown): boolean;
  some(test: (value: number, index: number, list: this) => unknown, thisArg?: unknown): boolean;
  forEach(visit: (value: number, index: number, list: this) => void, thisArg?: unknown): void;
  map(change: (value: number, index: number, list: this) => number, thisArg?: unknown): Copy;
  filter(keep: (value: number, index: number, list: this) => unknown, thisArg?: unknown): Copy;
  reduce(join: (soFar: number, value: number, index: number, list: this) => number, first?: number): number;
  reduce<U>(join: (soFar: U, value: number, index: number, list: this) => U, first: U): U;
  reduceRight(join: (soFar: number, value: number, index: number, list: this) => number, first?: number): number;
  reduceRight<U>(join: (soFar: U, value: number, index: number, list: this) => U, first: U): U;
  find(test: (value: number, index: number, list: this) => unknown, thisArg?: unknown): number | undefined;
  findIndex(test: (value: number, index: number, list: this) => unknown, thisArg?: unknown): number;
  findLast(test: (value: number, index: number, list: this) => unknown, thisArg?: unknown): number | undefined;
  findLastIndex(test: (value: number, index: number, list: this) => unknown, thisArg?: unknown): number;

  entries(): ArrayIterator<[number, number]>;
  keys(): ArrayIterator<number>;
  values(): ArrayIterator<number>;
  [Symbol.iterator](): ArrayIterator<number>;
}

interface TypedArrayConstructor<List> {
  new (length?: number): List;
  new (numbers: ArrayLike<number> | Iterable<number>): List;
  new (buffer: ArrayBuffer, byteOffset?: number, length?: number): List;
  /** @deprecated Works on this device only, for the scripts of Momentum. Write it with `new`. */
  (length?: number): List;
  /** @deprecated Works on this device only, for the scripts of Momentum. Write it with `new`. */
  (numbers: ArrayLike<number> | Iterable<number>): List;
  /** @deprecated Works on this device only, for the scripts of Momentum. Write it with `new`. */
  (buffer: ArrayBuffer, byteOffset?: number, length?: number): List;
  readonly prototype: List;
  /** How many bytes one number takes. */
  readonly BYTES_PER_ELEMENT: number;
  of(...numbers: number[]): List;
  from(numbers: ArrayLike<number> | Iterable<number>): List;
  from<T>(
    source: ArrayLike<T> | Iterable<T>,
    change: (value: T, index: number) => number,
    thisArg?: unknown,
  ): List;
}

interface Int8Array<Buffer extends ArrayBuffer = ArrayBuffer>
  extends TypedArray<"Int8Array", Int8Array<Buffer>, Int8Array, Buffer> {}
interface Uint8Array<Buffer extends ArrayBuffer = ArrayBuffer>
  extends TypedArray<"Uint8Array", Uint8Array<Buffer>, Uint8Array, Buffer> {}
/** As `Uint8Array`, but a number outside 0 to 255 becomes the nearest of the two. */
interface Uint8ClampedArray<Buffer extends ArrayBuffer = ArrayBuffer>
  extends TypedArray<"Uint8ClampedArray", Uint8ClampedArray<Buffer>, Uint8ClampedArray, Buffer> {}
interface Int16Array<Buffer extends ArrayBuffer = ArrayBuffer>
  extends TypedArray<"Int16Array", Int16Array<Buffer>, Int16Array, Buffer> {}
interface Uint16Array<Buffer extends ArrayBuffer = ArrayBuffer>
  extends TypedArray<"Uint16Array", Uint16Array<Buffer>, Uint16Array, Buffer> {}
interface Int32Array<Buffer extends ArrayBuffer = ArrayBuffer>
  extends TypedArray<"Int32Array", Int32Array<Buffer>, Int32Array, Buffer> {}
interface Uint32Array<Buffer extends ArrayBuffer = ArrayBuffer>
  extends TypedArray<"Uint32Array", Uint32Array<Buffer>, Uint32Array, Buffer> {}
interface Float32Array<Buffer extends ArrayBuffer = ArrayBuffer>
  extends TypedArray<"Float32Array", Float32Array<Buffer>, Float32Array, Buffer> {}
interface Float64Array<Buffer extends ArrayBuffer = ArrayBuffer>
  extends TypedArray<"Float64Array", Float64Array<Buffer>, Float64Array, Buffer> {}

interface Int8ArrayConstructor extends TypedArrayConstructor<Int8Array> {}
interface Uint8ArrayConstructor extends TypedArrayConstructor<Uint8Array> {}
interface Uint8ClampedArrayConstructor extends TypedArrayConstructor<Uint8ClampedArray> {}
interface Int16ArrayConstructor extends TypedArrayConstructor<Int16Array> {}
interface Uint16ArrayConstructor extends TypedArrayConstructor<Uint16Array> {}
interface Int32ArrayConstructor extends TypedArrayConstructor<Int32Array> {}
interface Uint32ArrayConstructor extends TypedArrayConstructor<Uint32Array> {}
interface Float32ArrayConstructor extends TypedArrayConstructor<Float32Array> {}
interface Float64ArrayConstructor extends TypedArrayConstructor<Float64Array> {}

declare var Int8Array: Int8ArrayConstructor;
declare var Uint8Array: Uint8ArrayConstructor;
declare var Uint8ClampedArray: Uint8ClampedArrayConstructor;
declare var Int16Array: Int16ArrayConstructor;
declare var Uint16Array: Uint16ArrayConstructor;
declare var Int32Array: Int32ArrayConstructor;
declare var Uint32Array: Uint32ArrayConstructor;
declare var Float32Array: Float32ArrayConstructor;
declare var Float64Array: Float64ArrayConstructor;

/** Reads and writes numbers of any size at any byte. Without `littleEndian` the largest byte comes first. */
interface DataView<Buffer extends ArrayBuffer = ArrayBuffer> extends ArrayBufferView<Buffer> {
  readonly [Symbol.toStringTag]: string;
  getInt8(byteOffset: number): number;
  getUint8(byteOffset: number): number;
  getInt16(byteOffset: number, littleEndian?: boolean): number;
  getUint16(byteOffset: number, littleEndian?: boolean): number;
  getInt32(byteOffset: number, littleEndian?: boolean): number;
  getUint32(byteOffset: number, littleEndian?: boolean): number;
  getFloat32(byteOffset: number, littleEndian?: boolean): number;
  getFloat64(byteOffset: number, littleEndian?: boolean): number;
  setInt8(byteOffset: number, value: number): void;
  setUint8(byteOffset: number, value: number): void;
  setInt16(byteOffset: number, value: number, littleEndian?: boolean): void;
  setUint16(byteOffset: number, value: number, littleEndian?: boolean): void;
  setInt32(byteOffset: number, value: number, littleEndian?: boolean): void;
  setUint32(byteOffset: number, value: number, littleEndian?: boolean): void;
  setFloat32(byteOffset: number, value: number, littleEndian?: boolean): void;
  setFloat64(byteOffset: number, value: number, littleEndian?: boolean): void;
}

interface DataViewConstructor {
  new (buffer: ArrayBuffer, byteOffset?: number, byteLength?: number): DataView;
  readonly prototype: DataView;
}

declare var DataView: DataViewConstructor;
