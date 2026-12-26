// SPDX-License-Identifier: GPL-3.0-only

// Runs one of Momentum's remotes for air conditioners with no device. The whole app is as it is, but for the panel that
// draws its buttons: what comes in names a button by its number.
//
//     program TIME [FILE]
//
// TIME is what the clock says as the app opens, and FILE is the text of the settings that are there. Each line that
// comes in is something that happens:
//
//     press N, hold N    a button of the panel
//     time N             the clock says N, and the app gets its tick
//     set N V            the line N of the settings gets its value V
//     enter N            OK on the line N of the settings
//     yes                the question is answered with its right button
//     back               Back
//
// What is sent comes out as "sent FREQUENCY DUTY LENGTHS". At the end the app is closed, and after "file" is what it
// saved.

#include "firmware.h"

extern void* ac_remote_app_alloc(void);
extern void ac_remote_app_free(void* app);

const NotificationSequence sequence_blink_white_100, sequence_blink_magenta_100, sequence_blink_stop;

static char something[64];
static uint32_t now;

static char file[2048];
static bool is_saved;
static const char* reading;

static void* context;
static bool (*on_custom)(void*, uint32_t);
static bool (*on_back)(void*);
static void (*on_tick)(void*);
static uint32_t queue[16];
static size_t queued;

struct VariableItem {
    void (*changed)(VariableItem*);
    void* context;
    uint8_t at;
};
static VariableItem items[8];
static size_t item_count;
static void (*on_enter)(void*, uint32_t);
static void* enter_context;
static void (*on_answer)(DialogExResult, void*);
static void* answer_context;

void* furi_record_open(const char* name) {
    return something;
}
void furi_record_close(const char* name) {
}
uint32_t furi_hal_rtc_get_timestamp(void) {
    return now;
}
void notification_message(NotificationApp* app, const NotificationSequence* sequence) {
}

void infrared_send_raw_ext(const uint32_t* lengths, uint32_t count, bool from_mark, uint32_t frequency, float duty) {
    assert(from_mark);
    printf("sent %u %.2f", frequency, duty);
    for (uint32_t i = 0; i < count; i++) {
        printf(" %u", lengths[i]);
    }
    puts("");
}

FuriString* furi_string_alloc(void) {
    return calloc(1, sizeof(FuriString));
}
void furi_string_free(FuriString* string) {
    free(string);
}
bool furi_string_equal(const FuriString* string, const char* text) {
    return !strcmp(string->text, text);
}

FlipperFormat* flipper_format_file_alloc(Storage* storage) {
    return (void*)something;
}
FlipperFormat* flipper_format_buffered_file_alloc(Storage* storage) {
    return (void*)something;
}
void flipper_format_free(FlipperFormat* unused) {
}
bool flipper_format_file_open_always(FlipperFormat* unused, const char* path) {
    is_saved = true;
    file[0] = 0;
    return true;
}
bool flipper_format_buffered_file_open_existing(FlipperFormat* unused, const char* path) {
    reading = file;
    return is_saved;
}
// As upstream looks for a key: from where it is on, and never back.
static bool value_of(const char* key, char* value) {
    char line[128], found[64];
    int length;
    while (sscanf(reading, "%127[^\n]%n", line, &length) == 1) {
        reading += length + (reading[length] == '\n');
        if (sscanf(line, "%63[^:]: %63[^\n]", found, value) == 2 && !strcmp(found, key)) {
            return true;
        }
    }
    return false;
}
bool flipper_format_read_uint32(FlipperFormat* unused, const char* key, uint32_t* number, uint16_t count) {
    char value[64];
    return value_of(key, value) && sscanf(value, "%u", number) == 1;
}
bool flipper_format_read_bool(FlipperFormat* unused, const char* key, bool* is_on, uint16_t count) {
    char value[64];
    if (!value_of(key, value)) {
        return false;
    }
    *is_on = !strcmp(value, "true");
    return true;
}
bool flipper_format_read_header(FlipperFormat* unused, FuriString* kind, uint32_t* version) {
    return value_of("Filetype", kind->text) && flipper_format_read_uint32(unused, "Version", version, 1);
}
static bool write_line(const char* key, const char* between, const char* value) {
    size_t length = strlen(file);
    return snprintf(file + length, sizeof file - length, "%s%s%s\n", key, between, value) < sizeof file - length;
}
bool flipper_format_write_uint32(FlipperFormat* unused, const char* key, const uint32_t* number, uint16_t count) {
    char value[16];
    snprintf(value, sizeof value, "%u", *number);
    return write_line(key, ": ", value);
}
bool flipper_format_write_bool(FlipperFormat* unused, const char* key, const bool* is_on, uint16_t count) {
    return write_line(key, ": ", *is_on ? "true" : "false");
}
bool flipper_format_write_comment_cstr(FlipperFormat* unused, const char* text) {
    return write_line("#", " ", text);
}
bool flipper_format_write_header_cstr(FlipperFormat* unused, const char* kind, uint32_t version) {
    return write_line("Filetype", ": ", kind) && flipper_format_write_uint32(unused, "Version", &version, 1);
}

