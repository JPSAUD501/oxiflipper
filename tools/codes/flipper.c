// SPDX-License-Identifier: GPL-3.0-only

// Runs a whole game of Momentum's with no device, and knows nothing of what is inside it: keys and time go in, and what
// it draws and saves comes out.
//
//     program SEED FILE|none [bits]
//
// SEED begins the random numbers, and with "bits" each of them is 0 or 1. FILE is the content of the file that the app
// kept, in hex, and may be empty. Each line that comes in is something that happens: "tick", or a key and what it does,
// such as "ok press". Each answer is one line, with a ";" after each thing: the parts of the picture, such as
// "coin 90 12", and before them what was done with files and timers. The line "gone" says that the app has closed.

#include "flipper.h"
#undef malloc

int32_t ENTRY(void* nothing);

static uint32_t chance;
static bool is_bits;

int rand(void) {
    chance ^= chance << 13;
    chance ^= chance >> 17;
    chance ^= chance << 5;
    return is_bits ? chance >> 16 & 1 : chance & 0x7fffffff;
}

static uint8_t saved[256];
static size_t saved_length;
static bool is_saved;

static void (*on_timer)(void*);
static void* timer_context;
static void (*on_draw)(Canvas*, void*);
static void* draw_context;
static void (*on_input)(InputEvent*, void*);
static void* input_context;

static uint8_t queue[8][64];
static size_t message_size, queued;

static void something_happens(void) {
    static const char* const keys[] = {"up", "down", "right", "left", "ok", "back"};
    static const char* const types[] = {"press", "release", "short", "long", "repeat"};
    char line[64], key[16], type[16];
    puts("");
    fflush(stdout);
    if (!fgets(line, sizeof line, stdin)) {
        exit(0);
    }
    if (!strcmp(line, "tick\n")) {
        on_timer(timer_context);
        return;
    }
    int which = -1, what = -1;
    if (sscanf(line, "%15s %15s", key, type) == 2) {
        for (int i = 0; i < 6; i++) {
            which = strcmp(key, keys[i]) ? which : i;
        }
        for (int i = 0; i < 5; i++) {
            what = strcmp(type, types[i]) ? what : i;
        }
    }
    if (which < 0 || what < 0) {
        fprintf(stderr, "this cannot happen: %s", line);
        exit(1);
    }
    InputEvent event = {which, what};
    on_input(&event, input_context);
}

void* furi_record_open(const char* name) {
    return NULL;
}
void furi_record_close(const char* name) {
}
uint32_t furi_kernel_get_tick_frequency(void) {
    return 1000;
}

static int something;
FuriMutex* furi_mutex_alloc(FuriMutexType type) {
    return (void*)&something;
}
void furi_mutex_free(FuriMutex* mutex) {
}
FuriStatus furi_mutex_acquire(FuriMutex* mutex, uint32_t wait) {
    return FuriStatusOk;
}
FuriStatus furi_mutex_release(FuriMutex* mutex) {
    return FuriStatusOk;
}

FuriTimer* furi_timer_alloc(void (*callback)(void*), FuriTimerType type, void* context) {
    on_timer = callback;
    timer_context = context;
    return NULL;
}
void furi_timer_free(FuriTimer* timer) {
}
FuriStatus furi_timer_start(FuriTimer* timer, uint32_t milliseconds) {
    printf("every %u;", milliseconds);
    return FuriStatusOk;
}

FuriMessageQueue* furi_message_queue_alloc(uint32_t count, uint32_t size) {
    if (size > sizeof queue[0]) {
        abort();
    }
    message_size = size;
    return NULL;
}
void furi_message_queue_free(FuriMessageQueue* unused) {
}
FuriStatus furi_message_queue_put(FuriMessageQueue* unused, const void* message, uint32_t wait) {
    memcpy(queue[queued++], message, message_size);
    return FuriStatusOk;
}
FuriStatus furi_message_queue_get(FuriMessageQueue* unused, void* message, uint32_t wait) {
    if (!queued) {
        something_happens();
    }
    memcpy(message, queue[0], message_size);
    memmove(queue[0], queue[1], sizeof queue[0] * --queued);
    return FuriStatusOk;
}

