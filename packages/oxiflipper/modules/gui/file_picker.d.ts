/** Lets the person choose a file on the card. */

export * as default from "./file_picker.js";

/**
 * Gives the path of the file, or undefined when the person went back.
 *
 * @param basePath the folder that it begins in, such as `/ext/subghz`
 * @param extension which files show: `.sub`, several with a bar between them, or `*` for all
 */
export declare function pickFile(basePath: string, extension: string): Promise<string | undefined>;
