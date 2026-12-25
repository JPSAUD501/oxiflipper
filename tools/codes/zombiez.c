// SPDX-License-Identifier: GPL-3.0-only

// Plays the rules of Momentum's Zombiez, step by step. Each line is the lives to begin with, the seed of chance, and
// what happens: ^ and v for the keys that move the person, ! to shoot, r to reload, and . or : for a step, when the
// clock of the device is at an odd or an even millisecond. Whether a key counts is decided in the loop of the app, so
// those few lines are here again.
//
// The answer has a line for each step: the lives, the points, how many shots were used, whether it is over, where the
// person is, the shots, the zombies, and the heights that chance gave to new ones. A dash is a place with nobody.

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef void Canvas, FuriMutex, FuriMessageQueue;
typedef struct {
    int type;
} InputEvent;
enum { ColorWhite, ColorBlack, FontPrimary, FontSecondary, AlignLeft, AlignRight, AlignBottom, AlignCenter };
enum { FuriWaitForever };
#define furi_assert(x)
// The pictures. What draws is never called.
static uint8_t zombie_array[2][8][5], heart_array[5][5][5];

static uint32_t now, seed;
static uint32_t furi_get_tick(void) {
    return now;
}
static int heights[8], came;
static int given(void) {
    seed = seed * 1103515245 + 12345;
    int number = seed >> 16 & 0x7fff;
    heights[came++] = number % 53 + 5;
    return number;
}
#define rand given
#include "zombiez_rules.c"
#undef rand

static void print_place(const Point* place, char ends) {
    if (place) {
        printf("%d,%d%c", place->x, place->y, ends);
    } else {
        printf("-%c", ends);
    }
}

int main(void) {
    static char line[1 << 16];
    while (fgets(line, sizeof line, stdin)) {
        char* moves;
        PluginState state = {0};
        zombiez_state_init(&state);
        state.player.hp = strtol(line, &moves, 10);
        seed = strtoul(moves, &moves, 10);
        for (moves++; *moves && *moves != '\n'; moves++) {
            Point* player = &state.player.position;
            switch (*moves) {
            case '^':
                player->y -= player->y > MIN_Y;
                break;
            case 'v':
                player->y += player->y < MAX_Y;
                break;
            case '!':
                state.input_shoot |= state.projectiles_count < PROJECTILES_MAX;
                break;
            case 'r':
                if (state.projectiles_count >= PROJECTILES_MAX) {
                    state.projectiles_count = 0;
                    state.player.hp++;
                }
                break;
            default:
                now = *moves == ':' ? 2 : 1;
                came = 0;
                tick(&state);
                printf("%d %d %d ", state.player.hp, state.score, (int)state.projectiles_count);
                printf("%d %d ", state.game_state == GameStateGameOver, player->y);
                for (int i = 0; i < PROJECTILES_MAX; i++) {
                    Projectile* shot = state.projectiles[i];
                    print_place(shot ? &shot->position : NULL, i < PROJECTILES_MAX - 1 ? ';' : ' ');
                }
                for (int i = 0; i < ZOMBIES_MAX; i++) {
                    Zombie* zombie = state.zombies[i];
                    print_place(zombie ? &zombie->position : NULL, i < ZOMBIES_MAX - 1 ? ';' : ' ');
                }
                for (int i = 0; i < came; i++) {
                    printf("%d;", heights[i]);
                }
                printf("-\n");
            }
        }
        printf("\n");
    }
}
