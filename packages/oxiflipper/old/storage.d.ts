import type { AccessMode, DirectoryEntry, FileInfo, FsInfo, OpenMode } from "../modules/storage.js";
import type { Bytes } from "../shared/bytes.js";

export * from "../modules/storage.js";
export * as default from "./storage.js";

export interface File {
  isOpen(): boolean;
  /** Where the next read or write is, in bytes from the start. */
  tell(): number;
  size(): number;
  /** Whether it is at the end. */
  eof(): boolean;

  close(): boolean;
  /** Gives fewer bytes when the file ends before. `ascii` is one letter for each byte. */
  read(mode: "ascii", bytes: number): string;
  read(mode: "binary", bytes: number): ArrayBuffer;
  /** Gives how many bytes were written. */
  write(data: string | Bytes): number;
  /** Moves from where it is. A negative number goes back. */
  seekRelative(bytes: number): boolean;
  seekAbsolute(bytes: number): boolean;
  /** Ends the file where it is now. */
  truncate(): boolean;
  /** Copies from where this file is to where the other one is. */
  copyTo(target: File, bytes: number): boolean;
}

/** Gives undefined when it cannot be opened, and `lastError` says why. */
export declare function openFile(path: string, accessMode: AccessMode, openMode: OpenMode): File | undefined;

export declare function fileExists(path: string): boolean;
export declare function directoryExists(path: string): boolean;
export declare function fileOrDirExists(path: string): boolean;
/** Gives true also when the folder was there. */
export declare function makeDirectory(path: string): boolean;
export declare function readDirectory(path: string): DirectoryEntry[] | undefined;
export declare function stat(path: string): FileInfo | undefined;

/** A file, or a folder with nothing in it. What the script did not make itself goes to the trash. */
export declare function remove(path: string): boolean;
/** A folder with everything in it. What the script did not make itself goes to the trash. */
export declare function rmrf(path: string): boolean;
export declare function rename(from: string, to: string): boolean;
/** Gives false when something else is at `to`, and leaves that as it was. */
export declare function copy(from: string, to: string): boolean;

/** @param filesystem `/ext` for the card */
export declare function fsInfo(filesystem: string): FsInfo | undefined;
/** The name without its ending, with a number after it when the name is taken. */
export declare function nextAvailableFilename(
  folder: string,
  name: string,
  extension: string,
  maxLength: number,
): string;

/** Takes an image of a drive. `virtualMount` then shows its files under `/mnt`. */
export declare function virtualInit(path: string): void;
export declare function virtualMount(): void;
export declare function virtualQuit(): void;