void gui_add_view_port(Gui* gui, ViewPort* port, GuiLayer layer) {
}
void gui_remove_view_port(Gui* gui, ViewPort* port) {
}
ViewPort* view_port_alloc(void) {
    return NULL;
}
void view_port_free(ViewPort* port) {
}
void view_port_enabled_set(ViewPort* port, bool is_enabled) {
}
void view_port_update(ViewPort* port) {
    on_draw((void*)&something, draw_context);
}
void view_port_draw_callback_set(ViewPort* port, void (*callback)(Canvas*, void*), void* context) {
    on_draw = callback;
    draw_context = context;
}
void view_port_input_callback_set(ViewPort* port, void (*callback)(InputEvent*, void*), void* context) {
    on_input = callback;
    input_context = context;
}

IconAnimation* icon_animation_alloc(const Icon* icon) {
    return icon;
}
void icon_animation_free(IconAnimation* animation) {
}
void icon_animation_start(IconAnimation* animation) {
}

void canvas_set_bitmap_mode(Canvas* canvas, bool is_transparent) {
}
void canvas_set_color(Canvas* canvas, Color color) {
}
void canvas_set_font(Canvas* canvas, Font font) {
}
void canvas_draw_icon(Canvas* canvas, int32_t x, int32_t y, const Icon* icon) {
    printf("%s %d %d;", icon->name, x, y);
}
void canvas_draw_icon_animation(Canvas* canvas, int32_t x, int32_t y, IconAnimation* animation) {
    canvas_draw_icon(canvas, x, y, animation);
}
void canvas_draw_line(Canvas* canvas, int32_t x1, int32_t y1, int32_t x2, int32_t y2) {
    printf("line %d %d %d %d;", x1, y1, x2, y2);
}
void canvas_draw_box(Canvas* canvas, int32_t x, int32_t y, size_t width, size_t height) {
    printf("box %d %d %zu %zu;", x, y, width, height);
}
void canvas_draw_rframe(Canvas* canvas, int32_t x, int32_t y, size_t width, size_t height, size_t radius) {
    printf("frame %d %d %zu %zu;", x, y, width, height);
}
void canvas_draw_str_aligned(Canvas* canvas, int32_t x, int32_t y, Align across, Align down, const char* text) {
    printf("text %d %d %s;", x, y, text);
}

File* storage_file_alloc(Storage* storage) {
    return NULL;
}
void storage_file_free(File* file) {
}
bool storage_file_open(File* file, const char* path, FS_AccessMode access, FS_OpenMode mode) {
    printf("%s %s;", access == FSAM_READ ? "reads" : "writes", path);
    if (mode == FSOM_CREATE_ALWAYS) {
        is_saved = true;
        saved_length = 0;
    }
    return is_saved;
}
bool storage_file_close(File* file) {
    return true;
}
size_t storage_file_read(File* file, void* bytes, size_t count) {
    count = count < saved_length ? count : saved_length;
    memcpy(bytes, saved, count);
    return count;
}
size_t storage_file_write(File* file, const void* bytes, size_t count) {
    if (count > sizeof saved - saved_length) {
        abort();
    }
    memcpy(saved + saved_length, bytes, count);
    saved_length += count;
    printf("saves ");
    for (size_t i = 0; i < count; i++) {
        printf("%02x", ((const uint8_t*)bytes)[i]);
    }
    printf(";");
    return count;
}
int storage_common_migrate(Storage* storage, const char* from, const char* to) {
    printf("moves %s to %s;", from, to);
    return 0;
}

int main(int count, char** words) {
    if (count < 3) {
        return 2;
    }
    chance = strtoul(words[1], NULL, 10) * 2654435761u | 1;
    is_bits = count > 3;
    is_saved = strcmp(words[2], "none") != 0;
    unsigned byte;
    for (const char* at = words[2]; is_saved && saved_length < sizeof saved && sscanf(at, "%2x", &byte) == 1; at += 2) {
        saved[saved_length++] = byte;
    }
    ENTRY(NULL);
    puts("gone");
}