// The order in which scenes come and go is that of upstream's scene_manager.c.
SceneManager* scene_manager_alloc(const SceneManagerHandlers* handlers, void* app) {
    SceneManager* scenes = calloc(1, sizeof(SceneManager));
    scenes->handlers = handlers;
    scenes->context = app;
    return scenes;
}
void scene_manager_free(SceneManager* scenes) {
    free(scenes);
}
static uint32_t top(SceneManager* scenes) {
    return scenes->open[scenes->count - 1];
}
void scene_manager_next_scene(SceneManager* scenes, uint32_t scene) {
    if (scenes->count) {
        scenes->handlers->on_exit_handlers[top(scenes)](scenes->context);
    }
    scenes->open[scenes->count++] = scene;
    scenes->handlers->on_enter_handlers[scene](scenes->context);
}
bool scene_manager_previous_scene(SceneManager* scenes) {
    if (!scenes->count) {
        return false;
    }
    uint32_t last = scenes->open[--scenes->count];
    scenes->handlers->on_exit_handlers[last](scenes->context);
    if (scenes->count) {
        scenes->handlers->on_enter_handlers[top(scenes)](scenes->context);
    }
    return scenes->count;
}
bool scene_manager_search_and_switch_to_another_scene(SceneManager* scenes, uint32_t scene) {
    uint32_t last = top(scenes);
    scenes->count = 1;
    scenes->open[scenes->count++] = scene;
    scenes->handlers->on_exit_handlers[last](scenes->context);
    scenes->handlers->on_enter_handlers[scene](scenes->context);
    return true;
}
static bool happens(SceneManager* scenes, SceneManagerEvent event) {
    return scenes->count && scenes->handlers->on_event_handlers[top(scenes)](scenes->context, event);
}
bool scene_manager_handle_custom_event(SceneManager* scenes, uint32_t event) {
    return happens(scenes, (SceneManagerEvent){SceneManagerEventTypeCustom, event});
}
bool scene_manager_handle_back_event(SceneManager* scenes) {
    return happens(scenes, (SceneManagerEvent){SceneManagerEventTypeBack}) || scene_manager_previous_scene(scenes);
}
void scene_manager_handle_tick_event(SceneManager* scenes) {
    happens(scenes, (SceneManagerEvent){SceneManagerEventTypeTick});
}

ViewDispatcher* view_dispatcher_alloc(void) {
    return (void*)something;
}
void view_dispatcher_free(ViewDispatcher* views) {
}
void view_dispatcher_enable_queue(ViewDispatcher* views) {
}
void view_dispatcher_run(ViewDispatcher* views) {
}
void view_dispatcher_set_event_callback_context(ViewDispatcher* views, void* app) {
    context = app;
}
void view_dispatcher_set_custom_event_callback(ViewDispatcher* views, bool (*callback)(void*, uint32_t)) {
    on_custom = callback;
}
void view_dispatcher_set_navigation_event_callback(ViewDispatcher* views, bool (*callback)(void*)) {
    on_back = callback;
}
void view_dispatcher_set_tick_event_callback(ViewDispatcher* views, void (*callback)(void*), uint32_t period) {
    on_tick = callback;
}
void view_dispatcher_attach_to_gui(ViewDispatcher* views, Gui* gui, ViewDispatcherType type) {
}
void view_dispatcher_add_view(ViewDispatcher* views, uint32_t id, View* view) {
}
void view_dispatcher_remove_view(ViewDispatcher* views, uint32_t id) {
}
void view_dispatcher_switch_to_view(ViewDispatcher* views, uint32_t id) {
}
void view_dispatcher_send_custom_event(ViewDispatcher* views, uint32_t event) {
    assert(queued < sizeof queue / sizeof queue[0]);
    queue[queued++] = event;
}
void view_set_orientation(View* view, ViewOrientation orientation) {
}
ViewStack* view_stack_alloc(void) {
    return (void*)something;
}
void view_stack_free(ViewStack* stack) {
}
View* view_stack_get_view(ViewStack* stack) {
    return (void*)something;
}
void view_stack_add_view(ViewStack* stack, View* view) {
}
void view_stack_remove_view(ViewStack* stack, View* view) {
}

