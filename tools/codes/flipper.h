// SPDX-License-Identifier: GPL-3.0-only

// As much of the firmware's interface as a small game of Momentum's asks for, so that the whole app runs on a computer.
// flipper.c is behind it.

#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// The memory that the firmware gives out is always zero.
#define malloc(size) calloc(1, size)

#define UNUSED(x) (void)(x)
#define furi_assert(x)
#define FURI_LOG_E(...)
#define EXT_PATH(path) "/ext/" path
#define APP_DATA_PATH(path) "/data/" path
#define RECORD_GUI "gui"
#define RECORD_STORAGE "storage"

enum { FuriWaitForever = -1 };
typedef enum { FuriStatusOk = 0, FuriStatusErrorTimeout = -2 } FuriStatus;
typedef enum { FuriMutexTypeNormal } FuriMutexType;
typedef enum { FuriTimerTypePeriodic } FuriTimerType;
typedef enum { ColorWhite, ColorBlack } Color;
typedef enum { FontPrimary, FontSecondary } Font;
typedef enum { AlignLeft, AlignRight, AlignTop, AlignBottom, AlignCenter } Align;
typedef enum { GuiLayerFullscreen } GuiLayer;
typedef enum { InputKeyUp, InputKeyDown, InputKeyRight, InputKeyLeft, InputKeyOk, InputKeyBack } InputKey;
typedef enum { InputTypePress, InputTypeRelease, InputTypeShort, InputTypeLong, InputTypeRepeat } InputType;
typedef enum { FSAM_READ, FSAM_WRITE } FS_AccessMode;
typedef enum { FSOM_OPEN_EXISTING, FSOM_CREATE_ALWAYS } FS_OpenMode;

typedef struct Nothing Canvas, Gui, FuriMutex, FuriTimer, FuriMessageQueue, ViewPort, Storage, File;
typedef struct {
    const char* name;
} Icon;
typedef const Icon IconAnimation;
typedef struct {
    InputKey key;
    InputType type;
} InputEvent;

void* furi_record_open(const char* name);
void furi_record_close(const char* name);
uint32_t furi_kernel_get_tick_frequency(void);
FuriMutex* furi_mutex_alloc(FuriMutexType type);
void furi_mutex_free(FuriMutex* mutex);
FuriStatus furi_mutex_acquire(FuriMutex* mutex, uint32_t wait);
FuriStatus furi_mutex_release(FuriMutex* mutex);
FuriTimer* furi_timer_alloc(void (*callback)(void*), FuriTimerType type, void* context);
void furi_timer_free(FuriTimer* timer);
FuriStatus furi_timer_start(FuriTimer* timer, uint32_t milliseconds);
FuriMessageQueue* furi_message_queue_alloc(uint32_t count, uint32_t size);
void furi_message_queue_free(FuriMessageQueue* queue);
FuriStatus furi_message_queue_put(FuriMessageQueue* queue, const void* message, uint32_t wait);
FuriStatus furi_message_queue_get(FuriMessageQueue* queue, void* message, uint32_t wait);

void gui_add_view_port(Gui* gui, ViewPort* port, GuiLayer layer);
void gui_remove_view_port(Gui* gui, ViewPort* port);
ViewPort* view_port_alloc(void);
void view_port_free(ViewPort* port);
void view_port_enabled_set(ViewPort* port, bool is_enabled);
void view_port_update(ViewPort* port);
void view_port_draw_callback_set(ViewPort* port, void (*callback)(Canvas*, void*), void* context);
void view_port_input_callback_set(ViewPort* port, void (*callback)(InputEvent*, void*), void* context);

IconAnimation* icon_animation_alloc(const Icon* icon);
void icon_animation_free(IconAnimation* animation);
void icon_animation_start(IconAnimation* animation);

void canvas_set_bitmap_mode(Canvas* canvas, bool is_transparent);
void canvas_set_color(Canvas* canvas, Color color);
void canvas_set_font(Canvas* canvas, Font font);
void canvas_draw_icon(Canvas* canvas, int32_t x, int32_t y, const Icon* icon);
void canvas_draw_icon_animation(Canvas* canvas, int32_t x, int32_t y, IconAnimation* animation);
void canvas_draw_line(Canvas* canvas, int32_t x1, int32_t y1, int32_t x2, int32_t y2);
void canvas_draw_box(Canvas* canvas, int32_t x, int32_t y, size_t width, size_t height);
void canvas_draw_rframe(Canvas* canvas, int32_t x, int32_t y, size_t width, size_t height, size_t radius);
void canvas_draw_str_aligned(Canvas* canvas, int32_t x, int32_t y, Align across, Align down, const char* text);

File* storage_file_alloc(Storage* storage);
void storage_file_free(File* file);
bool storage_file_open(File* file, const char* path, FS_AccessMode access, FS_OpenMode mode);
bool storage_file_close(File* file);
size_t storage_file_read(File* file, void* bytes, size_t count);
size_t storage_file_write(File* file, const void* bytes, size_t count);
int storage_common_migrate(Storage* storage, const char* from, const char* to);
