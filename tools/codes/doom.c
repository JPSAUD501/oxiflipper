// SPDX-License-Identifier: GPL-3.0-only

// The whole game of Momentum's DOOM, over stand-ins for the firmware, in a level of ours. doom.py builds it, gives it
// the level and the keys, and says what is in the lines.

#include "arcade/firmware.h"

static const int message_note_c3, message_delay_100;
static const Icon I_fire_inv, I_gun_inv, I_gun_mask_inv, I_logo_inv;
enum { imp_inv, imp_mask_inv, fireball, fireball_mask, item, item_mask };
enum {
    BMP_FIREBALL_HEIGHT = 1,
    BMP_FIREBALL_WIDTH = 1,
    BMP_FIRE_HEIGHT = 1,
    BMP_FIRE_WIDTH = 1,
    BMP_GUN_HEIGHT = 1,
    BMP_GUN_WIDTH = 1,
    BMP_IMP_HEIGHT = 1,
    BMP_IMP_WIDTH = 1,
    BMP_ITEMS_HEIGHT = 1,
    BMP_ITEMS_WIDTH = 1,
    GRADIENT_COUNT = 8,
};
#define clearRect nothing
#define drawBitmap nothing
#define drawSprite nothing
#define drawText nothing
#define drawTextSpace nothing
#define drawVLine nothing
#define getActualFps() 0

#include "game/constants.h"
#include "game/types.h"
#include "game/types.c"
#include "game/entities.h"
#include "game/entities.c"
static uint8_t sto_level_1[LEVEL_SIZE];
static double delta = 1;
static uint8_t zbuffer[128];
#include "game/doom.c"

static void view_port_update(ViewPort* port) {
}
static void furi_delay_ms(int time) {
}
static FuriStatus furi_message_queue_get(FuriMessageQueue* queue, void* event, int time) {
    return FuriStatusOk;
}

/// Its rows count upwards, and ours downwards.
static long down(double y) {
    return lround((LEVEL_HEIGHT - y) * 65536);
}

/// With wall all around, and the first row on top.
static void draw_level(const char* rows) {
    const char letters[] = ".PEDLXMK#";
    const uint8_t blocks[] = {0, 1, 2, 4, 5, 7, 8, 9, 15};
    memset(sto_level_1, 0xff, sizeof(sto_level_1));
    int x = 0, row = 0;
    for (; *rows; rows++, x++) {
        if (*rows == ' ') {
            x = -1;
            row++;
            continue;
        }
        uint8_t block = blocks[strchr(letters, *rows) - letters];
        uint8_t* place = &sto_level_1[(row * LEVEL_WIDTH + x) / 2];
        *place = x % 2 ? (*place & 0xf0) | block : (*place & 0x0f) | block << 4;
    }
}

static char people[1 << 16], healths[1 << 14], founds[1 << 14], guns[1 << 14], foes[1 << 16];

static void look(PluginState* state) {
    const char* moods[] = {"stands", "walks", "fires", "reaches", "hurts", "dead"};
    double turn = -atan2(state->player.dir.y, state->player.dir.x) / (2 * M_PI);
    add(people, "%d,", lround(state->player.pos.x * 65536));
    add(people, "%d,", down(state->player.pos.y));
    add(people, "%d ", lround((turn < 0 ? turn + 1 : turn) * 65536) % 65536);
    add(healths, "%d ", state->player.health);
    add(founds, "%d ", state->player.keys);
    add(guns, "%d ", state->gun_pos);
    for (int i = 0; i < state->num_entities; i++) {
        Entity* entity = &state->entity[i];
        if (uid_get_type(entity->uid) == E_ENEMY) {
            strcat(foes, moods[entity->state]);
            add(foes, ",%d,", entity->health);
            add(foes, "%d ", lround(entity->pos.x * 65536));
            return;
        }
    }
    strcat(foes, "unseen ");
}

int main(int count, char** words) {
    PluginState* state = calloc(1, sizeof(PluginState));
    doom_state_init(state);
    state->mutex = something;
    state->scene = GAME_PLAY;
    draw_level(words[1]);
    initializeLevel(sto_level_1, state);
    state->player.health = atoi(words[2]);
    render_callback(something, state);
    look(state);
    for (int at = 3; at < count; at++) {
        char key = words[at][0];
        for (int ticks = atoi(words[at] + 1); ticks > 0; ticks--) {
            state->up = key == 'U';
            state->down = key == 'D';
            state->left = key == 'L';
            state->right = key == 'R';
            // Only as the key goes down. A second time would take the first one back.
            state->fired |= key == 'O' && ticks == atoi(words[at] + 1);
            now += 83;
            doom_game_tick(state);
            render_callback(something, state);
            look(state);
        }
    }
    printf("people: %s\nhealths: %s\nfound: %s\nguns: %s\nfoes: %s\nwalls:", people, healths, founds, guns, foes);
    for (int x = 0; x < SCREEN_WIDTH / RES_DIVIDER; x++) {
        printf(" %d", zbuffer[x]);
    }
    printf("\n");
    return 0;
}
