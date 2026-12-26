// SPDX-License-Identifier: GPL-3.0-only

// As much of the firmware's interface as Momentum's remotes for air conditioners ask for. remote.c is behind it.

#pragma once

#include <assert.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// The memory that the firmware gives out is always zero.
#define malloc(size) calloc(1, size)

#define UNUSED(x) (void)(x)
#define FURI_PACKED __attribute__((packed))
#define furi_assert(x) assert(x)
#define furi_check(x) assert(x)
#define FURI_LOG_I(...)
#define APP_DATA_PATH(path) "/data/" path
#define RECORD_GUI "gui"
#define RECORD_NOTIFICATION "notification"
#define RECORD_STORAGE "storage"
#define MAX_TIMINGS_AMOUNT 1024

typedef struct Nothing Gui, View, ViewStack, ViewDispatcher, Canvas, Storage, NotificationApp, DialogEx;
typedef struct Nothing VariableItemList, FlipperFormat;
typedef struct VariableItem VariableItem;
typedef struct {
    int nothing;
} Icon, NotificationSequence;
typedef struct {
    char text[64];
} FuriString;

typedef enum { InputTypePress, InputTypeRelease, InputTypeShort, InputTypeLong, InputTypeRepeat } InputType;
typedef enum { FontPrimary, FontSecondary, FontKeyboard } Font;
typedef enum { AlignLeft, AlignRight, AlignTop, AlignBottom, AlignCenter } Align;
typedef enum { ViewOrientationHorizontal, ViewOrientationVertical } ViewOrientation;
typedef enum { ViewDispatcherTypeFullscreen } ViewDispatcherType;
typedef enum { DialogExResultLeft, DialogExResultRight, DialogExReleaseLeft, DialogExReleaseRight } DialogExResult;
typedef enum { SceneManagerEventTypeCustom, SceneManagerEventTypeBack, SceneManagerEventTypeTick } SceneManagerEventType;

typedef struct {
    SceneManagerEventType type;
    uint32_t event;
} SceneManagerEvent;
typedef struct {
    void (*const* on_enter_handlers)(void*);
    bool (*const* on_event_handlers)(void*, SceneManagerEvent);
    void (*const* on_exit_handlers)(void*);
    uint32_t scene_num;
} SceneManagerHandlers;
typedef struct {
    const SceneManagerHandlers* handlers;
    void* context;
    uint32_t open[8];
    size_t count;
} SceneManager;

extern const NotificationSequence sequence_blink_white_100, sequence_blink_magenta_100, sequence_blink_stop;

void* furi_record_open(const char* name);
void furi_record_close(const char* name);
uint32_t furi_hal_rtc_get_timestamp(void);
void notification_message(NotificationApp* app, const NotificationSequence* sequence);
void infrared_send_raw_ext(const uint32_t* lengths, uint32_t count, bool from_mark, uint32_t frequency, float duty);

FuriString* furi_string_alloc(void);
void furi_string_free(FuriString* string);
bool furi_string_equal(const FuriString* string, const char* text);

FlipperFormat* flipper_format_file_alloc(Storage* storage);
FlipperFormat* flipper_format_buffered_file_alloc(Storage* storage);
void flipper_format_free(FlipperFormat* file);
bool flipper_format_file_open_always(FlipperFormat* file, const char* path);
bool flipper_format_buffered_file_open_existing(FlipperFormat* file, const char* path);
bool flipper_format_read_header(FlipperFormat* file, FuriString* kind, uint32_t* version);
bool flipper_format_read_uint32(FlipperFormat* file, const char* key, uint32_t* number, uint16_t count);
bool flipper_format_read_bool(FlipperFormat* file, const char* key, bool* is_on, uint16_t count);
bool flipper_format_write_header_cstr(FlipperFormat* file, const char* kind, uint32_t version);
bool flipper_format_write_comment_cstr(FlipperFormat* file, const char* text);
bool flipper_format_write_uint32(FlipperFormat* file, const char* key, const uint32_t* number, uint16_t count);
bool flipper_format_write_bool(FlipperFormat* file, const char* key, const bool* is_on, uint16_t count);

