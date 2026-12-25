// SPDX-License-Identifier: GPL-3.0-only

// Asks the rules of Momentum's 2048. Each line is a board, a hex digit for each tile from the top left, which is the
// power of 2 on it. The answer is the board after Left, Right, Up and Down, each with the points that it gave and
// whether a tile moved, and then whether the game is over.
//
// A line that starts with "file" has the score, the moves and the best one after the board. The answer is the file. The
// Flipper's compiler gives an enum one byte (the attributes of an app built for it say so: Tag_ABI_enum_size: small)
// and a pointer four, so this is built with -m32 -fshort-enums.

#include "firmware.h"

#include "array_utils.c"
#include "game_2048_rules.c"

static void read_board(const char* from, uint8_t table[4][4]) {
    for (int at = 0; at < 16; at++) {
        char digit[2] = {from[at], 0};
        table[at / 4][at % 4] = strtol(digit, NULL, 16);
    }
}

int main(void) {
    static void (*const moves[])(uint8_t[4][4], MoveResult*) = {move_left, move_right, move_up, move_down};
    char line[128];
    while (fgets(line, sizeof line, stdin)) {
        GameState state = {0};
        if (strncmp(line, "file ", 5) == 0) {
            state.state = GameStateInProgress;
            read_board(line + 5, state.table);
            sscanf(line + 22, "%u %u %u", &state.score, &state.moves, &state.top_score);
            save_game(&state);
            print_file();
            printf("\n");
            continue;
        }
        read_board(line, state.table);
        for (int way = 0; way < 4; way++) {
            uint8_t table[4][4];
            memcpy(table, state.table, sizeof table);
            MoveResult result = {0};
            moves[way](table, &result);
            for (int at = 0; at < 16; at++) {
                printf("%x", table[at / 4][at % 4]);
            }
            printf("/%u/%d ", result.points, result.is_table_updated);
        }
        printf("%d\n", is_game_over(&state));
    }
}
