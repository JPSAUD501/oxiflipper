// SPDX-License-Identifier: GPL-3.0-only

// What an app of Momentum's asks of the firmware, for one that runs whole on a computer, with handheld.cxx behind it. It is
// included before every file, and the headers that it answers for are empty.
#pragma once

#include <math.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>

#ifdef __cplusplus
extern "C" {
#endif

// What the C library of the Flipper has, and the one of a computer does not.
#define _ATTRIBUTE(attributes) __attribute__(attributes)
#define infinityf() INFINITY

#define UNUSED(x) (void)(x)
#define MIN(a, b) ((a) < (b) ? (a) : (b))
#define MAX(a, b) ((a) > (b) ? (a) : (b))
#define furi_crash(...) abort()
#define furi_check(is_right, ...) ((is_right) ? (void)0 : abort())
#define furi_assert furi_check
#define FURI_LOG_E(...) (void)0
#define FURI_LOG_W(...) (void)0
#define FURI_LOG_I(...) (void)0

typedef enum { FuriStatusOk = 0, FuriStatusErrorTimeout = -2 } FuriStatus;
#define FuriWaitForever 0xFFFFFFFFU
typedef enum { FuriMutexTypeNormal } FuriMutexType;
typedef enum { FuriTimerThreadPriorityNormal, FuriTimerThreadPriorityElevated } FuriTimerThreadPriority;
typedef struct FuriMutex FuriMutex;
typedef struct FuriMessageQueue FuriMessageQueue;
typedef struct FuriString FuriString;

uint32_t furi_get_tick(void);
FuriMutex* furi_mutex_alloc(FuriMutexType type);
void furi_mutex_free(FuriMutex* mutex);
FuriStatus furi_mutex_acquire(FuriMutex* mutex, uint32_t timeout);
FuriStatus furi_mutex_release(FuriMutex* mutex);
FuriMessageQueue* furi_message_queue_alloc(uint32_t count, uint32_t size);
void furi_message_queue_free(FuriMessageQueue* queue);
FuriStatus furi_message_queue_get(FuriMessageQueue* queue, void* message, uint32_t timeout);
FuriStatus furi_message_queue_put(FuriMessageQueue* queue, const void* message, uint32_t timeout);
void furi_timer_set_thread_priority(FuriTimerThreadPriority priority);
void* furi_record_open(const char* name);
void furi_record_close(const char* name);

FuriString* furi_string_alloc(void);
FuriString* furi_string_alloc_set_str(const char* text);
FuriString* furi_string_alloc_vprintf(const char* format, va_list values);
void furi_string_free(FuriString* string);
void furi_string_reset(FuriString* string);
void furi_string_cat_str(FuriString* string, const char* text);
void furi_string_push_back(FuriString* string, char letter);
void furi_string_left(FuriString* string, size_t count);
void furi_string_right(FuriString* string, size_t from);
void furi_string_replace_at(FuriString* string, size_t at, size_t count, const char* text);
void furi_string_set_char(FuriString* string, size_t at, char letter);
int furi_string_printf(FuriString* string, const char* format, ...);
int furi_string_cmp_str(const FuriString* string, const char* text);
int furi_string_cmpi_str(const FuriString* string, const char* text);
size_t furi_string_size(const FuriString* string);
char furi_string_get_char(const FuriString* string, size_t at);
const char* furi_string_get_cstr(const FuriString* string);
#define furi_string_alloc_set furi_string_alloc_set_str
#define furi_string_cmpi furi_string_cmpi_str
#ifndef __cplusplus
static inline const char* as_it_is(const char* text) {
    return text;
}
#define furi_string_cat(string, more) \
    furi_string_cat_str(string, _Generic((more), FuriString *: furi_string_get_cstr, char*: as_it_is)(more))
#endif

typedef struct Storage Storage;
typedef struct File File;
typedef enum { FSE_OK, FSE_NOT_EXIST } FS_Error;
typedef enum { FSAM_READ = 1, FSAM_WRITE = 2, FSAM_READ_WRITE = 3 } FS_AccessMode;
typedef enum {
    FSOM_OPEN_EXISTING = 1,
    FSOM_OPEN_ALWAYS = 2,
    FSOM_OPEN_APPEND = 4,
    FSOM_CREATE_NEW = 8,
    FSOM_CREATE_ALWAYS = 16
} FS_OpenMode;
typedef struct {
    uint8_t flags;
    uint64_t size;
} FileInfo;
#define RECORD_STORAGE "storage"
#define APP_DATA_PATH(path) "/data/" path
#define APP_ASSETS_PATH(path) "/assets/" path

File* storage_file_alloc(Storage* storage);
void storage_file_free(File* file);
bool storage_file_open(File* file, const char* path, FS_AccessMode access, FS_OpenMode mode);
size_t storage_file_read(File* file, void* bytes, size_t size);
uint64_t storage_file_size(File* file);
FS_Error storage_common_stat(Storage* storage, const char* path, FileInfo* info);

typedef struct DirWalk DirWalk;
typedef enum { DirWalkOK, DirWalkError, DirWalkLast } DirWalkResult;
DirWalk* dir_walk_alloc(Storage* storage);
void dir_walk_free(DirWalk* walk);
void dir_walk_set_recursive(DirWalk* walk, bool is_recursive);
bool dir_walk_open(DirWalk* walk, const char* path);
DirWalkResult dir_walk_read(DirWalk* walk, FuriString* path, FileInfo* info);
void path_extract_extension(FuriString* path, char* extension, size_t room);
void path_extract_filename_no_ext(const char* path, FuriString* name);

typedef enum { InputKeyUp, InputKeyDown, InputKeyRight, InputKeyLeft, InputKeyOk, InputKeyBack } InputKey;
typedef enum { InputTypePress, InputTypeRelease, InputTypeShort, InputTypeLong, InputTypeRepeat } InputType;
typedef struct {
    uint32_t sequence;
    InputKey key;
    InputType type;
} InputEvent;

typedef struct Canvas Canvas;
typedef struct Gui Gui;
typedef struct ViewPort ViewPort;
typedef struct {
    const char* name;
} Icon;
typedef enum { ColorWhite, ColorBlack } Color;
typedef enum { FontPrimary, FontSecondary } Font;
typedef enum { AlignLeft, AlignRight, AlignTop, AlignBottom, AlignCenter } Align;
typedef enum { CanvasDirectionLeftToRight } CanvasDirection;
typedef enum { ViewPortOrientationHorizontal, ViewPortOrientationVertical } ViewPortOrientation;
typedef enum { GuiLayerFullscreen } GuiLayer;
typedef void (*ViewPortDrawCallback)(Canvas* canvas, void* context);
typedef void (*ViewPortInputCallback)(InputEvent* event, void* context);
#define RECORD_GUI "gui"

void canvas_set_color(Canvas* canvas, Color color);
void canvas_set_font(Canvas* canvas, Font font);
void canvas_set_custom_u8g2_font(Canvas* canvas, const uint8_t* font);
uint16_t canvas_string_width(Canvas* canvas, const char* text);
void canvas_draw_str_aligned(Canvas* canvas, int32_t x, int32_t y, Align across, Align down, const char* text);
void canvas_draw_icon(Canvas* canvas, int32_t x, int32_t y, const Icon* icon);
void canvas_draw_dot(Canvas* canvas, int32_t x, int32_t y);
void canvas_draw_line(Canvas* canvas, int32_t x1, int32_t y1, int32_t x2, int32_t y2);
void canvas_draw_box(Canvas* canvas, int32_t x, int32_t y, size_t width, size_t height);
void canvas_draw_circle(Canvas* canvas, int32_t x, int32_t y, size_t radius);
void canvas_draw_disc(Canvas* canvas, int32_t x, int32_t y, size_t radius);
void canvas_draw_triangle(Canvas* canvas, int32_t x, int32_t y, size_t base, size_t height, CanvasDirection direction);
ViewPort* view_port_alloc(void);
void view_port_free(ViewPort* port);
void view_port_enabled_set(ViewPort* port, bool is_enabled);
void view_port_set_orientation(ViewPort* port, ViewPortOrientation orientation);
void view_port_draw_callback_set(ViewPort* port, ViewPortDrawCallback callback, void* context);
void view_port_input_callback_set(ViewPort* port, ViewPortInputCallback callback, void* context);
void view_port_update(ViewPort* port);
void gui_add_view_port(Gui* gui, ViewPort* port, GuiLayer layer);
void gui_remove_view_port(Gui* gui, ViewPort* port);

typedef struct NotificationApp NotificationApp;
typedef struct {
    const char* name;
    /** How long it waits, in milliseconds. */
    int wait;
} NotificationMessage;
typedef const NotificationMessage* NotificationSequence[];
#define RECORD_NOTIFICATION "notification"
void notification_message(NotificationApp* app, const NotificationSequence* sequence);
void notification_message_block(NotificationApp* app, const NotificationSequence* sequence);

#define OCTAVE(message, n)                                                                                          \
    message(note_c##n, 0) message(note_cs##n, 0) message(note_d##n, 0) message(note_ds##n, 0) message(note_e##n, 0) \
        message(note_f##n, 0) message(note_fs##n, 0) message(note_g##n, 0) message(note_gs##n, 0)                   \
            message(note_a##n, 0) message(note_as##n, 0) message(note_b##n, 0)
#define MESSAGES(message)                                                                                        \
    OCTAVE(message, 3) OCTAVE(message, 4) OCTAVE(message, 5) OCTAVE(message, 6) message(sound_off, 0)            \
        message(delay_10, 10) message(delay_50, 50) message(delay_100, 100) message(delay_250, 250)              \
            message(delay_500, 500) message(delay_1000, 1000) message(vibro_on, 0) message(vibro_off, 0)         \
                message(red_255, 0) message(red_0, 0) message(green_255, 0) message(green_0, 0)                  \
                    message(blue_255, 0) message(blue_0, 0) message(display_backlight_on, 0)                     \
                        message(display_backlight_off, 0) message(display_backlight_enforce_on, 0)               \
                            message(display_backlight_enforce_auto, 0)
#define DECLARE(name, wait) extern const NotificationMessage message_##name;
MESSAGES(DECLARE)
#undef DECLARE
extern const NotificationSequence sequence_display_backlight_enforce_on;
extern const NotificationSequence sequence_display_backlight_enforce_auto;
extern const NotificationSequence sequence_reset_rgb;

#ifdef __cplusplus
}
#endif
