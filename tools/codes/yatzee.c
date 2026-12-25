// SPDX-License-Identifier: GPL-3.0-only

// Plays Momentum's Yatzee through its keys. The words of a line are what a player wants: r3141 rolls, and the dice that
// are not kept fall on these faces; k2 keeps the third die, or lets it go; s7 scores in the eighth box. After each one
// come the five faces, which of them are kept, the boxes, the upper sum, the total and whether it is over. Then the
// next line starts a new game, which the app itself does not have.

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// Of what the app wants from the firmware, only the queue of keys does something.
typedef void Canvas, FuriMessageQueue, ViewPort, Gui;
typedef struct {
    int key, type;
} InputEvent;
enum { InputTypePress, InputTypeRepeat, FuriStatusOk = 0, FuriWaitForever, GuiLayerFullscreen, RECORD_GUI };
enum { InputKeyUp, InputKeyDown, InputKeyRight, InputKeyLeft, InputKeyOk, InputKeyBack };
enum { FontPrimary, FontSecondary, AlignLeft, AlignRight, AlignTop, AlignBottom, AlignCenter };
#define UNUSED(x) (void)(x)
#define furi_assert(x)
static int I_die_1, I_die_2, I_die_3, I_die_4, I_die_5, I_die_6;
#define canvas_set_font(...)
#define canvas_clear(...)
#define canvas_draw_line(...)
#define canvas_draw_dot(...)
#define canvas_draw_icon(...)
#define canvas_draw_str_aligned(...)
#define elements_multiline_text_aligned(...)
#define elements_button_center(...)
#define furi_message_queue_alloc(...) NULL
#define furi_message_queue_free(...)
#define furi_message_queue_put(...)
#define view_port_alloc() NULL
#define view_port_draw_callback_set(...)
#define view_port_input_callback_set(...)
#define view_port_enabled_set(...)
#define view_port_free(...)
#define view_port_update(port) app_draw_callback(NULL, NULL)
#define furi_record_open(...) NULL
#define furi_record_close(...)
#define gui_add_view_port(...)
#define gui_remove_view_port(...)

static const char* faces;
static int given_face(void) {
    return *faces++ - '1';
}
static int next_key(void* queue, InputEvent* event, int wait);
#define furi_message_queue_get next_key
#define rand given_face
#include "yatzee.c"
#undef rand

static char* wanted;

static void tell(void) {
    for (int i = 0; i < 5; i++) {
        printf("%d", die[i].value);
    }
    printf(" ");
    for (int i = 0; i < 5; i++) {
        printf("%d", die[i].isHeld);
    }
    for (int i = 0; i < 13; i++) {
        printf(scorecard[i].used ? " %u" : " -", scorecard[i].value);
    }
    printf(" %u %d %d", upperScore, totalScore, game_over);
}

// The key that brings the player closer to the next thing it wants.
static int next_key(void* queue, InputEvent* event, int wait) {
    static bool is_done;
    event->type = InputTypePress;
    if (new_game) {
        event->key = InputKeyOk;
        return FuriStatusOk;
    }
    if (is_done) {
        tell();
        wanted = strtok(NULL, " ");
        printf(wanted ? "\t" : "\n");
        is_done = false;
    }
    if (!wanted) {
        event->key = InputKeyBack;
        return FuriStatusOk;
    }
    int place = atoi(wanted + 1);
    if (*wanted == 'r') {
        faces = wanted + 1;
        event->key = InputKeyUp;
        is_done = true;
    } else if ((*wanted == 'k' ? cursor.index : scoreCursor.index) != place) {
        event->key = InputKeyRight;
    } else {
        event->key = *wanted == 'k' ? InputKeyOk : InputKeyDown;
        is_done = true;
    }
    return FuriStatusOk;
}

int main(void) {
    static char line[1 << 16];
    while (fgets(line, sizeof line, stdin)) {
        line[strcspn(line, "\n")] = 0;
        wanted = strtok(line, " ");
        new_game = true;
        game_over = bonus_added = false;
        num_bonus_yatzees = 0;
        upperScore = lowerScore = totalScore = 0;
        for (int i = 0; i < 13; i++) {
            scorecard[i].value = 0;
            scorecard[i].used = false;
        }
        for (int i = 0; i < 5; i++) {
            die[i].value = 1;
        }
        clear_board();
        yatzee_main(NULL);
    }
}
