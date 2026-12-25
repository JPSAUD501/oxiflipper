// SPDX-License-Identifier: GPL-3.0-only

// Plays Momentum's Bomberduck, which runs whole: it asks for a key, waits at most 100 ms for it, and draws. Of each
// game this is written, as it is after the last key:
//
//   seed: what the random numbers begin with
//   from: the level that it starts at
//   keys: one after the other. A "." is 100 ms without a key. "37R" is Right after 37 ms, and also U, D, L, and O for
//     OK, which begins the next level, or the same one again, when the one before is over
//   level, over
//   won, died: how often, for who asks how much these games cover
//   duck: x, y, and whether it looks to the right
//   field: the rows, with a digit for each cell: 0 free, 1 a box, 2 a wall, and 3 to 5 a bomb. One that is about to go
//     off is 4 and 5 by turns, and 6 is what burned as the game ended
//   exit: x and y
//   enemy: x, y, whether it looks to the right, and how many it swallowed
//   bomb: x, y, and how many ms ago it was put there
//
// A field without a way out is laid out again until there is one, before anybody plays on it. Momentum looks at it once
// for each picture, so there it may be there for a moment.
//
// Nobody puts a bomb right beside another. In Momentum the first one makes the second invisible, and the way over it
// free, until it goes off too.

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "kit_random.h"

typedef void Canvas, Gui, ViewPort, FuriMutex, FuriMessageQueue, NotificationApp;
typedef const void* NotificationSequence[32];
typedef enum { InputKeyUp, InputKeyDown, InputKeyRight, InputKeyLeft, InputKeyOk, InputKeyBack } InputKey;
typedef enum { InputTypePress, InputTypeLong } InputType;
typedef struct {
    InputKey key;
    InputType type;
} InputEvent;
typedef enum { FuriStatusOk, FuriStatusErrorTimeout } FuriStatus;
enum { FontPrimary, GuiLayerFullscreen, FuriMutexTypeNormal, FuriWaitForever };
enum { DolphinDeedPluginGameStart, DolphinDeedPluginGameWin };
static int here;
#define furi_assert(x)
#define FURI_LOG_E(...)
#define UNUSED(x)
#define RECORD_GUI
#define RECORD_NOTIFICATION
#define furi_record_open(name) &here
#define furi_record_close(name)
#define furi_mutex_alloc(type) &here
#define furi_mutex_acquire(mutex, wait)
#define furi_mutex_release(mutex)
#define furi_mutex_free(mutex)
#define furi_message_queue_alloc(count, size) &here
#define furi_message_queue_free(queue)
#define furi_message_queue_put(queue, event, wait)
#define view_port_alloc() &here
#define view_port_draw_callback_set(port, call, context)
#define view_port_input_callback_set(port, call, context)
#define view_port_update(port)
#define view_port_free(port)
#define gui_add_view_port(gui, port, layer)
#define gui_remove_view_port(gui, port)
#define notification_message(app, sequence)
#define notification_message_block(app, sequence)
#define dolphin_deed(deed)
#define canvas_clear(canvas)
#define canvas_draw_icon(canvas, x, y, icon)
#define canvas_draw_str(canvas, x, y, text)
#define canvas_set_font(canvas, font)
static const int message_vibro_on, message_vibro_off, message_sound_off, message_delay_10, message_delay_25,
    message_delay_50, message_note_ds4;
static uint32_t clock_ms;
#define furi_get_tick() clock_ms
static FuriStatus next_key(InputEvent* event);
#define furi_message_queue_get(queue, event, wait) next_key(event)

#include "bomberduck_rules.c"

enum { STEPS = 400, WIDTH = WorldSizeX, HEIGHT = WorldSizeY };
static int left;
static int won, died;
static bool was_running;
static const int WAYS[4][2] = {{0, -1}, {0, 1}, {1, 0}, {-1, 0}};

static bool is_in(int x, int y) {
    return x >= 0 && y >= 0 && x < WIDTH && y < HEIGHT;
}

static bool is_in_reach(int x, int y) {
    for (int i = 0; i < world.bombs_count; i++) {
        if (abs(world.bombs[i].x - x) + abs(world.bombs[i].y - y) <= BombRange) {
            return true;
        }
    }
    return false;
}

