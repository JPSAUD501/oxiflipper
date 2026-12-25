// SPDX-License-Identifier: GPL-3.0-only

// Air Labyrinth. `wall` is the left, the top and the size of each, in dots. `go` is the arrows, or the tilt with the
// one pace that it has each way, to the right and down, for this many steps, and where the ball is then. It hits
// nothing on its way, because there our game does something else.

#include "engine/entity.c"
#include "engine/level.c"
#include "engine/game_manager.c"
#include "engine/vector.c"
// The game and the engine have one with this name.
#define level_alloc walls_alloc
#include "game.c"

static float pitch, roll;
Imu* imu_alloc(void) { return NULL; }
void imu_free(Imu* imu) {}
bool imu_present(Imu* imu) { return true; }
float imu_pitch_get(Imu* imu) { return pitch; }
float imu_roll_get(Imu* imu) { return roll; }
float imu_yaw_get(Imu* imu) { return 0; }
void game_engine_stop(GameEngine* engine) {}
void game_engine_show_fps_set(GameEngine* engine, bool show_fps) {}
Sprite* sprite_alloc(const char* path) { return NULL; }
void sprite_free(Sprite* sprite) {}
void canvas_draw_sprite(Canvas* canvas, Sprite* sprite, int32_t x, int32_t y) {}

static GameManager* manager;
static GameContext context;

static void go(const char* kind, int across, int down, int steps) {
    InputState input = {0};
    pitch = roll = 0;
    if(kind[0] == 'a') {
        input.held = (across < 0 ? GameKeyLeft : across > 0 ? GameKeyRight : 0) |
                     (down < 0 ? GameKeyUp : down > 0 ? GameKeyDown : 0);
    } else {
        // Just over where it begins.
        pitch = across * -9.5f;
        roll = down > 0 ? -5.5f : down < 0 ? 20.5f : 0;
    }
    game_manager_input_set(manager, input);
    for(int step = 0; step < steps; step++) game_manager_update(manager);
    FOREACH(item, manager->current_level->entities) {
        if((*item)->description == &player_desc) {
            Vector pos = entity_pos_get(*item);
            printf("go: %s %d %d %d %d %d\n", kind, across, down, steps, (int)pos.x, (int)pos.y);
        }
    }
}

int main(int count, char** words) {
    manager = game_manager_alloc();
    game_manager_game_context_set(manager, &context);
    game.start(manager, &context);
    bool is_tilt = words[1][0] == 't';
    if(!is_tilt) {
        // The walls come with the first step.
        game_manager_update(manager);
        FOREACH(item, manager->current_level->entities) {
            if((*item)->description == &wall_desc) {
                WallContext* wall = entity_context_get(*item);
                Vector pos = entity_pos_get(*item);
                printf("wall: %d %d", (int)(pos.x - wall->width / 2), (int)(pos.y - wall->height / 2));
                printf(" %d %d\n", (int)wall->width, (int)wall->height);
            }
        }
    }
    // Out of the maze on its left.
    const int way[][3] = {{-1, 0, 44}, {0, 1, 16}, {1, 0, 14}, {0, 1, 8}, {-1, 0, 24}, {0, -1, 8}, {-1, 0, 6}};
    for(size_t at = 0; at < COUNT_OF(way); at++) {
        // The arrows and the tilt down take two steps for a dot.
        int pace = is_tilt && way[at][0] ? 1 : 2;
        go(words[1], way[at][0], way[at][1], way[at][2] * pace);
    }
    if(context.score) abort();
}
