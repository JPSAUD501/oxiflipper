// SPDX-License-Identifier: GPL-3.0-only

// Runs the rules of Momentum's Simon Says, which are cut out of its source into simon_rules.c.
//
//     program SEED
//
// Each line is what the loop of the app gets: "none" when its half second went by, or a key as it goes down. The answer
// is who plays, the direction that is dark or "-", the round, the lives, the best, and whether the game is over.

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define GAME_START_LIVES 3
#define SAVING_FILENAME "game_simon_says.save"
#define RECORD_STORAGE "storage"
#define RECORD_NOTIFICATION "notification"
#define notification_message(...)
#define furi_record_open(name) NULL
#define furi_record_close(name)
#define storage_file_alloc(storage) NULL
#define storage_file_open(...) true
#define storage_file_write(file, data, size) (saves++)
#define storage_file_close(file)
#define storage_file_free(file)
#define FSAM_WRITE 0
#define FSOM_CREATE_ALWAYS 0

typedef void NotificationApp, FuriMutex, Storage, File;

static int saves;
static uint32_t chance;
static int given(void) {
    chance ^= chance << 13;
    chance ^= chance >> 17;
    chance ^= chance << 5;
    return chance >> 8;
}
#define rand given

#include "simon_rules.c"

int main(int count, char** words) {
    static SimonData state;
    chance = strtoul(words[1], NULL, 10) * 2654435761u | 1;
    restart_game_after_gameover(&state);
    startNewRound(&state);
    char key[8];
    while (scanf("%7s", key) == 1) {
        static const char letters[] = "udlr";
        const char* at = strchr(letters, *key);
        if (at && state.activePlayer == player) {
            state.set_board_neutral = false;
            state.selectedShape = at - letters;
            onPlayerSelectedShapeCallback(at - letters, &state);
        }
        game_tick(&state);
        printf(
            "%s %c %d %d %d %s %d\n", state.activePlayer == simon ? "simon" : "player",
            state.set_board_neutral ? '-' : letters[state.selectedShape], state.currentScore, (int)state.lives,
            state.highScore, state.gameState == gameOver ? "over" : "on", saves);
        fflush(stdout);
    }
}
