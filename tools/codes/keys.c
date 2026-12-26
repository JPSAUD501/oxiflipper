// SPDX-License-Identifier: GPL-3.0-only

// Asks Momentum's Key Copier. The first word of a line says what for, and the second is the number of a format:
//
//     format 0              all that its table says, one `name: value` on each line
//     play 0 RDDL           the keys on a new key, by the first letter of each: the cuts, and which one is selected
//     draw 0 1-7-3-1-2      the dots of the outline of the key with these cuts, row by row: `62:0-101,103`
//     save 0 1-7-3-1-2      the file of the key
//
// Each answer ends with an empty line.

#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "key_formats.h"

// Of what the app wants from the firmware, only the pencil, the text and the file do anything here.
typedef int ViewDispatcher, NotificationApp, Submenu, TextInput, VariableItemList, Widget, VariableItem, DialogsApp;
typedef int Storage, FlipperFormat, Canvas, Icon;
typedef struct {
    char text[256];
} FuriString;
typedef struct {
    void* model;
} View;
typedef enum { InputTypeShort } InputType;
typedef enum { InputKeyUp, InputKeyDown, InputKeyRight, InputKeyLeft, InputKeyOk, InputKeyBack } InputKey;
typedef struct {
    InputKey key;
    InputType type;
} InputEvent;
enum { AlignCenter };
#define FURI_LOG_D(...)
#define STORAGE_APP_DATA_PATH_PREFIX ""
#define RECORD_STORAGE ""
static const Icon I_arrow_down;

#define with_view_model(view, type, code, redraw) \
    {                                             \
        type = (view)->model;                     \
        code;                                     \
    }
static void* view_get_model(View* view) {
    return view->model;
}
static void view_dispatcher_switch_to_view(ViewDispatcher* dispatcher, int view) {
}
static void* furi_record_open(const char* name) {
    return NULL;
}
static void furi_record_close(const char* name) {
}
static void storage_simply_mkdir(Storage* storage, const char* path) {
}

static FuriString* furi_string_alloc(void) {
    return calloc(1, sizeof(FuriString));
}
static void furi_string_free(FuriString* string) {
    free(string);
}
static void furi_string_set(FuriString* string, const char* text) {
    snprintf(string->text, sizeof string->text, "%s", text);
}
static const char* furi_string_get_cstr(const FuriString* string) {
    return string->text;
}
#define furi_string_printf(string, ...) snprintf((string)->text, sizeof (string)->text, __VA_ARGS__)
#define furi_string_cat_printf(string, ...)      \
    snprintf(                                    \
        (string)->text + strlen((string)->text), \
        sizeof (string)->text - strlen((string)->text), __VA_ARGS__)

// As flipper_format_stream.c of the firmware writes them.
static FlipperFormat* flipper_format_file_alloc(Storage* storage) {
    return NULL;
}
static void flipper_format_free(FlipperFormat* file) {
}
static bool flipper_format_file_open_always(FlipperFormat* file, const char* path) {
    return true;
}
static bool flipper_format_write_header_cstr(FlipperFormat* file, const char* type, uint32_t version) {
    return printf("Filetype: %s\nVersion: %u\n", type, version) > 0;
}
static bool flipper_format_write_string_cstr(FlipperFormat* file, const char* key, const char* text) {
    return printf("%s: %s\n", key, text) > 0;
}
static bool flipper_format_write_string(FlipperFormat* file, const char* key, FuriString* text) {
    return flipper_format_write_string_cstr(file, key, text->text);
}
static bool flipper_format_write_uint32(FlipperFormat* file, const char* key, const uint32_t* number, uint16_t count) {
    return printf("%s: %u\n", key, *number) > 0;
}

