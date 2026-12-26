// SPDX-License-Identifier: GPL-3.0-only

// Plays Momentum's Arkanoid. In the moves, each letter is a turn of its loop: o throws the ball, ^ and v change the
// speed, < and > move the paddle by 8 dots, and . is none. The ball moves after each. `chance` is what the game got from
// rand, without what it asks for when a ball is lost, which it does not use.
//
// A paddle that meets a ball from the side turns it down again, and then up, for as long as they touch. The game is
// recorded up to there, and `end` says so.

#include "firmware.h"

static int last_chance;
static int given(void) {
    last_chance = chance(0) & 1;
    add(chances, "%d", last_chance);
    return last_chance;
}
#define rand given
#include "game.c"
#undef rand

static int skill, last, turns, limit, aim, waited;
static const char* end;

static void look(ArkanoidState* state) {
    add(looks, "%d ", turns);
    if (state->ball_state.released) {
        add(looks, "%d,", state->ball_state.xb);
        add(looks, "%d ", state->ball_state.yb);
    } else {
        strcat(looks, "- ");
    }
    add(looks, "%d ", state->lives);
    add(looks, "%d ", state->level);
    add(looks, "%d ", state->score);
    uint64_t wall = 0;
    for (int brick = 0; brick < 52; brick++) {
        wall |= (uint64_t)!state->brick_state.isHit[brick / 13][brick % 13] << brick;
    }
    sprintf(looks + strlen(looks), "%llx; ", (unsigned long long)wall);
}

static void view_port_update(ViewPort* port) {
    if (end) {
        return;
    }
    ArkanoidState* state = game;
    int lives = state->lives, dy = state->ball_state.dy;
    size_t before = strlen(chances);
    on_draw(NULL, state);
    if (state->lives < lives) {
        chances[before] = 0;
    }
    if (dy < 0 && state->ball_state.dy > 0 && state->ball_state.yb > 50) {
        end = "paddle";
        keys[turns] = chances[before] = 0;
        return;
    }
    turns++;
    end = state->lives == 0 ? "over" : turns == limit ? "stopped" : NULL;
    if (end || turns % 64 == 0) {
        look(state);
    }
}

static FuriStatus furi_message_queue_get(FuriMessageQueue* queue, void* place, int time) {
    ArkanoidState* state = game;
    GameEvent event = {.type = EventTypeKey, .input = {.type = InputTypePress, .key = InputKeyBack}};
    // Where it comes down, more or less, and never twice in the same place of the paddle. Who still moves when it is under
    // `last` may meet it from the side.
    int x = state->ball_state.xb, y = state->ball_state.yb;
    if (state->ball_state.dy > 0) {
        x += (61 - y) * state->ball_state.dx * (abs(state->ball_state.dx) == 2 ? 3 : 4) / 4;
        x = x < 0 ? -x : x > 126 ? 252 - x : x;
    }
    if (state->ball_state.dy < 0) {
        aim = chance(1) % 13;
    }
    bool is_near = state->ball_state.dy > 0 && y > 20 && y < last && (int)(chance(1) % 100) < skill;
    char key = '.';
    if (end || turns == 0) {
        // Back closes it, and the first turn sets the level up.
    } else if (!state->ball_state.released) {
        // Before it moves for the first time, the ball is still where the last one was lost.
        key = ++waited > 4 && chance(1) % 8 == 0 ? 'o' : chance(1) % 16 == 0 ? "^v"[chance(1) % 2] : '.';
    } else if (chance(1) % 400 == 0) {
        key = "^v"[chance(1) % 2];
    } else if (is_near && x < state->xPaddle + aim - 4 && state->xPaddle > 8) {
        key = '<';
    } else if (is_near && x > state->xPaddle + aim + 4 && state->xPaddle < 108) {
        key = '>';
    }
    switch (key) {
    case 'o':
        waited = 0;
        event.input.key = InputKeyOk;
        break;
    case '^':
        event.input.key = InputKeyUp;
        break;
    case 'v':
        event.input.key = InputKeyDown;
        break;
    case '<':
        event.input.key = InputKeyLeft;
        break;
    case '>':
        event.input.key = InputKeyRight;
        break;
    default:
        event.type = end ? EventTypeKey : EventTypeTick;
    }
    if (!end) {
        add(keys, "%c", key);
    }
    memcpy(place, &event, sizeof event);
    return FuriStatusOk;
}

int main(int count, char** words) {
    begin(atoi(words[1]));
    skill = atoi(words[2]);
    last = atoi(words[3]);
    limit = atoi(words[4]);
    arkanoid_game_app(NULL);
    printf("moves: %s\nchance: %s\nend: %s\nlooks: %s\n", keys, chances, end, looks);
}
