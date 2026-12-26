// SPDX-License-Identifier: GPL-3.0-only

// Momentum's Paint. paper.h says what is in the lines.

#include "paper.h"
#include "game.c"

static void look(int* x, int* y, bool* is_drawing) {
    PaintData* state = game;
    *x = state->selected.x;
    *y = state->selected.y;
    *is_drawing = state->isDrawing;
}

static bool is_dark(int x, int y) {
    return ((PaintData*)game)->board[x][y];
}

int main(int argc, char** words) {
    begin(atoi(words[1]));
    limit = atoi(words[2]);
    columns = 32;
    rows = 16;
    last_column = -1;
    return paint_app(NULL);
}
