// SPDX-License-Identifier: GPL-3.0-only

// Plays Quadrastic. `chance` is what the game got from its random numbers, in order. `keys` has a letter for each step:
// < > ^ v are the arrows, and a point is none. After the step with this number, the first one being 1:
//   at: step, the score, the player, the target, and then each enemy, in quarters of a dot
//   over: step

#include "engine/entity.c"
#include "engine/game_manager.c"
#include "engine/vector.c"

static int said[4096], said_count;
static int say(void) { return said[said_count++] = chance(10000); }
#define rand say

#define random_pos target_random_pos
#include "levels/level_game/target_entity.c"
#undef random_pos
#include "levels/level_game/enemy_entity.c"
#include "levels/level_game/player_entity.c"
#include "levels/level_game/level_game.c"

void game_notify(GameContext* context, const NotificationSequence* sequence) {}
const NotificationSequence sequence_earn_point = {NULL}, sequence_game_over = {NULL};
const EntityDescription context_menu_description;
void context_menu_add_item(Entity* menu, const char* label, uint32_t index, ContextMenuItemCallback call, void* with) {}
void context_menu_back_callback_set(Entity* menu, ContextMenuBackCallback call, void* with) {}
void context_menu_reset_state(Entity* menu) {}
void game_engine_stop(GameEngine* engine) {}
void game_engine_show_fps_set(GameEngine* engine, bool show_fps) {}
Sprite* sprite_alloc(const char* path) { return NULL; }
void sprite_free(Sprite* sprite) {}
void canvas_draw_sprite(Canvas* canvas, Sprite* sprite, int32_t x, int32_t y) {}
void canvas_printf_aligned(Canvas* canvas, uint8_t x, uint8_t y, Align h, Align v, const char* format, ...) {}

static const LevelBehaviour other_level = {0};

static void print_place(Entity* entity) {
    Vector pos = entity_pos_get(entity);
    printf(" %d %d", (int)(pos.x * 4), (int)(pos.y * 4));
}

int main(int count, char** words) {
    chance_state = atoi(words[1]);
    int steps = 4000;
    GameContext game = {.difficulty = atoi(words[2])};
    GameManager* manager = game_manager_alloc();
    game_manager_game_context_set(manager, &game);
    game.levels.menu = game_manager_add_level(manager, &other_level);
    game.levels.game = game_manager_add_level(manager, &level_game);
    game.levels.game_over = game_manager_add_level(manager, &other_level);
    said_count = 0;
    game_manager_next_level_set(manager, game.levels.game);
    char* keys = calloc(steps + 1, 1);
    GameLevelContext* level = level_context_get(game.levels.game);
    uint32_t score = 0;
    printf("difficulty: %d\n", game.difficulty);
    for(int step = 1; step <= steps; step++) {
        Vector from = entity_pos_get(level->player), to = entity_pos_get(level->target);
        // Across first and then down, with a wrong key now and then.
        char key = '.';
        if(step > 1 && fabsf(to.x - from.x) > 3) {
            key = to.x < from.x ? '<' : '>';
        } else if(step > 1) {
            key = to.y < from.y ? '^' : 'v';
        }
        if(step > 1 && chance(8) == 0) key = "<>^v."[chance(5)];
        InputState input = {0};
        input.held = key == '<' ? GameKeyLeft :
                     key == '>' ? GameKeyRight :
                     key == '^' ? GameKeyUp :
                     key == 'v' ? GameKeyDown :
                                  0;
        keys[step - 1] = key;
        game_manager_input_set(manager, input);
        game_manager_update(manager);
        bool is_over = manager->next_level;
        if(is_over || game.score != score || step % 25 == 0) {
            printf("at: %d %d", step, (int)game.score);
            print_place(level->player);
            print_place(level->target);
            // Those of this step have not moved yet, and are in no list of the level.
            Entity* all[256];
            int found = 0;
            for M_EACH(item, level->enemies, EntityList_t) all[found++] = *item;
            // The list gives the last one first.
            while(found) print_place(all[--found]);
            printf("\n");
        }
        score = game.score;
        if(is_over) {
            printf("over: %d\n", step);
            break;
        }
    }
    for(int from = 0, all = strlen(keys); from < all; from += 100) printf("keys: %.100s\n", keys + from);
    for(int from = 0; from < said_count; from += 20) {
        printf("chance:");
        for(int at = from; at < said_count && at < from + 20; at++) printf(" %d", said[at]);
        printf("\n");
    }
}
