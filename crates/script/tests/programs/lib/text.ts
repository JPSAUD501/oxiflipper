// SPDX-License-Identifier: GPL-3.0-only
export const hex = (bytes: Iterable<number>): string => [...bytes].map(byte => byte.toString(16).padStart(2, "0")).join("").toUpperCase();
export const pad = (text: string, width: number): string => text.length > width ? text.slice(0, width - 1) + "…" : text.padEnd(width);
