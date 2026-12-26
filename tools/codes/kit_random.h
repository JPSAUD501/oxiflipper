// SPDX-License-Identifier: GPL-3.0-only

// The random numbers of crates/kit/src/random.rs, for the rules of Momentum's games.

#include <stdint.h>

static int kit_below(uint32_t* state, uint32_t count) {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    return (uint64_t)*state * count >> 32;
}

// What the game draws from.
static uint32_t of_game;

static int below(uint32_t count) {
    return kit_below(&of_game, count);
}

// From 0 to 1, and never 1.
static float share(void) {
    return (float)below(1 << 24) / (1 << 24);
}

// What whoever plays draws from, so that it does not change the game.
static uint32_t of_player;

static int choose(uint32_t count) {
    return kit_below(&of_player, count);
}
