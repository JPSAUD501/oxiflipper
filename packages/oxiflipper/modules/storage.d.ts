/** Files and folders of the card. Paths begin with `/ext`. */

import type { Bytes } from "../shared/bytes.js";

export * as default from "./storage.js";

/** `r` to read, `w` to write, `rw` for both. */
export type AccessMode = "r" | "w" | "rw";

/**
 * What to do when the file is there, and when it is not:
 *
 * - `open_existing` opens it, or fails
 * - `open_always` opens it, or makes it
 * - `open_append` is `open_always`, and begins at the end
 * - `create_new` makes it, or fails when it is there
 * - `create_always` makes it, and empties the one that is there
 */
export type OpenMode = "open_existing" | "open_always" | "open_append" | "create_new" | "create_always";

/** Seconds since 1970. */
export type Timestamp = number;

export interface FileInfo {
  /** The name in a list of `readDirectory`, and the whole path from `stat`. */
  path: string;
  /** The whole path. Oxiflipper only. */
  fullPath: string;
  isDirectory: boolean;
  /** In bytes. */
  size: number;
  /** 0 when the card has no date for it. */
  accessTime: Timestamp;
}

export interface DirectoryEntry extends FileInfo {
  /** @deprecated The name that Momentum gives to `accessTime` here. */
  timestamp: Timestamp;
}

/** In bytes. */
export interface FsInfo {
  totalSpace: number;
  freeSpace: number;
}

export interface File {
  isOpen(): boolean;
  /** Where the next read or write is, in bytes from the start. */
  tell(): number;
  size(): number;
  /** Whether it is at the end. */
  eof(): boolean;

  close(): Promise<boolean>;
  /** Gives fewer bytes when the file ends before. `ascii` is one letter for each byte. */
  read(mode: "ascii", bytes: number): Promise<string>;
  read(mode: "binary", bytes: number): Promise<ArrayBuffer>;
  /** Gives how many bytes were written. */
  write(data: string | Bytes): Promise<number>;
  /** Moves from where it is. A negative number goes back. */
  seekRelative(bytes: number): Promise<boolean>;
  seekAbsolute(bytes: number): Promise<boolean>;
  /** Ends the file where it is now. */
  truncate(): Promise<boolean>;
  /** Copies from where this file is to where the other one is. */
  copyTo(target: File, bytes: number): Promise<boolean>;
}

/** Why the last call that failed did so. Oxiflipper only. */
export declare let lastError: string | undefined;

/** Gives undefined when it cannot be opened, and `lastError` says why. */
export declare function openFile(path: string, accessMode: AccessMode, openMode: OpenMode): Promise<File | undefined>;

export declare function fileExists(path: string): Promise<boolean>;
export declare function directoryExists(path: string): Promise<boolean>;
export declare function fileOrDirExists(path: string): Promise<boolean>;
/** Gives true also when the folder was there. */
export declare function makeDirectory(path: string): Promise<boolean>;
export declare function readDirectory(path: string): Promise<DirectoryEntry[] | undefined>;
export declare function stat(path: string): Promise<FileInfo | undefined>;

/** A file, or a folder with nothing in it. What the script did not make itself goes to the trash. */
export declare function remove(path: string): Promise<boolean>;
/** A folder with everything in it. What the script did not make itself goes to the trash. */
export declare function rmrf(path: string): Promise<boolean>;
export declare function rename(from: string, to: string): Promise<boolean>;
/** Gives false when something else is at `to`, and leaves that as it was. */
export declare function copy(from: string, to: string): Promise<boolean>;

/** @param filesystem `/ext` for the card */
export declare function fsInfo(filesystem: string): Promise<FsInfo | undefined>;
/** The name without its ending, with a number after it when the name is taken. */
export declare function nextAvailableFilename(
  folder: string,
  name: string,
  extension: string,
  maxLength: number,
): Promise<string>;

/** Whether both name the same place. Letters in capitals are the same for the card. */
export declare function arePathsEqual(first: string, second: string): boolean;
export declare function isSubpathOf(parent: string, child: string): boolean;

/** Takes an image of a drive. `virtualMount` then shows its files under `/mnt`. */
export declare function virtualInit(path: string): Promise<void>;
export declare function virtualMount(): Promise<void>;
export declare function virtualQuit(): Promise<void>;
