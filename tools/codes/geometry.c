// SPDX-License-Identifier: GPL-3.0-only

// Plays Momentum's Geometry Flip, all of it, with a level from a file. The level is chosen by itself. Then each line is
// one turn of the loop of the app: the milliseconds since the last one, and P when OK goes down, R when it repeats, U
// when it goes up, or - when nothing happens. The answer is what the turn left:
//
//     cube 40       the shape and the top of the player
//     over, or win  the end
//
// "things" answers with the level as the app keeps it, as "type x y length", and then the column where it ends. "way
// PACE" looks for a way to the end with a turn each PACE ms, and answers with its keys, one letter for each turn.

#include <ctype.h>
#include <math.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef void Canvas, FuriMessageQueue, ViewPort, Gui, Storage, Stream, FuriString, File;
typedef struct {
    int flags;
} FileInfo;
typedef int FS_Error;
typedef enum { FuriStatusOk, FuriStatusTimeout } FuriStatus;
typedef enum { InputTypePress, InputTypeRepeat, InputTypeRelease } InputType;
enum { InputKeyUp, InputKeyDown, InputKeyOk, InputKeyBack };
enum { FSE_OK, FSE_EXIST, FSF_DIRECTORY, FSAM_READ, FSOM_OPEN_EXISTING, FuriWaitForever, GuiLayerFullscreen };
enum { ColorBlack, FontPrimary, FontSecondary, AlignCenter, AlignTop };
typedef struct {
    int key;
    InputType type;
} InputEvent;

#define EXT_PATH(path) "/ext/" path
#define UNUSED(x) (void)(x)
#define MIN(a, b) ((a) < (b) ? (a) : (b))
#define MAX(a, b) ((a) > (b) ? (a) : (b))
#define FURI_LOG_I(...)
#define FURI_LOG_E(...)
#define furi_assert(x)
#define furi_record_open(name) NULL
#define furi_record_close(name)
#define furi_message_queue_alloc(count, size) NULL
#define furi_message_queue_free(queue)
#define furi_message_queue_put(queue, event, wait)
#define view_port_alloc() NULL
#define view_port_free(port)
#define view_port_update(port)
#define view_port_input_callback_set(port, call, queue)
#define gui_add_view_port(gui, port, layer)
#define gui_remove_view_port(gui, port)

// The only file in the folder is the level.
#define ARRAY_DEF(...)
typedef char* LevelFileArray_t[1];
#define LevelFileArray_init(array)
#define LevelFileArray_clear(array)
#define LevelFileArray_size(array) ((array)[0] != NULL)
#define LevelFileArray_get(array, at) (&(array)[at])
#define LevelFileArray_push_back(array, name) ((array)[0] = (name))
#define storage_common_mkdir(storage, path) FSE_EXIST
#define storage_file_alloc(storage) NULL
#define storage_file_free(file)
#define storage_dir_open(file, path) true
#define storage_dir_close(file)
static bool storage_dir_read(File* file, FileInfo* info, char* name, int size) {
    static bool was_read;
    info->flags = 0;
    strcpy(name, "level.gflvl");
    return was_read = !was_read;
}

static FILE* level;
static char text[1 << 12];
#define file_stream_alloc(storage) NULL
#define file_stream_open(stream, path, access, mode) (rewind(level), true)
#define file_stream_close(stream)
#define stream_free(stream)
#define furi_string_alloc() NULL
#define furi_string_free(line)
#define furi_string_get_cstr(line) text
// As lib/toolbox/stream/stream.c does it: the line keeps its end, and no \r gets into it.
static bool stream_read_line(Stream* stream, FuriString* line) {
    int length = 0, one;
    while ((one = getc(level)) != EOF) {
        if (one != '\r') {
            text[length++] = one;
        }
        if (one == '\n') {
            break;
        }
    }
    text[length] = 0;
    return length != 0;
}

static uint32_t now;
static uint32_t furi_get_tick(void) {
    return now;
}
static FuriStatus furi_message_queue_get(FuriMessageQueue* queue, InputEvent* event, int wait);
static void* played;
#define view_port_draw_callback_set(port, call, app) (played = (app))

#include "geometry_app.c"

typedef struct {
    char state[offsetof(GeometryDashApp, current_level)];
    int from;
    char key;
} Place;

