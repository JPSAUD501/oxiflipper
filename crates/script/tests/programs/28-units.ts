// SPDX-License-Identifier: GPL-3.0-only
// Units in a namespace, and functions with more than one form.
namespace Units {
  export const KELVIN = 273.15;
  export type Unit = "C" | "F" | "K";
  export function convert(value: number, to: Unit): number;
  export function convert(value: string, to: Unit): string;
  export function convert(value: number | string, to: Unit): number | string {
    if (typeof value === "string") return `${convert(parseFloat(value), to).toFixed(1)} ${to}`;
    return to === "C" ? value : to === "F" ? (value * 9) / 5 + 32 : value + KELVIN;
  }
}
import convert = Units.convert;

const reads: readonly [string, number][] = [["inside", 21.5], ["outside", -40]];
for (const [place, value] of reads) console.log(place, convert(value, "F"), convert(`${value} C`, "K"));
const { min, max } = reads.reduce((all, [, value]) => ({ min: Math.min(all.min, value), max: Math.max(all.max, value) }), { min: Infinity, max: -Infinity });
console.log(min, max, (max as number)! - min);
