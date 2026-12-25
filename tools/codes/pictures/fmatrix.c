// SPDX-License-Identifier: GPL-3.0-only

// Momentum's fmatrix. With "letters" and four switches, 0 or 1, it says which letters can fall. With "column", a place, a
// length and a speed, it says where the feet of the letters of that column are in each picture, until it begins again.
// A - is a picture with none of them.

#include "firmware.h"

static void see(int y);
#define furi_timer_stop nothing
#define canvas_draw_str(canvas, x, y, text) see(y)

#include "game.c"

static char feet[256];

static void see(int y) {
    sprintf(feet + strlen(feet), feet[0] ? " %d" : "%d", y);
}

static void view_port_update(ViewPort* port) {
}

static void furi_delay_ms(int time) {
}

int main(int count, char** words) {
    MatrixApp app = {.state = AppStateMatrix};
    MatrixContext* rain = &app.matrix_ctx;
    init_matrix_context(rain);
    if (!strcmp(words[1], "letters")) {
        bool* switches[] = {&rain->settings.use_uppercase, &rain->settings.use_lowercase, &rain->settings.use_numbers,
                            &rain->settings.use_symbols};
        static const char* names[] = {"capitals", "small", "numbers", "symbols"};
        for (int i = 0; i < 4; i++) {
            *switches[i] = atoi(words[2 + i]);
            printf("%s: %d\n", names[i], *switches[i]);
        }
        update_char_pool(rain);
        printf("pool: %.*s\n", rain->char_pool_size, rain->char_pool);
        return 0;
    }
    rain->num_columns = 1;
    MatrixColumn* column = &rain->columns[0];
    column->y = atoi(words[2]);
    column->length = atoi(words[3]);
    column->speed = atoi(words[4]);
    printf("y: %d\nlength: %d\nspeed: %d\nframes: ", column->y, column->length, column->speed);
    for (int before = column->y - 1; column->y > before; ) {
        before = column->y;
        feet[0] = 0;
        matrix_render(NULL, &app);
        printf(column->y > before ? "%s / " : "%s\n", feet[0] ? feet : "-");
    }
    return 0;
}
