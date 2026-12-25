// SPDX-License-Identifier: GPL-3.0-only

// Plays the first wave of Momentum's Yappy Invaders. In the moves, < > and . say which arrow is down in a step of 30 ms,
// and o is a shot before it. `chance` is what the game got from rand.
//
// It is recorded up to where the second wave comes, which does not get harder there, or where one of our own shots goes
// through the end of a barrier, or where a yap goes past the ship. `end` says which.

#include "firmware.h"

static const Icon I_yapinvader, I_yap;
static int given(void) {
    int number = chance(0) % 10000;
    add(chances, "%d ", number);
    return number;
}
#define rand given
#include "game.c"
#undef rand

static int skill, limit, steps, hold, rest;
static char way = '.';
static size_t before;

static void view_port_update(ViewPort* port) {
}

static void press(InputKey key, InputType type) {
    InputEvent event = {.key = key, .type = type};
    on_input(&event, game);
}

static void look(GameState* state) {
    add(looks, "%d ", state->player.position.x);
    int yaps = 0, barriers = 0, first = -1;
    for (int i = ENEMIES_MAX - 1; i >= 0; i--) {
        yaps |= state->enemies[i].active << i;
        first = state->enemies[i].active ? i : first;
    }
    for (int i = 0; i < BARRIERS_MAX; i++) {
        barriers |= state->barriers[i].active << i;
    }
    add(looks, "%x ", yaps);
    add(looks, "%x ", barriers);
    add(looks, "%d ", state->score);
    if (first >= 0) {
        add(looks, "%d,", state->enemies[first].position.x);
        add(looks, "%d", state->enemies[first].position.y);
    }
    for (int i = 0; i < PROJECTILES_MAX; i++) {
        if (state->projectiles[i].active) {
            add(looks, " ^%d,", state->projectiles[i].position.x);
            add(looks, "%d", state->projectiles[i].position.y);
        }
    }
    for (int i = 0; i < ENEMY_PROJECTILES_MAX; i++) {
        if (state->enemy_projectiles[i].active) {
            add(looks, " v%d,", state->enemy_projectiles[i].position.x);
            add(looks, "%d", state->enemy_projectiles[i].position.y);
        }
    }
    strcat(looks, "; ");
}

static const char* what_ends(GameState* state) {
    for (int i = 0; i < ENEMIES_MAX && !state->game_over; i++) {
        if (state->enemies[i].active && state->enemies[i].position.y + 4 > state->player.position.y) {
            return "passed";
        }
    }
    for (int i = 0; i < PROJECTILES_MAX; i++) {
        for (int b = 0; b < BARRIERS_MAX; b++) {
            int x = state->projectiles[i].position.x - state->barriers[b].position.x;
            int y = state->projectiles[i].position.y - state->barriers[b].position.y;
            if (state->projectiles[i].active && state->barriers[b].active && x >= -3 && x < 7 && abs(y) < 3) {
                return "barrier";
            }
        }
    }
    return state->current_wave > 1 ? "wave" : NULL;
}

static void furi_delay_ms(int time) {
    GameState* state = game;
    if (steps == 0) {
        // One goes by before the first key.
        strcat(keys, ".");
        steps = 1;
    }
    const char* end = what_ends(state);
    if (end) {
        // This step is not among the moves.
        keys[before] = 0;
    } else {
        if (steps % 16 == 0 || state->game_over || steps == limit) {
            look(state);
        }
        end = state->game_over ? "over" : steps == limit ? "stopped" : NULL;
    }
    if (end) {
        printf("moves: %s\nchance: %s\nend: %s\nlooks: %s\n", keys, chances, end, looks);
        exit(0);
    }
    before = strlen(keys);
    int ship = state->player.position.x;
    if (hold-- <= 0) {
        if (way != '.') {
            press(way == '<' ? InputKeyLeft : InputKeyRight, InputTypeRelease);
        }
        way = "<>."[chance(1) % 3];
        // Away from the ends, and always long enough that it is no short press.
        way = ship < 24 ? '>' : ship > 90 ? '<' : way;
        hold = 17 + chance(1) % 4;
        if (way != '.') {
            press(way == '<' ? InputKeyLeft : InputKeyRight, InputTypePress);
        }
    }
    int place = ship % 25;
    bool is_at_end = place == 4 || (place >= 10 && place < 14);
    if (--rest <= 0 && !is_at_end && (int)(chance(1) % 100) < skill) {
        press(InputKeyOk, InputTypePress);
        press(InputKeyOk, InputTypeShort);
        press(InputKeyOk, InputTypeRelease);
        strcat(keys, "o");
        rest = 8;
    }
    add(keys, "%c", way);
    steps++;
}

int main(int count, char** words) {
    begin(atoi(words[1]));
    skill = atoi(words[2]);
    limit = atoi(words[3]);
    yapinvaders_app();
}
