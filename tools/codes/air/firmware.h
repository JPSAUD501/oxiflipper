// SPDX-License-Identifier: GPL-3.0-only

// What the three games and their engine want from the firmware. Nothing is drawn, heard or saved.

#pragma once

#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// Memory from the firmware is zero.
#define malloc(size) calloc(1, size)

#define UNUSED(value) (void)(value)
#define CLAMP(value, upper, lower) \
    ({ __typeof__(value) v = (value); v > (upper) ? (upper) : v < (lower) ? (lower) : v; })
#define COUNT_OF(list) (sizeof(list) / sizeof((list)[0]))
#define APP_ASSETS_PATH(path) path
#define FURI_LOG_D(...)
#define FURI_LOG_I(...)
#define FURI_LOG_E(...)
#define furi_assert(...)
#define furi_check(value, ...) \
    do {                       \
        if(!(value)) abort();  \
    } while(0)

typedef struct FuriString FuriString;
static inline FuriString* furi_string_alloc(void) { return NULL; }
static inline FuriString* furi_string_alloc_set(const char* text) { return NULL; }
static inline void furi_string_free(FuriString* text) {}
static inline int furi_string_cmp(FuriString* text, const char* other) { return 1; }
static inline void furi_string_cat(FuriString* text, const char* more) {}
static inline const char* furi_string_get_cstr(FuriString* text) { return ""; }
#define furi_string_set(...)

typedef struct Canvas Canvas;
typedef enum { AlignLeft, AlignRight, AlignTop, AlignBottom, AlignCenter } Align;
#define canvas_draw_box(...)
#define canvas_draw_circle(...)
#define canvas_draw_disc(...)
#define canvas_draw_dot(...)
#define canvas_draw_str(...)

typedef struct NotificationApp NotificationApp;
typedef struct {
    int nothing;
} NotificationMessage;
typedef const NotificationMessage* NotificationSequence[];
static const NotificationMessage message_note_c7, message_note_d6, message_note_ds4, message_delay_10, message_delay_50,
    message_sound_off, message_vibro_on, message_vibro_off;

enum { DolphinDeedPluginGameStart, DolphinDeedPluginGameWin };
#define dolphin_deed(...)

// Players that come out the same each time.
static uint32_t chance_state = 1;
static inline uint32_t chance(uint32_t count) {
    chance_state ^= chance_state << 13;
    chance_state ^= chance_state >> 17;
    chance_state ^= chance_state << 5;
    return chance_state % count;
}
