// SPDX-License-Identifier: GPL-3.0-only

// Plays the rules of Momentum's Tetris. Each line is the pieces in the order in which they come, by number, and then
// the moves: < > for the sides, @ to turn, v for a row down, ! for as many of them as it takes to land. The answer is
// the moves that were done, the lines, the pace, whether it is over, and the rows with the piece in them, as numbers
// whose lowest bit is on the left.
//
// Momentum looks at the row over the top and the ones under the floor, which is memory of something else. A turn that
// would do that is left out, and is not in the moves that were done. A piece that went through the floor because of it
// ends the game with the answer "broken".

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// Of what the app wants from the firmware, the rules only touch the timer. What draws is never called.
typedef void Canvas, FuriTimer, FuriMutex, FuriMessageQueue;
typedef struct {
    int type;
} InputEvent;
enum { ColorWhite, ColorBlack, FontPrimary, FontSecondary, AlignRight, AlignBottom, AlignCenter };
enum { FuriWaitForever };
#define furi_assert(x)
static int I_Pin_back_arrow_10x8;
void furi_timer_start(FuriTimer* timer, int pace) {
}
void furi_timer_stop(FuriTimer* timer) {
}

static const char* pieces;
static int given_piece(void) {
    int piece = *pieces ? *pieces - '0' : 0;
    pieces += *pieces != 0;
    return piece;
}
#define rand given_piece
#include "tetris_rules.c"
#undef rand

static bool reads_outside(TetrisState* state) {
    Point turned[4];
    tetris_game_rotate_shape(state->currPiece.p, turned);
    for (int i = 0; i < 5; i++) {
        Point kick = rotOffsetTranslation[state->currPiece.offsetType][state->currPiece.rotIdx][i];
        for (int j = 0; j < 4; j++) {
            int y = turned[j].y + kick.y;
            if (y < 0 || y >= FIELD_HEIGHT) {
                return true;
            }
        }
    }
    return false;
}

int main(void) {
    static char line[1 << 16];
    while (fgets(line, sizeof line, stdin)) {
        line[strcspn(line, "\n")] = 0;
        char* moves = strchr(line, ' ');
        *moves++ = 0;
        pieces = line;
        bool is_broken = false;
        TetrisState state = {0};
        tetris_game_init_state(&state);
        tetris_game_render_curr_piece(&state);
        for (; *moves && !is_broken && state.gameState == GameStatePlaying; moves++) {
            Piece piece = state.currPiece;
            char move = *moves == '!' ? 'v' : *moves;
            if (move == '@') {
                if (reads_outside(&state)) {
                    continue;
                }
                tetris_game_remove_curr_piece(&state);
                tetris_game_try_rotation(&state, &piece);
                tetris_game_render_curr_piece(&state);
            }
            for (int i = 0; i < 4; i++) {
                piece.p[i].x += (move == '>') - (move == '<');
                piece.p[i].y += move == 'v';
            }
            putchar(move);
            tetris_game_process_step(&state, &piece, move == 'v');
            for (int i = 0; i < 4; i++) {
                is_broken |= state.currPiece.p[i].y >= FIELD_HEIGHT;
            }
            // It went down, so there is more of the way to go.
            moves -= *moves == '!' && state.currPiece.p[0].y == piece.p[0].y;
        }
        if (is_broken) {
            printf(" broken\n");
            continue;
        }
        printf(" %d %d %d", state.numLines, state.fallSpeed, state.gameState == GameStateGameOver);
        for (int y = 0; y < FIELD_HEIGHT; y++) {
            int row = 0;
            for (int x = 0; x < FIELD_WIDTH; x++) {
                row |= state.playField[y][x] << x;
            }
            printf(" %x", row);
        }
        printf("\n");
    }
}
