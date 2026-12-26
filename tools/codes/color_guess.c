// SPDX-License-Identifier: GPL-3.0-only

// Plays Momentum's Color Guess through its keys. The first line of the answer has the colors of each level. Then each
// line it is given is a round: how many times OK changes the level, which color of it is lit, and the keys u, d, l and r.
// The answer is the color, and after each key the digits, how close they are, and the vibration that it felt.

#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// Of what the app wants from the firmware, only the vibration is told. The time stands still.
typedef void Canvas, Icon;
typedef void (*ViewDrawCallback)(Canvas*, void*);
typedef struct {
    void* model;
} View;
typedef struct {
    int key, type;
} InputEvent;
typedef int DateTime;
typedef struct {
    int nothing;
} ColorGuess;
enum { InputTypeRelease };
enum { InputKeyUp, InputKeyDown, InputKeyRight, InputKeyLeft, InputKeyOk, InputKeyBack, InputKeyMAX };
enum { ColorBlack, FontPrimary, FontSecondary, FontBigNumbers, AlignLeft, AlignTop, AlignCenter, FuriFlagWaitAny };
enum { ViewModelTypeLocking, DolphinDeedPluginGameWin, DolphinDeedPluginGameStart };
#define UNUSED(x) (void)(x)
#define furi_assert(x)
#define furi_hal_rtc_get_datetime(time)
#define datetime_datetime_to_timestamp(time) 0
#define furi_thread_flags_wait(...)
#define dolphin_deed(...)
#define canvas_clear(...)
#define canvas_set_color(...)
#define canvas_set_font(...)
#define canvas_invert_color(...)
#define canvas_draw_box(...)
#define canvas_draw_icon(...)
#define canvas_draw_str_aligned(...)
#define elements_button_center(...)
#define elements_button_right(...)
#define with_view_model(view, type, code, update) \
    {                                             \
        type = view->model;                       \
        code;                                     \
    }

static View view;
#define view_alloc() &view
#define view_free(view)
#define view_allocate_model(view, kind, size) view->model = calloc(1, size)
#define view_set_context(...)
#define view_set_draw_callback(...)
#define view_set_input_callback(...)
#define view_set_enter_callback(...)

static const char* felt;
static int lit, which;
static void color_guess_led_set_rgb(ColorGuess* app, int red, int green, int blue) {
    lit = red << 16 | green << 8 | blue;
}
static void color_guess_play_long_bump(ColorGuess* app) {
    felt = "found";
}
static void color_guess_play_happy_bump(ColorGuess* app) {
    felt = "closer";
}
static void color_guess_play_bad_bump(ColorGuess* app) {
    felt = "farther";
}
static int given_color(void) {
    return which;
}
#define rand given_color
#include "color_guess_app.c"
#undef rand

#define TELL(name, colors)                                          \
    printf(name);                                                   \
    for (size_t i = 0; i < sizeof colors / sizeof *colors; i++) {   \
        printf(" %06X", colors[i]);                                 \
    }

int main(void) {
    TELL("easy", colorsEasy);
    TELL(" normal", colorsNormal);
    TELL(" hard", colorsHard);
    puts("");
    static ColorGuess app;
    static char line[1 << 16], keys[1 << 16];
    ColorGuessPlay* play = color_guess_play_alloc();
    play->context = &app;
    int changes;
    while (fgets(line, sizeof line, stdin) && sscanf(line, "%d %d %s", &changes, &which, keys) == 3) {
        color_guess_play_enter(play);
        ColorGuessPlayModel* model = play->view->model;
        for (; changes; changes--) {
            color_guess_play_input(&(InputEvent){.key = InputKeyOk}, play);
        }
        printf("%06X", lit);
        for (const char* key = keys; *key; key++) {
            felt = "nothing";
            int pressed = *key == 'u' ? InputKeyUp : *key == 'd' ? InputKeyDown : *key == 'l' ? InputKeyLeft : InputKeyRight;
            color_guess_play_input(&(InputEvent){.key = pressed}, play);
            printf("\t%c ", *key);
            for (int i = 0; i < 6; i++) {
                printf("%X", model->digit[i]);
            }
            printf(" %d%% %s", model->closeness, felt);
        }
        puts("");
    }
}