// Turn after turn, from every place that differs enough from the others, with a key and without one. The first that
// gets to the end is the way.
static void find_way(GeometryDashApp* app, int pace) {
    enum { PLACES = 1 << 15, TURNS = 8000 };
    static Place* turns[TURNS];
    static int counts[TURNS];
    static bool was_seen[2][2][2][2][256][100];
    Place start;
    memcpy(start.state, app, sizeof start.state);
    turns[0] = &start;
    counts[0] = 1;
    for (int turn = 0; turn + 1 < TURNS && counts[turn]; turn++) {
        turns[turn + 1] = malloc(sizeof(Place) * PLACES);
        now += pace;
        memset(was_seen, 0, sizeof was_seen);
        for (int at = 0; at < 2 * counts[turn]; at++) {
            memcpy(app, turns[turn][at / 2].state, sizeof start.state);
            char key = at % 2 == 0 ? '-' : app->input_pressed ? 'U' : 'P';
            // What the loop does with OK, which is not a function of its own.
            if (key == 'U') {
                app->input_pressed = false;
            } else if (key == 'P' && app->player_mode == PlayerModeShip) {
                app->cube_velocity_y = app->ship_gravity_dir == GravityDirectionDown ? SHIP_FLY_VEL : -SHIP_FLY_VEL;
                app->input_pressed = true;
            } else if (key == 'P' && (app->is_on_ground || now - app->ground_lost_time < COYOTE_TIME_MS)) {
                app->cube_velocity_y = CUBE_JUMP_VEL;
                app->input_pressed = true;
            } else if (key == 'P') {
                continue;
            }
            process_game_logic(app, pace);
            if (app->state == GameStateWin) {
                char keys[TURNS + 1] = {0};
                keys[turn] = key;
                for (at /= 2; turn > 0; turn--) {
                    keys[turn - 1] = turns[turn][at].key;
                    at = turns[turn][at].from;
                }
                printf("%s\n", keys);
                return;
            }
            bool* is_seen = &was_seen[app->player_mode][app->ship_gravity_dir][app->input_pressed][app->is_on_ground]
                                     [(int)(app->cube_y * 4)][(int)(app->cube_velocity_y / 5) + 50];
            if (app->state == GameStatePlaying && !*is_seen && counts[turn + 1] < PLACES) {
                *is_seen = true;
                Place* next = &turns[turn + 1][counts[turn + 1]++];
                memcpy(next->state, app, sizeof next->state);
                next->from = at / 2;
                next->key = key;
            }
        }
    }
    printf("none\n");
}

static FuriStatus furi_message_queue_get(FuriMessageQueue* queue, InputEvent* event, int wait) {
    static int turn;
    turn++;
    event->key = InputKeyOk;
    if (turn <= 2) {
        // OK opens the level, and goes up again before anybody plays.
        event->type = turn == 1 ? InputTypePress : InputTypeRelease;
        return FuriStatusOk;
    }
    GeometryDashApp* app = played;
    if (turn > 3 && app->state == GameStatePlaying) {
        const char* shape = app->player_mode == PlayerModeCube ? "cube" : "ship";
        printf("%s %d\n", shape, (int)app->cube_y);
    } else if (turn > 3) {
        printf("%s\n", app->state == GameStateWin ? "win" : "over");
        exit(0);
    }
    char line[64], key;
    int passed;
    while (fgets(line, sizeof line, stdin)) {
        if (!strcmp(line, "things\n")) {
            for (int at = 0; at < app->current_level.length; at++) {
                Obstacle* one = &app->current_level.obstacles[at];
                printf("%d %d %d %d, ", one->type, one->grid_x, one->grid_y, one->length);
            }
            printf("%d\n", app->current_level.max_grid_x);
        } else if (sscanf(line, "way %d", &passed) == 1) {
            find_way(app, passed);
            exit(0);
        } else if (sscanf(line, "%d %c", &passed, &key) == 2) {
            now += passed;
            event->type = key == 'P' ? InputTypePress : key == 'R' ? InputTypeRepeat : InputTypeRelease;
            return key == '-' ? FuriStatusTimeout : FuriStatusOk;
        }
    }
    exit(0);
}

int main(int count, char** given) {
    level = fopen(given[1], "r");
    setvbuf(stdout, NULL, _IOLBF, 0);
    return geometry_dash_app(NULL);
}
