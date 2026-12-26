// SPDX-License-Identifier: GPL-3.0-only

// What the four games want from the firmware. Nothing is drawn. The game asks for an event or lets time go by, and
// there a player that looks at the state of the game answers.

#pragma once

#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef void Canvas, Gui, ViewPort, FuriMutex, FuriTimer, FuriMessageQueue, NotificationApp, Storage, File;
typedef struct {
    int size;
} Icon;
typedef const int* NotificationSequence[];
typedef enum { InputKeyUp, InputKeyDown, InputKeyRight, InputKeyLeft, InputKeyOk, InputKeyBack, InputKeyMAX } InputKey;
typedef enum { InputTypePress, InputTypeRelease, InputTypeShort, InputTypeLong, InputTypeRepeat } InputType;
typedef struct {
    uint32_t sequence;
    InputKey key;
    InputType type;
} InputEvent;
typedef enum { FuriStatusOk } FuriStatus;
enum { ColorWhite, ColorBlack, FontPrimary, FontSecondary };
enum { AlignLeft, AlignRight, AlignTop, AlignBottom, AlignCenter };
enum { FuriWaitForever, FuriMutexTypeNormal, FuriTimerTypePeriodic, GuiLayerFullscreen, DolphinDeedPluginGameStart };
enum { FSAM_READ, FSAM_WRITE, FSOM_CREATE_ALWAYS, FSOM_OPEN_EXISTING };
static const int message_note_c5, message_delay_50, message_sound_off;

#define UNUSED(x) (void)(x)
#define APP_DATA_PATH(x) x
#define RECORD_GUI "gui"
#define RECORD_NOTIFICATION "notification"
#define RECORD_STORAGE "storage"
#define FURI_LOG_E(...)
#define furi_assert(x)
#define nothing(...) ((void)0)
#define canvas_clear nothing
#define canvas_draw_box nothing
#define canvas_draw_circle nothing
#define canvas_draw_dot nothing
#define canvas_draw_frame nothing
#define canvas_draw_icon nothing
#define canvas_draw_rbox nothing
#define canvas_draw_str_aligned nothing
#define canvas_invert_color nothing
#define canvas_set_color nothing
#define canvas_set_font nothing
#define dolphin_deed nothing
#define furi_message_queue_free nothing
#define furi_message_queue_put nothing
#define furi_mutex_acquire nothing
#define furi_mutex_free nothing
#define furi_mutex_release nothing
#define furi_record_close nothing
#define furi_timer_free nothing
#define furi_timer_start nothing
#define gui_add_view_port nothing
#define gui_remove_view_port nothing
#define notification_message nothing
#define storage_file_close nothing
#define storage_file_free nothing
#define view_port_enabled_set nothing
#define view_port_free nothing

static char something[1];
// The one of the firmware clears what it gives.
#define malloc(size) calloc(1, size)
#define furi_message_queue_alloc(...) ((void*)something)
#define furi_mutex_alloc(...) ((void*)something)
#define furi_record_open(...) ((void*)something)
#define storage_file_alloc(...) ((void*)something)
#define view_port_alloc() ((void*)something)
#define furi_kernel_get_tick_frequency() 1000

// What the game gives to be called back.
static void (*on_draw)(Canvas* canvas, void* game);
static void (*on_input)(InputEvent* event, void* game);
static void (*on_timer)(void* game);
static void* game;
#define view_port_draw_callback_set(port, callback, state) (on_draw = (callback), game = (state))
#define view_port_input_callback_set(port, callback, state) (on_input = (callback))
#define furi_timer_alloc(callback, type, state) (on_timer = (callback), (void*)something)

// The player.
static void view_port_update(ViewPort* port);
static void furi_delay_ms(int time);
static FuriStatus furi_message_queue_get(FuriMessageQueue* queue, void* event, int time);

static uint32_t now;
static uint32_t furi_get_tick(void) {
    return now;
}

// The one file that a game has.
static uint8_t saved[16];
static int saved_size;
static bool is_writing;
static bool storage_file_open(File* file, const char* path, int access, int how) {
    is_writing = access == FSAM_WRITE;
    return is_writing || saved_size > 0;
}
static size_t storage_file_write(File* file, const void* data, size_t size) {
    memcpy(saved, data, size);
    return saved_size = size;
}
static size_t storage_file_read(File* file, void* data, size_t size) {
    size = (size_t)saved_size < size ? (size_t)saved_size : size;
    memcpy(data, saved, size);
    return size;
}

// Two rows of chance, so that what the player does never changes what the game gets.
static uint64_t seeds[2];
static uint32_t chance(int which) {
    seeds[which] = seeds[which] * 6364136223846793005u + 1442695040888963407u;
    return seeds[which] >> 40;
}
static void begin(int seed) {
    seeds[0] = seed * 2 + 1;
    seeds[1] = seed * 7919 + 3;
}

// The lines of the answer, which are printed at the end.
static char keys[1 << 16], chances[1 << 16], looks[1 << 20];
static void add(char* line, const char* format, int number) {
    sprintf(line + strlen(line), format, number);
}
