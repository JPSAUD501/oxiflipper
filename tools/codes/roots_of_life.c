// SPDX-License-Identifier: GPL-3.0-only

// Plays the rules of Momentum's Roots of Life. Of each game this is written, as it is after the last key:
//
//   seed: what the random numbers begin with
//   keys: < > ^ v and * for OK
//   score, swaps, over
//   field: the rows, with a digit for each cell. Its bits are 8 up, 4 down, 2 left and 1 right
//   piece: where it is, x and y, and its rows in the same way
//   water: x and y of each that is left
//
// A game ends before the key that brings a piece that does not fit in the field where the last one was, because
// Momentum lets it lie partly outside and ours moves it in.

#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "kit_random.h"

typedef void FuriMutex;
typedef struct {
    int type;
} InputEvent;
typedef enum { InputKeyUp, InputKeyDown, InputKeyRight, InputKeyLeft, InputKeyOk, InputKeyBack } InputKey;
#define MIN(a, b) ((a) < (b) ? (a) : (b))
#define MAX(a, b) ((a) > (b) ? (a) : (b))

#include "roots_of_life_rules.c"

enum { MOST = 20000 };
static GameState state;
static char keys[MOST + 1];
static int count;

static void press(char key) {
    InputKey of[] = {['<'] = InputKeyLeft, ['>'] = InputKeyRight, ['^'] = InputKeyUp, ['v'] = InputKeyDown};
    ProcessRunInput(&state, key == '*' ? InputKeyOk : of[key]);
    keys[count++] = key;
}

static bool can_be_at(int x, int y) {
    int before_x = state.pX, before_y = state.pY;
    state.pX = x, state.pY = y;
    bool can = can_place_root(&state);
    state.pX = before_x, state.pY = before_y;
    return can;
}

static bool is_inside(void) {
    return state.pX + state.rootSizeX <= CELLS_X && state.pY + state.rootSizeY <= CELLS_Y;
}

// Takes the piece to one of the places where it can grow, or anywhere.
static void go(bool is_careful) {
    int to_x = choose(CELLS_X), to_y = choose(CELLS_Y);
    int found = 0;
    for (int y = 0; is_careful && y <= CELLS_Y - state.rootSizeY; y++) {
        for (int x = 0; x <= CELLS_X - state.rootSizeX; x++) {
            // Whoever leaves room for the largest piece never sees one outside.
            bool has_room = x + ROOT_SIZE_X <= CELLS_X && y + ROOT_SIZE_Y <= CELLS_Y;
            if (can_be_at(x, y) && (has_room || choose(8) == 0) && choose(++found) == 0) {
                to_x = x, to_y = y;
            }
        }
    }
    for (int i = 0; i < CELLS_X && state.pX != to_x; i++) {
        press(state.pX < to_x ? '>' : '<');
    }
    for (int i = 0; i < CELLS_Y && state.pY != to_y; i++) {
        press(state.pY < to_y ? 'v' : '^');
    }
}

static void write_cells(const char* cells, int width, int height) {
    for (int y = 0; y < height; y++) {
        printf(" ");
        for (int x = 0; x < width; x++) {
            printf("%x", cells[y * width + x]);
        }
    }
    printf("\n");
}

int main(void) {
    for (int game = 0; game < 40; game++) {
        uint32_t seed = of_game = 7 + game * 7919;
        of_player = seed + 1;
        memset(&state, 0, sizeof state);
        memset(keys, 0, sizeof keys);
        count = 0;
        game_state_init(&state);
        reset_level(&state);
        ProcessStartInput(&state, InputKeyOk);
        while (state.stage == StageRun && count < 3000) {
            go(choose(game % 4 + 2));
            GameState before = state;
            char cells[CELLS_TOTAL], root[ROOT_SIZE_X * ROOT_SIZE_Y];
            bool pickups[CELLS_TOTAL];
            int size = state.rootSizeX * state.rootSizeY;
            memcpy(cells, state.cells, sizeof cells);
            memcpy(pickups, state.pickups, sizeof pickups);
            memcpy(root, state.root, size);
            press('*');
            if (!is_inside()) {
                keys[--count] = 0;
                state = before;
                state.root = malloc(sizeof root);
                memcpy(state.cells, cells, sizeof cells);
                memcpy(state.pickups, pickups, sizeof pickups);
                memcpy(state.root, root, size);
                break;
            }
        }
        printf("\n[game %d]\nseed: %u\nkeys: %s\n", game, seed, keys);
        printf("score: %d\nswaps: %d\nover: %d\n", state.score, MAX(0, state.rerolls), state.stage == StageOver);
        printf("field:");
        write_cells(state.cells, CELLS_X, CELLS_Y);
        printf("piece: %d %d", state.pX, state.pY);
        write_cells(state.root, state.rootSizeX, state.rootSizeY);
        for (int i = 0; i < CELLS_TOTAL; i++) {
            if (state.pickups[i]) {
                printf("water: %d %d\n", i % CELLS_X, i / CELLS_X);
            }
        }
    }
}
