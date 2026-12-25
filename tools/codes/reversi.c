// SPDX-License-Identifier: GPL-3.0-only

// Plays Momentum's Reversi. Each line is a number for the chance of a person who takes any square that the rules allow.
// The answer has, each time that somebody has the turn:
//
// - pLLLLLLLLLLLLLLLL:SS for the person: the squares that the rules allow, as a number with a bit for each, and the one
//   that was taken. A square is its column times eight, and then its row.
// - cSS for the computer, or c-- when it could not move, or c!! when it could and did not.
//
// Then come "end", the board with a letter for each square, the file that the app would write, and "over", or "stuck"
// when the computer never moves again.

#include "firmware.h"

#include "reversi_rules.c"
#include "reversi_app.c"

static unsigned chance;
static unsigned next_chance(void) {
    chance = chance * 1103515245 + 12345;
    return chance >> 16 & 0x7fff;
}

static int legal_moves(GameState* state, int player, uint64_t* squares) {
    int count = 0;
    *squares = 0;
    for (int at = 0; at < 64; at++) {
        if (is_legal_move(state->board, at / 8, at % 8, player)) {
            *squares |= 1ull << at;
            count++;
        }
    }
    return count;
}

int main(void) {
    char line[64];
    while (fgets(line, sizeof line, stdin)) {
        chance = atoi(line);
        GameState state;
        init_game(&state);
        bool is_stuck = false;
        while (!state.is_game_over && !is_stuck) {
            uint64_t squares;
            int count = legal_moves(&state, state.current_player, &squares);
            if (state.current_player == state.human_color) {
                int skip = next_chance() % count;
                int at = 0;
                while (!(squares >> at & 1) || skip-- > 0) {
                    at++;
                }
                state.cursor_x = at / 8;
                state.cursor_y = at % 8;
                human_move(&state);
                printf(" p%016llx:%02d", (unsigned long long)squares, at);
                continue;
            }
            GameState before = state;
            computer_move(&state);
            int taken = -1;
            for (int at = 0; at < 64; at++) {
                if (before.board[at / 8][at % 8] == 0 && state.board[at / 8][at % 8] != 0) {
                    taken = at;
                }
            }
            if (taken >= 0) {
                printf(" c%02d", taken);
            } else {
                printf(count > 0 ? " c!!" : " c--");
                // It would be asked again and again, with the same answer.
                is_stuck = state.current_player == before.current_player;
            }
        }
        save_game(&state);
        printf(" end ");
        for (int at = 0; at < 64; at++) {
            putchar("w.b"[state.board[at / 8][at % 8] + 1]);
        }
        putchar(' ');
        print_file();
        printf(is_stuck ? " stuck\n" : " over\n");
    }
}