// The first key of the shortest way from the duck to the exit, through the boxes, or to where no bomb reaches. -1 is
// that there is none.
static int find_way(bool to_exit) {
    int first[HEIGHT][WIDTH], queue[WIDTH * HEIGHT][2], front = 0, rear = 0;
    memset(first, -1, sizeof first);
    queue[rear][0] = player.x, queue[rear++][1] = player.y;
    while (front < rear) {
        int x = queue[front][0], y = queue[front++][1];
        if (front > 1 && (to_exit ? x == world.endx && y == world.endy : !is_in_reach(x, y))) {
            return first[y][x];
        }
        for (int way = 0; way < 4; way++) {
            int to_x = x + WAYS[way][0], to_y = y + WAYS[way][1];
            bool is_start = to_x == player.x && to_y == player.y;
            if (!is_in(to_x, to_y) || is_start || first[to_y][to_x] >= 0) {
                continue;
            }
            int cell = world.matrix[to_y][to_x];
            if (cell == 0 || to_exit && cell == 1) {
                first[to_y][to_x] = front == 1 ? way : first[y][x];
                queue[rear][0] = to_x, queue[rear++][1] = to_y;
            }
        }
    }
    return -1;
}

// -1 is none.
static int choose_key(void) {
    int any = choose(5);
    if (choose(8) == 0) {
        return any;
    }
    if (is_in_reach(player.x, player.y)) {
        return find_way(false);
    }
    if (world.bombs_count > 0) {
        return -1;
    }
    int way = find_way(true);
    if (way < 0) {
        return any;
    }
    int cell = world.matrix[player.y + WAYS[way][1]][player.x + WAYS[way][0]];
    return cell == 0 ? way : InputKeyOk;
}

static FuriStatus next_key(InputEvent* event) {
    do {
        draw_callback(&here, &here);
    } while (!BFS());
    if (was_running && !world.running) {
        bool is_there = player.x == world.endx && player.y == world.endy;
        won += is_there, died += !is_there;
    }
    was_running = world.running;
    if (left-- == 0) {
        *event = (InputEvent){InputKeyBack, InputTypeLong};
        return FuriStatusOk;
    }
    int key = world.running ? choose_key() : InputKeyOk;
    bool plants = world.running && key == InputKeyOk && world.matrix[player.y][player.x] == 0;
    if (key < 0 || plants && world.bombs_count < 2 && is_in_reach(player.x, player.y)) {
        clock_ms += 100;
        printf(" .");
        return FuriStatusErrorTimeout;
    }
    int wait = 5 + choose(95);
    clock_ms += wait;
    printf(" %d%c", wait, "UDRLO"[key]);
    *event = (InputEvent){key, InputTypePress};
    return FuriStatusOk;
}

int main(void) {
    for (int game = 0; game < 50; game++) {
        uint32_t seed = of_game = 11 + game * 7919;
        of_player = seed + 1;
        clock_ms = 100000;
        left = STEPS;
        won = died = 0;
        was_running = true;
        world.level = game % 25;
        printf("\n[game %d]\nseed: %u\nfrom: %d\nkeys:", game, seed, world.level);
        bomberduck_app(NULL);
        printf("\nlevel: %d\nover: %d\nwon: %d\ndied: %d\n", world.level, !world.running, won, died);
        printf("duck: %d %d %d\nfield:", player.x, player.y, player.side);
        for (int y = 0; y < HEIGHT; y++) {
            printf(" ");
            for (int x = 0; x < WIDTH; x++) {
                printf("%d", world.matrix[y][x]);
            }
        }
        printf("\nexit: %d %d\n", world.endx, world.endy);
        for (int i = 0; i < world.enemies_count; i++) {
            Enemy* enemy = &world.enemies[i];
            printf("enemy: %d %d %d %d\n", enemy->x, enemy->y, enemy->side, enemy->level);
        }
        for (int i = 0; i < world.bombs_count; i++) {
            printf("bomb: %d %d %d\n", world.bombs[i].x, world.bombs[i].y, clock_ms - world.bombs[i].planted);
        }
    }
}
