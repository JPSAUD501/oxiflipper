// SPDX-License-Identifier: GPL-3.0-only

// Plays the rules of Momentum's Heap Defence. The arguments are the seed of chance, whether the boxes come where rows
// get full, and what happens: L, R and U for the keys as they go down, . for a step, and * for the end of the picture of
// a box that breaks, which is when the app takes it away.
//
// The first line of the answer is what was done, the second the boxes that chance gave, as a column in hex and a kind,
// and then there is one for every 16 steps, and one for the last: the full rows so far, whether the person was hit, the
// person (column, row, the way of the step, the ticks of the jump and of the step, and 1, 0 or -1 for up, neither or
// down), and the rows of the field from the top. Each box has its kind, 0 when it breaks, and how far it still has to
// fall as a letter from a to k. A dot is no box.
//
// Momentum looks at the row over the top when the person jumps in the highest one, which is memory of something else, and
// it waits for ever for a free column when there is none. The first is left out, and is not in what was done. The second
// ends the game.

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>

typedef struct Icon Icon;
typedef struct IconAnimation IconAnimation;
typedef void FuriMutex;
static char A_HD_BoxDestroyed_10x10, I_Box1_10x10, I_Box2_10x10, I_Box3_10x10, I_Box4_10x10, I_Box5_10x10;
static char A_HD_start_128x64, A_HD_game_over_128x64, A_HD_person_left_10x20, A_HD_person_right_10x20;
#define icon_animation_alloc(picture) NULL
#define icon_animation_start(animation)
#define icon_animation_stop(animation)
#define icon_animation_free(animation)
#define furi_assert(x)
#define FURI_LOG_W(...)
typedef enum { InputKeyUp, InputKeyDown, InputKeyRight, InputKeyLeft, InputKeyOk, InputKeyBack } InputKey;
typedef struct {
    InputKey key;
} InputEvent;

static int given(void);
#define rand given
#include "heap_defence_rules.c"
#undef rand

static uint32_t seed;
static bool is_kind;
static GameState* game;
static char boxes_came[1 << 12];

static int chance(int count) {
    seed = seed * 1103515245 + 12345;
    return (seed >> 16 & 0x7fff) % count;
}

// How bad it is to have a box here, for who wants a full row and nobody hurt.
static int cost(int x) {
    int count = 0;
    for (int y = 1; y < Y_FIELD_SIZE; y++) {
        count += game->field[y][x].exists;
    }
    return count + 10 * (x == game->person->p.x) + 20 * game->field[1][x].exists;
}

// The app asks for a column until it is free, and then for a kind.
static int given(void) {
    static bool wants_kind;
    if (wants_kind) {
        wants_kind = false;
        int kind = chance(5);
        sprintf(boxes_came + strlen(boxes_came), "%d", kind + 1);
        return kind;
    }
    int column = chance(X_FIELD_SIZE);
    for (int i = 1; is_kind && i < X_FIELD_SIZE; i++) {
        int other = (column + i) % X_FIELD_SIZE;
        column = cost(other) < cost(column) ? other : column;
    }
    if (!game->field[1][column].exists) {
        wants_kind = true;
        sprintf(boxes_came + strlen(boxes_came), " %x", column);
    }
    return column;
}

static char seen[1 << 16];
static void see(int rows, bool is_hit) {
    char* at = seen + strlen(seen);
    Person* person = game->person;
    at += sprintf(at, "%d %d %d,%d,%d,", rows, is_hit, person->p.x, person->p.y, person->x_direction);
    at += sprintf(at, "%d,%d,%d ", person->j_tick, person->h_tick, person->states);
    for (int y = 1; y < Y_FIELD_SIZE; y++) {
        for (int x = 0; x < X_FIELD_SIZE; x++) {
            Box box = game->field[y][x];
            at += box.exists ? sprintf(at, "%d%c", box.box_id, 'a' + box.offset) : sprintf(at, ".");
        }
        at += sprintf(at, y == Y_LAST ? "\n" : "/");
    }
}

int main(int count, char** arguments) {
    seed = strtoul(arguments[1], NULL, 10);
    is_kind = *arguments[2] == '1';
    game = allocGameState();
    bool has_full_row = false, is_hit = false;
    int rows = 0, steps = 0;
    for (char* move = arguments[3]; *move && !is_hit; move++) {
        if (has_full_row && *move != '*') {
            has_full_row = false;
            memset(game->field[Y_LAST], 0, ROW_BYTE_SIZE);
        }
        InputEvent input = {*move == 'L' ? InputKeyLeft : *move == 'R' ? InputKeyRight : InputKeyUp};
        int taken = 0;
        switch (*move) {
        case 'U':
            if (game->person->p.y <= 1) {
                continue;
            }
        case 'L':
        case 'R':
            handle_key_presses(game->person, &input, game);
            break;
        case '*':
            for (int y = 1; y < Y_FIELD_SIZE; y++) {
                for (int x = 0; x < X_FIELD_SIZE; x++) {
                    if (!game->field[y][x].box_id) {
                        game->field[y][x] = (Box){0};
                    }
                }
            }
            break;
        default:
            drop_box(game);
            for (int x = 0; x < X_FIELD_SIZE; x++) {
                taken += game->field[1][x].exists;
            }
            if (taken == X_FIELD_SIZE) {
                goto end;
            }
            generate_box(game);
            has_full_row = clear_rows(game->field);
            rows += has_full_row;
            person_move(game->person, game->field);
            is_hit = is_person_dead(game->person, game->field);
            if (++steps % 16 == 0) {
                see(rows, is_hit);
            }
        }
        putchar(*move);
    }
end:
    if (steps % 16) {
        see(rows, is_hit);
    }
    printf("\n%s\n%s", boxes_came + 1, seen);
}
