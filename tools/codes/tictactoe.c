// SPDX-License-Identifier: GPL-3.0-only

// Plays Momentum's Tic Tac Toe. Each line is the squares on which OK is pressed, one digit for each: the column times
// three, and then the row. The answer has, for each of them, the board, who has the turn, and the score of X and of O.

#include "firmware.h"

#include "tictactoe_rules.c"

int main(void) {
    static char line[1024];
    while (fgets(line, sizeof line, stdin)) {
        TicTacToeState state = {0};
        tictactoe_state_init(&state);
        for (const char* square = line; *square >= '0' && *square <= '8'; square++) {
            state.selX = (*square - '0') / 3 + 1;
            state.selY = (*square - '0') % 3 + 1;
            state.button_state = true;
            tictactoe_draw_callback(NULL, &state);
            printf(" ");
            for (int at = 0; at < 9; at++) {
                char mark = state.field[at / 3][at % 3];
                putchar(mark == ' ' ? '.' : mark);
            }
            printf("/%c/%d/%d", state.player, state.scoreX, state.scoreO);
        }
        printf("\n");
    }
}