VariableItemList* variable_item_list_alloc(void) {
    return (void*)something;
}
void variable_item_list_free(VariableItemList* list) {
}
void variable_item_list_reset(VariableItemList* list) {
    item_count = 0;
}
View* variable_item_list_get_view(VariableItemList* list) {
    return (void*)something;
}
VariableItem* variable_item_list_add(
    VariableItemList* list, const char* name, uint8_t count, void (*changed)(VariableItem*), void* app) {
    items[item_count] = (VariableItem){changed, app, 0};
    return &items[item_count++];
}
void variable_item_list_set_enter_callback(VariableItemList* list, void (*entered)(void*, uint32_t), void* app) {
    on_enter = entered;
    enter_context = app;
}
void variable_item_list_set_selected_item(VariableItemList* list, uint8_t at) {
}
void variable_item_set_current_value_index(VariableItem* item, uint8_t at) {
    item->at = at;
}
void variable_item_set_current_value_text(VariableItem* item, const char* text) {
}
uint8_t variable_item_get_current_value_index(VariableItem* item) {
    return item->at;
}
void* variable_item_get_context(VariableItem* item) {
    return item->context;
}

DialogEx* dialog_ex_alloc(void) {
    return (void*)something;
}
void dialog_ex_free(DialogEx* dialog) {
}
void dialog_ex_reset(DialogEx* dialog) {
}
View* dialog_ex_get_view(DialogEx* dialog) {
    return (void*)something;
}
void dialog_ex_set_header(DialogEx* dialog, const char* text, uint8_t x, uint8_t y, Align across, Align down) {
}
void dialog_ex_set_text(DialogEx* dialog, const char* text, uint8_t x, uint8_t y, Align across, Align down) {
}
void dialog_ex_set_left_button_text(DialogEx* dialog, const char* text) {
}
void dialog_ex_set_right_button_text(DialogEx* dialog, const char* text) {
}
void dialog_ex_set_context(DialogEx* dialog, void* app) {
    answer_context = app;
}
void dialog_ex_set_result_callback(DialogEx* dialog, void (*callback)(DialogExResult, void*)) {
    on_answer = callback;
}

// The panel. Each app has its own, and they take different things, so nothing is said of that here.
void* ac_remote_panel_alloc() {
    return something;
}
void* ac_remote_panel_get_view() {
    return something;
}
void ac_remote_panel_free() {
}
void ac_remote_panel_reset() {
}
void ac_remote_panel_reserve() {
}
void ac_remote_panel_add_item() {
}
void ac_remote_panel_add_label() {
}
void ac_remote_panel_add_icon() {
}
void ac_remote_panel_item_set_icons() {
}
void ac_remote_panel_label_set_string() {
}
void ac_remote_panel_update_view() {
}

static void settle(void) {
    while (queued) {
        uint32_t event = queue[0];
        memmove(queue, queue + 1, sizeof queue[0] * --queued);
        on_custom(context, event);
    }
}

int main(int count, char** words) {
    now = strtoul(words[1], NULL, 10);
    if (count > 2) {
        is_saved = true;
        assert(strlen(words[2]) < sizeof file);
        strcpy(file, words[2]);
    }
    void* app = ac_remote_app_alloc();
    char line[64], what[16];
    while (fgets(line, sizeof line, stdin)) {
        unsigned which = 0, value = 0;
        assert(sscanf(line, "%15s %u %u", what, &which, &value) >= 1);
        if (!strcmp(what, "press") || !strcmp(what, "hold")) {
            // In all three apps the first two kinds of events are a short press and a long one.
            queue[queued++] = !strcmp(what, "hold") | which << 16;
        } else if (!strcmp(what, "time")) {
            now = which;
            on_tick(context);
        } else if (!strcmp(what, "set")) {
            assert(which < item_count);
            items[which].at = value;
            items[which].changed(&items[which]);
        } else if (!strcmp(what, "enter")) {
            on_enter(enter_context, which);
        } else if (!strcmp(what, "yes")) {
            on_answer(DialogExResultRight, answer_context);
        } else {
            assert(!strcmp(what, "back"));
            on_back(context);
        }
        settle();
        puts("done");
    }
    while (on_back(context)) {
    }
    ac_remote_app_free(app);
    printf("file\n%s", file);
}