SceneManager* scene_manager_alloc(const SceneManagerHandlers* handlers, void* context);
void scene_manager_free(SceneManager* scenes);
void scene_manager_next_scene(SceneManager* scenes, uint32_t scene);
bool scene_manager_previous_scene(SceneManager* scenes);
bool scene_manager_search_and_switch_to_another_scene(SceneManager* scenes, uint32_t scene);
bool scene_manager_handle_custom_event(SceneManager* scenes, uint32_t event);
bool scene_manager_handle_back_event(SceneManager* scenes);
void scene_manager_handle_tick_event(SceneManager* scenes);

ViewDispatcher* view_dispatcher_alloc(void);
void view_dispatcher_free(ViewDispatcher* views);
void view_dispatcher_enable_queue(ViewDispatcher* views);
void view_dispatcher_run(ViewDispatcher* views);
void view_dispatcher_set_event_callback_context(ViewDispatcher* views, void* context);
void view_dispatcher_set_custom_event_callback(ViewDispatcher* views, bool (*callback)(void*, uint32_t));
void view_dispatcher_set_navigation_event_callback(ViewDispatcher* views, bool (*callback)(void*));
void view_dispatcher_set_tick_event_callback(ViewDispatcher* views, void (*callback)(void*), uint32_t period);
void view_dispatcher_attach_to_gui(ViewDispatcher* views, Gui* gui, ViewDispatcherType type);
void view_dispatcher_add_view(ViewDispatcher* views, uint32_t id, View* view);
void view_dispatcher_remove_view(ViewDispatcher* views, uint32_t id);
void view_dispatcher_switch_to_view(ViewDispatcher* views, uint32_t id);
void view_dispatcher_send_custom_event(ViewDispatcher* views, uint32_t event);
void view_set_orientation(View* view, ViewOrientation orientation);
ViewStack* view_stack_alloc(void);
void view_stack_free(ViewStack* stack);
View* view_stack_get_view(ViewStack* stack);
void view_stack_add_view(ViewStack* stack, View* view);
void view_stack_remove_view(ViewStack* stack, View* view);

VariableItemList* variable_item_list_alloc(void);
void variable_item_list_free(VariableItemList* list);
void variable_item_list_reset(VariableItemList* list);
View* variable_item_list_get_view(VariableItemList* list);
VariableItem* variable_item_list_add(
    VariableItemList* list, const char* name, uint8_t count, void (*changed)(VariableItem*), void* context);
void variable_item_list_set_enter_callback(VariableItemList* list, void (*entered)(void*, uint32_t), void* context);
void variable_item_list_set_selected_item(VariableItemList* list, uint8_t at);
void variable_item_set_current_value_index(VariableItem* item, uint8_t at);
void variable_item_set_current_value_text(VariableItem* item, const char* text);
uint8_t variable_item_get_current_value_index(VariableItem* item);
void* variable_item_get_context(VariableItem* item);

DialogEx* dialog_ex_alloc(void);
void dialog_ex_free(DialogEx* dialog);
void dialog_ex_reset(DialogEx* dialog);
View* dialog_ex_get_view(DialogEx* dialog);
void dialog_ex_set_header(DialogEx* dialog, const char* text, uint8_t x, uint8_t y, Align across, Align down);
void dialog_ex_set_text(DialogEx* dialog, const char* text, uint8_t x, uint8_t y, Align across, Align down);
void dialog_ex_set_left_button_text(DialogEx* dialog, const char* text);
void dialog_ex_set_right_button_text(DialogEx* dialog, const char* text);
void dialog_ex_set_context(DialogEx* dialog, void* context);
void dialog_ex_set_result_callback(DialogEx* dialog, void (*callback)(DialogExResult, void*));