static bool dots[64][128];
static void canvas_set_bitmap_mode(Canvas* canvas, bool is_clear) {
}
// The numbers, the arrow and the name are not a part of the outline.
static void canvas_draw_str_aligned(Canvas* canvas, int x, int y, int horizontal, int vertical, const char* text) {
}
static void canvas_draw_icon(Canvas* canvas, int x, int y, const Icon* icon) {
}
static void canvas_draw_str(Canvas* canvas, int x, int y, const char* text) {
}
// All of its lines but a few go straight or at half of a right angle, where every way to draw one is the same.
static void canvas_draw_line(Canvas* canvas, int x1, int y1, int x2, int y2) {
    int wide = abs(x2 - x1), tall = abs(y2 - y1), off = wide - tall;
    int right = x1 < x2 ? 1 : -1, down = y1 < y2 ? 1 : -1;
    for (;;) {
        if (x1 >= 0 && x1 < 128 && y1 >= 0 && y1 < 64) {
            dots[y1][x1] = true;
        }
        if (x1 == x2 && y1 == y2) {
            return;
        }
        int twice = 2 * off;
        if (twice > -tall) {
            off -= tall;
            x1 += right;
        }
        if (twice < wide) {
            off += wide;
            y1 += down;
        }
    }
}

#include "key_copier_rules.c"

static void print_format(const KeyFormat* format) {
    printf("maker: %s\nname: %s\nsheet: %s\n", format->manufacturer, format->format_name, format->format_link);
    printf("sides: %d\nstop: %d\n", format->sides, format->stop);
    printf("first: %g\nlast: %g\n", format->first_pin_inch, format->last_pin_inch);
    printf("apart: %g\npins: %d\n", format->pin_increment_inch, format->pin_num);
    printf("flat: %g\nangle: %g\ntip: %g\n", format->pin_width_inch, format->drill_angle, format->elbow_inch);
    printf("blade: %g\ndeepest: %g\n", format->uncut_depth_inch, format->deepest_depth_inch);
    printf("deeper: %g\n", format->depth_step_inch);
    printf("from: %d\nto: %d\n", format->min_depth_ind, format->max_depth_ind);
    printf("neighbors: %d\nclearance: %d\n", format->macs, format->clearance);
}

static void print_cuts(const KeyCopierModel* model) {
    for (int i = 0; i < model->format.pin_num; i++) {
        printf(i ? "-%d" : "cuts: %d", model->depth[i]);
    }
    printf("\n");
}

static void print_row(int y) {
    char before = ':';
    for (int x = 0; x < 128; x++) {
        int from = x;
        while (x < 128 && dots[y][x]) {
            x++;
        }
        if (x > from) {
            if (before == ':') {
                printf(" %d", y);
            }
            printf(x - 1 > from ? "%c%d-%d" : "%c%d", before, from, x - 1);
            before = ',';
        }
    }
}

int main(void) {
    static char line[1 << 12], asked[8], rest[1 << 12];
    while (fgets(line, sizeof line, stdin)) {
        int index = 0;
        rest[0] = 0;
        sscanf(line, "%7s %d %s", asked, &index, rest);
        KeyCopierModel model = {.format = all_formats[index], .pin_slc = 1};
        KeyFormat* format = &model.format;
        // The one in front of the first is read by the drawing before it is put right. Here it is there.
        uint8_t depths[32];
        memset(depths, format->min_depth_ind, sizeof depths);
        model.depth = depths + 1;
        View view = {&model};
        FuriString name = {"key"};
        model.key_name_str = &name;
        KeyCopierApp app = {.view_measure = &view, .temp_buffer = "key"};
        if (!strcmp(asked, "format")) {
            print_format(format);
        } else if (!strcmp(asked, "play")) {
            for (const char* key = rest; *key; key++) {
                InputEvent event = {strchr("UDRL", *key) - "UDRL", InputTypeShort};
                key_copier_view_measure_input_callback(&event, &app);
            }
            print_cuts(&model);
            printf("selected: %d\n", model.pin_slc);
        } else {
            char* at = rest;
            for (int i = 0; i < format->pin_num; i++, at++) {
                model.depth[i] = strtol(at, &at, 10);
            }
            if (!strcmp(asked, "save")) {
                key_copier_file_saver(&app);
            } else {
                memset(dots, 0, sizeof dots);
                key_copier_view_measure_draw_callback(NULL, &model);
                for (int y = 0; y < 64; y++) {
                    print_row(y);
                }
                printf("\n");
            }
        }
        printf("\n");
    }
}
