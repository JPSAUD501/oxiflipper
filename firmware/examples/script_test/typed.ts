// SPDX-License-Identifier: GPL-3.0-only
// A script with types. The methods of lists that it uses are in a file without any.

type Pair = [name: string, count: number];

function say(pair: Pair, times: number = 2): string {
    return pair[0] + ((pair[1] as number) * times).toString();
}

const all: Array<Pair> = [["a", 1], ["b", 2]];
print(all.map((pair: Pair): string => say(pair)).join());
