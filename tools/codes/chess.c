// SPDX-License-Identifier: GPL-3.0-only

// Asks smallchesslib as Momentum's Chess does. Each line is one of these, and the answer to each is one line:
//
//     look FEN                            the position, what it is worth, its moves, and its FEN as it is saved
//     wander SEED PLIES                   the FEN after so many moves by chance, or "over"
//     choose LEVEL SEED FEN               the move of that level
//     play WHITE BLACK SEED PLIES FEN     the moves of a game between two levels, and how it ended
//
// A FEN that says "-" for castling means that nobody may. smallchesslib reads it as if everybody still could, so here
// the rights are taken away after it was read.

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define SCL_960_CASTLING 0
#define SCL_EVALUATION_FUNCTION SCL_boardEvaluateStatic
#define SCL_DEBUG_AI 0
#include "smallchesslib.h"

static void read_board(SCL_Board board, const char* fen) {
    SCL_Board start = SCL_BOARD_START_STATE;
    memcpy(board, start, sizeof(SCL_Board));
    if(!SCL_boardFromFEN(board, fen)) {
        fprintf(stderr, "not a position: %s\n", fen);
        exit(1);
    }
    if(strstr(fen, " - ") == strchr(fen, ' ') + 2) {
        board[SCL_BOARD_ENPASSANT_CASTLE_BYTE] &= 0x0f;
    }
}

static void look(const char* fen) {
    static const char* const KINDS[] = {"normal", "check", "mate", "stalemate", "dead"};
    SCL_Board board;
    char text[128], move[8];
    read_board(board, fen);
    printf("%s;%d;", KINDS[SCL_boardGetPosition(board)], SCL_boardEvaluateStatic(board));
    for(int from = 0; from < SCL_BOARD_SQUARES; from++) {
        if(board[from] == '.' || SCL_pieceIsWhite(board[from]) != SCL_boardWhitesTurn(board)) continue;
        SCL_SquareSet moves = SCL_SQUARE_SET_EMPTY;
        SCL_boardGetMoves(board, from, moves);
        for(int to = 0; to < SCL_BOARD_SQUARES; to++) {
            if(SCL_squareSetContains(moves, to)) printf("%s ", SCL_moveToString(board, from, to, 'q', move));
        }
    }
    SCL_boardToFEN(board, text);
    printf(";%s\n", text);
}

static void wander(int seed, int plies) {
    SCL_Board board = SCL_BOARD_START_STATE;
    char text[128];
    SCL_randomBetterSeed(seed);
    while(plies--) {
        uint8_t from, to;
        char becomes;
        if(SCL_boardGameOver(board)) {
            puts("over");
            return;
        }
        SCL_boardRandomMove(board, SCL_randomBetter, &from, &to, &becomes);
        SCL_boardMakeMove(board, from, to, 'q');
    }
    SCL_boardToFEN(board, text);
    puts(text);
}

// As flipchess_makeAIMove.
static void choose(SCL_Game* game, int level, uint8_t* from, uint8_t* to) {
    uint8_t repeats_from, repeats_to;
    char becomes;
    SCL_gameGetRepetiotionMove(game, &repeats_from, &repeats_to);
    SCL_getAIMove(
        game->board, level, 3, 1, SCL_boardEvaluateStatic, SCL_randomBetter, game->ply < 2 ? 1 : 0, repeats_from,
        repeats_to, from, to, &becomes);
}

static void play(int white, int black, int seed, int plies, const char* fen) {
    static SCL_Game game;
    SCL_Board board;
    char move[8];
    uint8_t from, to;
    read_board(board, fen);
    SCL_gameInit(&game, board);
    SCL_randomBetterSeed(seed);
    while(plies-- && game.state == SCL_GAME_STATE_PLAYING) {
        choose(&game, SCL_boardWhitesTurn(game.board) ? white : black, &from, &to);
        printf("%s ", SCL_moveToString(game.board, from, to, 'q', move));
        SCL_gameMakeMove(&game, from, to, 'q');
    }
    const char* end = "goes on";
    switch(game.state) {
    case SCL_GAME_STATE_WHITE_WIN: end = "white"; break;
    case SCL_GAME_STATE_BLACK_WIN: end = "black"; break;
    case SCL_GAME_STATE_DRAW_STALEMATE: end = "stalemate"; break;
    case SCL_GAME_STATE_DRAW_REPETITION: end = "repeated"; break;
    case SCL_GAME_STATE_DRAW_50: end = "quiet"; break;
    case SCL_GAME_STATE_DRAW_DEAD: end = "dead"; break;
    }
    printf(";%s\n", end);
}

int main(void) {
    char line[256];
    while(fgets(line, sizeof(line), stdin)) {
        int a, b, seed, plies, at = 0;
        line[strcspn(line, "\n")] = 0;
        if(!strncmp(line, "look ", 5)) {
            look(line + 5);
        } else if(sscanf(line, "wander %d %d", &seed, &plies) == 2) {
            wander(seed, plies);
        } else if(sscanf(line, "choose %d %d %n", &a, &seed, &at) == 2) {
            SCL_Game game;
            SCL_Board board;
            uint8_t from, to;
            char move[8];
            read_board(board, line + at);
            SCL_gameInit(&game, board);
            SCL_randomBetterSeed(seed);
            choose(&game, a, &from, &to);
            puts(SCL_moveToString(board, from, to, 'q', move));
        } else if(sscanf(line, "play %d %d %d %d %n", &a, &b, &seed, &plies, &at) == 4) {
            play(a, b, seed, plies, line + at);
        }
        fflush(stdout);
    }
}
