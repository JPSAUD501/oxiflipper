// SPDX-License-Identifier: GPL-3.0-only

// What the rules of Momentum's small games want from the firmware, for a program on a computer: nothing is drawn, and a
// file is the bytes that the app wrote last.

#pragma once

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef void Canvas, FuriMutex, FuriTimer, FuriMessageQueue, ViewPort, Gui, Storage, File;
typedef enum { InputKeyUp, InputKeyDown, InputKeyRight, InputKeyLeft, InputKeyOk, InputKeyBack, InputKeyMAX } InputKey;
typedef enum { InputTypePress, InputTypeRelease, InputTypeShort, InputTypeLong, InputTypeRepeat } InputType;
typedef struct {
    InputKey key;
    InputType type;
} InputEvent;

#define FuriWaitForever 0
#define furi_assert(x)
#define furi_mutex_acquire(...)
#define furi_mutex_release(...)
#define furi_message_queue_put(...)
#define FURI_LOG_I(...)
#define view_port_update(...)

#define canvas_clear(...)
#define canvas_set_color(...)
#define canvas_set_font(...)
#define canvas_draw_box(...)
#define canvas_draw_circle(...)
#define canvas_draw_disc(...)
#define canvas_draw_dot(...)
#define canvas_draw_frame(...)
#define canvas_draw_line(...)
#define canvas_draw_rbox(...)
#define canvas_draw_rframe(...)
#define canvas_draw_str(...)
#define canvas_draw_str_aligned(...)

static uint8_t file_bytes[256];
static size_t file_size;

#define APP_DATA_PATH(name) name
#define EXT_PATH(name) name
#define STORAGE_APP_DATA_PATH_PREFIX ""
#define furi_record_open(name) NULL
#define furi_record_close(name)
#define storage_common_migrate(...)
#define storage_file_alloc(storage) NULL
#define storage_file_free(file)
#define storage_file_open(...) true
#define storage_file_close(file)
#define storage_file_read(file, into, size) (memcpy(into, file_bytes, size), size)
#define storage_file_write(file, from, size) (memcpy(file_bytes, from, size), file_size = size)

static void print_file(void) {
    for (size_t i = 0; i < file_size; i++) {
        printf("%02X", file_bytes[i]);
    }
}
