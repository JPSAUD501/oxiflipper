// SPDX-License-Identifier: GPL-3.0-only

// Plays the rules of Momentum's Mine Sweeper, which are cut out of its source into minesweeper_rules.c.
//
//     program WIDTH HEIGHT DIFFICULTY SEED
//
// The first answer is the mines, and whether the app takes the field when it has to be solvable. Then each line is one
// thing that is done with a tile, "open X Y", "around X Y" or "flag X Y", with X from the left. Its answer is what came
// of it, how many tiles are to be opened, how many flags are left, and the field.

#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define MINESWEEPER_BOARD_MAX_TILES (32 * 32)
#define MINESWEEPER_SCREEN_TILE_WIDTH 16
#define MINESWEEPER_SCREEN_TILE_HEIGHT 7
#define furi_assert(x)
#define with_view_model(view, declared, code, is_new) \
    {                                                 \
        declared = view;                              \
        code;                                         \
    }

typedef void View, FuriString;
typedef void* GameScreenInputCallback;
typedef struct MineSweeperGameScreen MineSweeperGameScreen;
typedef struct {
    int nothing;
} Icon;
static const Icon* tile_icons[13];

static uint32_t chance;
static uint32_t furi_hal_random_get(void) {
    chance ^= chance << 13;
    chance ^= chance >> 17;
    return chance ^= chance << 5;
}

// As much of M*LIB as the rules ask for.
typedef struct {
    uint8_t x, y;
} Point;
typedef struct {
    Point p;
} Point_t[1];
typedef struct {
    Point_t* all;
    size_t from, to, room;
} point_deq_t[1];
typedef struct {
    bool has[256][256];
} point_set_t[1];

#define pointobj_init(point) memset(point, 0, sizeof(Point_t))
#define pointobj_set_point(point, value) ((point)->p = (value))
#define pointobj_get_point(point) ((point)->p)
#define point_deq_init(line) memset(line, 0, sizeof(point_deq_t))
#define point_deq_clear(line) free((line)->all)
#define point_deq_size(line) ((line)->to - (line)->from)
#define point_set_init(set) memset(set, 0, sizeof(point_set_t))
#define point_set_clear(set)
#define point_set_push(set, point) ((set)->has[(point)->p.x][(point)->p.y] = true)
#define point_set_cget(set, point) ((set)->has[(point)->p.x][(point)->p.y] ? (point) : NULL)

static void point_deq_push_back(point_deq_t line, const Point_t point) {
    if (line->to == line->room) {
        line->room = line->room * 2 + 64;
        line->all = realloc(line->all, line->room * sizeof(Point_t));
    }
    line->all[line->to++][0] = point[0];
}
static void point_deq_pop_front(Point_t* point, point_deq_t line) {
    (*point)[0] = line->all[line->from++][0];
}

static void mine_sweeper_short_ok_effect(void* context) {
}
static void mine_sweeper_long_ok_effect(void* context) {
}
static void mine_sweeper_flag_effect(void* context) {
}
static void mine_sweeper_win_effect(void* context) {
}
static void mine_sweeper_led_set_rgb(void* context, int red, int green, int blue) {
}

#include "minesweeper_rules.c"

int main(int count, char** words) {
    static MineSweeperGameScreenModel model;
    MineSweeperGameScreen screen = {.view = &model};
    model.board_width = atoi(words[1]);
    model.board_height = atoi(words[2]);
    model.board_difficulty = atoi(words[3]);
    chance = strtoul(words[4], NULL, 10) * 2654435761u | 1;
    setup_board(&screen);

    int tiles = model.board_width * model.board_height;
    for (int i = 0; i < tiles; i++) {
        putchar(model.board[i].tile_type == MineSweeperGameScreenTileMine ? '*' : '.');
    }
    memcpy(board_t, model.board, sizeof board_t);
    printf(" %s\n", check_board_with_verifier(board_t, model.board_width, model.board_height, model.mines_left) ? "yes" : "no");
    fflush(stdout);

    char what[16];
    int x, y;
    while (scanf("%15s %d %d", what, &x, &y) == 3) {
        // The app counts rows in x.
        model.curr_pos = (CurrentPosition){.x_abs = y, .y_abs = x};
        int came = *what == 'o' ? handle_short_ok_input(&screen, &model) :
                   *what == 'a' ? handle_long_ok_input(&screen, &model) :
                                  handle_long_back_flag_input(&screen, &model);
        printf("%s %d %d ", came < 0 ? "lost" : came ? "won" : "on", model.tiles_left, model.flags_left);
        for (int i = 0; i < tiles; i++) {
            MineSweeperTile* tile = &model.board[i];
            bool is_mine = tile->tile_type == MineSweeperGameScreenTileMine;
            putchar(tile->tile_state == MineSweeperGameScreenTileStateFlagged   ? 'F' :
                    tile->tile_state == MineSweeperGameScreenTileStateUncleared ? '#' :
                    is_mine                                                     ? '*' :
                                                                                  '0' + tile->tile_type - 1);
        }
        puts("");
        fflush(stdout);
    }
}
