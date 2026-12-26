// SPDX-License-Identifier: GPL-3.0-only

// Plays Air Arkanoid. `keys` has a letter for each step: < and > are Left and Right, ^ is OK. After the step with this
// number, the first one being 1:
//   at: step, the ball across and down, how far it goes across and down, the paddle, and a bit for each brick that is
//       left, row by row
//   two: the same for a step in which the ball hit two bricks
//   lost: step
//   won: step
// `tilt` is the pitch of the sensor and where the paddle is with it.

#include "engine/entity.c"
#include "engine/level.c"
#include "engine/game_manager.c"
#include "engine/vector.c"
#include "levels/level_game.c"

static float pitch;
float imu_pitch_get(Imu* imu) { return pitch; }
void game_sound_play(GameContext* context, const NotificationSequence* sequence) {}
void game_engine_stop(GameEngine* engine) {}
void game_engine_show_fps_set(GameEngine* engine, bool show_fps) {}
Sprite* sprite_alloc(const char* path) { return NULL; }
void sprite_free(Sprite* sprite) {}

static const LevelBehaviour other_level = {.context_size = sizeof(LevelMessageContext)};

static Entity* find(Level* level, const EntityDescription* description) {
    FOREACH(item, level->entities) {
        if((*item)->description == description) return *item;
    }
    abort();
}

static uint64_t wall_of(Level* level) {
    uint64_t wall = 0;
    FOREACH(item, level->entities) {
        if((*item)->description == &block_desc && !level_entity_in_list_p(level->to_remove, *item)) {
            Vector pos = entity_pos_get(*item);
            wall |= 1ull << ((int)(pos.y / 6) * 9 + (int)(pos.x / 14));
        }
    }
    return wall;
}

int main(int count, char** words) {
    chance_state = atoi(words[1]);
    int misses = atoi(words[2]), steps = atoi(words[3]);
    GameContext game = {0};
    GameManager* manager = game_manager_alloc();
    game_manager_game_context_set(manager, &game);
    game.imu_present = steps == 0;
    Level* level = game.levels.game = game_manager_add_level(manager, &level_game);
    game.levels.message = game_manager_add_level(manager, &other_level);

    if(steps == 0) {
        for(pitch = -60; pitch <= 60; pitch += 7.5f) {
            game_manager_update(manager);
            printf("tilt: %.1f %.4f\n", pitch, entity_pos_get(find(level, &paddle_desc)).x);
        }
        return 0;
    }

    char* keys = calloc(steps + 1, 1);
    uint64_t wall = (1ull << 54) - 1;
    float aim = 0;
    game_manager_update(manager);
    keys[0] = '.';
    for(int step = 2; step <= steps; step++) {
        Entity* paddle = find(level, &paddle_desc);
        Entity* ball = find(level, &ball_desc);
        bool is_waiting = !((Paddle*)entity_context_get(paddle))->ball_launched;
        float x = entity_pos_get(paddle).x, to = entity_pos_get(ball).x + aim;
        InputState input = {0};
        char key = '.';
        if(is_waiting) {
            key = chance(20) ? "<>"[step / 40 % 2] : '^';
        } else if(fabsf(to - x) > 2) {
            key = to < x ? '<' : '>';
        }
        input.held = key == '<' ? GameKeyLeft : key == '>' ? GameKeyRight : 0;
        input.pressed = key == '^' ? GameKeyOk : 0;
        keys[step - 1] = key;
        game_manager_input_set(manager, input);
        Vector speed = ((Ball*)entity_context_get(ball))->speed;
        game_manager_update(manager);

        Vector place = entity_pos_get(ball), after = ((Ball*)entity_context_get(ball))->speed;
        uint64_t left = wall_of(level);
        int gone = __builtin_popcountll(wall ^ left);
        bool is_off_paddle = place.y > 55 && speed.y > 0 && after.y < 0;
        if(!is_waiting && !((Paddle*)entity_context_get(paddle))->ball_launched) {
            printf("lost: %d\n", step);
        } else if(gone || is_off_paddle || step % 50 == 0) {
            printf("%s: %d %.9g %.9g", gone > 1 ? "two" : "at", step, place.x, place.y);
            printf(" %.9g %.9g %.0f %llx\n", after.x, after.y, entity_pos_get(paddle).x, (unsigned long long)left);
        }
        if(is_off_paddle) aim = (int)chance(29) - 14 + (chance(100) < misses ? 30 : 0);
        wall = left;
        if(manager->next_level) {
            printf("won: %d\n", step);
            break;
        }
    }
    for(int from = 0, all = strlen(keys); from < all; from += 100) printf("keys: %.100s\n", keys + from);
}
