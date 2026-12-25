// SPDX-License-Identifier: GPL-3.0-only

// Draws with Momentum's Paint and with its Etch A Sketch, from a row of keys by chance. In the keys, u, d, l and r are
// short arrows, a capital is an arrow that repeats, o is a short OK, and h a held one. The end of it is where the pencil
// is, whether it draws, and the paper: a bit for each cell, row by row.
//
// Two things are left out, because ours does them in another way on purpose. A short OK while the pencil draws, which
// does nothing there and lifts the pencil here, and the last two columns of Etch, where the pencil never gets there.

#pragma once

#include "firmware.h"

static int limit, count, columns, rows, last_column;
static bool repeats;

static void view_port_update(ViewPort* port) {
}

static void furi_delay_ms(int time) {
}

// Before each event the app is asked where it is.
static void look(int* x, int* y, bool* is_drawing);
static bool is_dark(int x, int y);

static FuriStatus furi_message_queue_get(FuriMessageQueue* queue, void* place, int time) {
    InputEvent event = {.type = InputTypeShort, .key = InputKeyBack};
    int x, y;
    bool is_drawing;
    look(&x, &y, &is_drawing);
    if (count++ == limit) {
        printf("keys: %s\nplace: %d %d\ndraws: %d\npaper: ", keys, x, y, is_drawing);
        for (int at = 0; at < columns * rows; at += 8) {
            int bits = 0;
            for (int bit = 0; bit < 8; bit++) {
                bits = bits << 1 | is_dark((at + bit) % columns, (at + bit) / columns);
            }
            printf("%02x", bits);
        }
        printf("\n");
    } else {
        static const InputKey arrows[] = {InputKeyUp, InputKeyDown, InputKeyLeft, InputKeyRight};
        // Mostly to the right and down, so that the drawing gets everywhere.
        int which = "\1\3\0\1\2\3\1\3"[chance(0) % 8];
        int kind = chance(0) % 16;
        char name[2] = {"udlr"[which]};
        event.key = arrows[which];
        if (kind == 0) {
            event.key = InputKeyOk;
            event.type = InputTypeLong;
            name[0] = 'h';
        } else if (kind < 4 && !is_drawing) {
            event.key = InputKeyOk;
            name[0] = 'o';
        } else if (event.key == InputKeyRight && x == last_column) {
            event.key = InputKeyDown;
            name[0] = 'd';
        } else if (kind < 9 && repeats) {
            event.type = InputTypeRepeat;
            name[0] -= 32;
        }
        strcat(keys, name);
    }
    memcpy(place, &event, sizeof event);
    return FuriStatusOk;
}
