// SPDX-License-Identifier: GPL-3.0-only

// Momentum's Etch A Sketch. paper.h says what is in the lines.

#include "paper.h"

static const int message_display_backlight_on, message_vibro_on, message_vibro_off, message_note_g5, message_note_c6;
static const int message_note_e5, message_red_0, message_red_255, message_green_0, message_blue_0, message_do_not_reset;
static const Icon I_Ok_btn_pressed_13x13, I_Pin_back_arrow_10x8, I_ButtonCenter_7x7;
#define canvas_draw_str nothing

#include "game.c"

static void look(int* x, int* y, bool* is_drawing) {
    EtchData* state = game;
    *x = state->selected.x;
    *y = state->selected.y;
    *is_drawing = state->isDrawing;
}

static bool is_dark(int x, int y) {
    return ((EtchData*)game)->board[x][y];
}

int main(int argc, char** words) {
    begin(atoi(words[1]));
    limit = atoi(words[2]);
    columns = 64;
    rows = 32;
    last_column = 61;
    repeats = true;
    return etch_a_sketch_app(NULL);
}
