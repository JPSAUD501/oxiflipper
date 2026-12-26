// SPDX-License-Identifier: GPL-3.0-only

// Plays Momentum's T-Rex Runner. In the moves, o is a jump and . a tick of 50 ms. `chance` is the bytes that the game got
// from the random numbers of the chip.

#include "firmware.h"

static const Icon I_Dino, I_DinoRun0, I_DinoRun1, I_Cactus, I_HorizonLine0;
static void furi_hal_random_fill_buf(uint8_t* place, int size) {
    place[0] = chance(0);
    add(chances, "%02x", place[0]);
}
#include "game.c"

static int skill, limit, ticks, early;

static void view_port_update(ViewPort* port) {
}

static FuriStatus furi_message_queue_get(FuriMessageQueue* queue, void* place, int time) {
    GameState* state = game;
    PluginEvent event = {.type = EventTypeKey, .input = {.type = InputTypeShort, .key = InputKeyBack}};
    float pace = (state->x_speed - 15) / 20;
    bool is_on_ground = state->y_position == DINO_START_Y && state->y_speed == 0;
    if (state->lost || ticks == limit) {
        // In twentieths of a dot.
        printf("moves: %s\nchance: %s\nlost: %d\nlooks: %s\n", keys, chances, state->lost, looks);
    } else if (is_on_ground && state->has_cactus && state->cactus_position <= 30 + early * pace) {
        event.input.key = InputKeyOk;
        early = (int)(chance(1) % 100) < skill ? 5 + chance(1) % 2 : chance(1) % 5;
        strcat(keys, "o");
    } else {
        now += 50;
        on_timer(state);
        strcat(keys, ".");
        ticks++;
        if (ticks % 8 == 0 || state->lost) {
            add(looks, "%d ", (int)lroundf((DINO_START_Y - state->y_position) * 20));
            add(looks, state->has_cactus ? "%d " : "- ", state->cactus_position);
            add(looks, "%d; ", state->score);
        }
        event.type = EventTypeTick;
    }
    memcpy(place, &event, sizeof event);
    return FuriStatusOk;
}

int main(int count, char** words) {
    begin(atoi(words[1]));
    skill = atoi(words[2]);
    limit = atoi(words[3]);
    early = 6;
    trexrunner_app();
}
