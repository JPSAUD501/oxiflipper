// SPDX-License-Identifier: GPL-3.0-only

// Plays Momentum's Flappy Bird. In the moves, ^ is a flap and . a tick. `gaps` is where each gap begins. `heights` is where
// the bird is before each eighth tick, and at the end. `saved` is what is in flappy_high.save then. Without a game, it
// says which best Momentum reads from a file with these bytes.

#include "firmware.h"

static const Icon I_bird_01, I_bird_02, I_bird_03, I_yapper_01, I_yapper_02, I_yapper_03;
static const Icon I_yappyghost_01, I_yappyghost_02, I_yappyghost_03;
static long given(void) {
    return chance(0);
}
#define random given
#include "game.c"
#undef random

static int bird, skill, limit, ticks, pipes;
static bool is_ready;

static void view_port_update(ViewPort* port) {
}

static FuriStatus furi_message_queue_get(FuriMessageQueue* queue, void* place, int time) {
    GameState* state = game;
    GameEvent event = {.type = EventTypeKey, .input = {.type = InputTypePress, .key = InputKeyBack}};
    if (state->state == GameStateGameOver || ticks == limit) {
        printf("bird: %d\nmoves: %s\ngaps: %s\npoints: %d\n", bird, keys, chances, state->points);
        printf("over: %d\nheights: %s%d\nsaved: ", state->state == GameStateGameOver, looks, state->bird.point.y);
        for (int i = 0; i < saved_size; i++) {
            printf("%02x", saved[i]);
        }
        printf(saved_size ? "\n" : "none\n");
    } else if (!is_ready && !state->in_bird_select && (int)state->selected_bird != bird) {
        event.input.key = InputKeyUp;
    } else if (!is_ready && (int)state->selected_bird != bird) {
        event.input.key = InputKeyRight;
    } else if (!is_ready) {
        event.input.key = InputKeyOk;
        is_ready = !state->in_bird_select;
    } else {
        while (pipes < state->pilars_count) {
            pipes++;
            add(chances, "%d ", state->pilars[pipes % FLAPPY_PILAR_MAX].height);
        }
        // The pipe that is next, and how low the bird may be there.
        int nearest = 1000, low = 40;
        for (int i = 0; i < FLAPPY_PILAR_MAX; i++) {
            PILAR* pipe = &state->pilars[i];
            if (pipe->visible && pipe->point.x > 5 && pipe->point.x < nearest) {
                nearest = pipe->point.x;
                low = pipe->height + get_gap_height(bird);
            }
        }
        CharacterDimensions body = character_dimensions[bird];
        int bottom = FLIPPER_LCD_HEIGHT - body.height + body.hitbox_y_offset + body.hitbox_height;
        low = low < bottom ? low : bottom;
        int next = state->bird.point.y + state->bird.gravity + 0.15f;
        bool is_low = next + body.hitbox_y_offset + body.hitbox_height > low - 3 && state->bird.gravity > 0;
        if (ticks && keys[strlen(keys) - 1] != '^' && (is_low ^ ((int)(chance(1) % 1000) >= skill))) {
            event.input.key = state->points % 2 ? InputKeyUp : InputKeyOk;
            strcat(keys, "^");
        } else {
            event.type = EventTypeTick;
            strcat(keys, ".");
            ticks++;
        }
        // The height before it, for each eighth tick.
        if (event.type == EventTypeTick && ticks % 8 == 0) {
            add(looks, "%d ", state->bird.point.y);
        }
    }
    memcpy(place, &event, sizeof event);
    return FuriStatusOk;
}

int main(int count, char** words) {
    begin(atoi(words[1]));
    bird = atoi(words[2]);
    skill = atoi(words[3]);
    limit = atoi(words[4]);
    for (const char* byte = words[5]; *byte; byte += 2) {
        sscanf(byte, "%2hhx", &saved[saved_size++]);
    }
    if (limit == 0) {
        if (saved_size) {
            printf("bytes: %s\n", words[5]);
        }
        printf("best: %d\n", flappy_game_load_score());
        return 0;
    }
    flappy_game_app(NULL);
}
