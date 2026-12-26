// SPDX-License-Identifier: GPL-3.0-only
type Twice = { twice: (number: number) => number };

({
    twice: (number: number): number => number * 2,
}) as Twice;
