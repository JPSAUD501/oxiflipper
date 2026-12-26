// SPDX-License-Identifier: GPL-3.0-only

// Runs a whole app of Momentum from outside, for the apps whose authors gave no license. It knows only what the
// firmware offers to every app, and nothing of the app itself: keys, time and random numbers go in, and what is drawn
// and saved comes out. apps.py says which file is the APP and what its ENTRY is called.
//
// The arguments are the random numbers, with commas, and the bytes of the file that is on the card, in hex, or "-" for
// no file. The input is what happens, one letter at a time:
//
//   U D L R O B   a tap of a key: it goes down, is short, and comes up
//   (U3)          a held key: it goes down, is long, repeats 3 times, and comes up
//   .             nothing for as long as the app waits
//   t             a second went by
//   ?             print the last picture
//   !             print every picture from here on
//
// A picture is one line, with what is in it between tabs: a text as x,y,text and an icon as x,y,<name>. A line that
// begins with "file" has the bytes of a file that was saved, and "end" says that the app closed by itself.

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct FuriMutex FuriMutex;
typedef struct FuriMessageQueue FuriMessageQueue;
typedef struct FuriTimer FuriTimer;
typedef struct Canvas Canvas;
typedef struct Gui Gui;
typedef struct ViewPort ViewPort;
typedef struct Storage Storage;
typedef struct File File;
typedef struct {
    const char* name;
} Icon;
typedef struct {
    uint8_t hour, minute, second, day, month;
    uint16_t year;
    uint8_t weekday;
} DateTime;
typedef enum { InputKeyUp, InputKeyDown, InputKeyRight, InputKeyLeft, InputKeyOk, InputKeyBack } InputKey;
typedef enum { InputTypePress, InputTypeRelease, InputTypeShort, InputTypeLong, InputTypeRepeat } InputType;
typedef struct {
    uint32_t sequence;
    InputKey key;
    InputType type;
} InputEvent;
typedef enum { FuriStatusOk = 0, FuriStatusErrorTimeout = -2 } FuriStatus;
enum { FontPrimary, FontSecondary, FontKeyboard, FontBigNumbers, FontBatteryPercent };
enum { AlignLeft, AlignRight, AlignTop, AlignBottom, AlignCenter };
enum { FuriWaitForever = -1, FuriMutexTypeNormal = 0, FuriTimerTypePeriodic = 1, GuiLayerFullscreen = 0 };
enum { FSAM_READ, FSAM_WRITE, FSOM_OPEN_EXISTING, FSOM_CREATE_ALWAYS };
#define RECORD_GUI "gui"
#define RECORD_STORAGE "storage"
#define APP_DATA_PATH(path) path
#define EXT_PATH(path) path
#define UNUSED(x) (void)(x)
#define COUNT_OF(x) (sizeof(x) / sizeof(x[0]))
#define furi_assert(x) (void)(x)
#define furi_check(x) (void)(x)
#define FURI_LOG_E(...)

static char anything[1];

// What is drawn.

static char picture[4096];
static bool every_picture;
static void (*draw)(Canvas*, void*);
static void* draw_context;

static void put(int x, int y, const char* before, const char* what, const char* after) {
    size_t used = strlen(picture);
    snprintf(picture + used, sizeof picture - used, "%s%d,%d,%s%s%s", used ? "\t" : "", x, y, before, what, after);
}
void canvas_draw_str(Canvas* canvas, int x, int y, const char* text) {
    put(x, y, "", text, "");
}
void canvas_draw_str_aligned(Canvas* canvas, int x, int y, int horizontal, int vertical, const char* text) {
    put(x, y, "", text, "");
}
void canvas_draw_icon(Canvas* canvas, int x, int y, const Icon* icon) {
    put(x, y, "<", icon->name, ">");
}
void elements_button_left(Canvas* canvas, const char* text) {
    put(0, 64, "Left: ", text, "");
}
void elements_button_center(Canvas* canvas, const char* text) {
    put(64, 64, "OK: ", text, "");
}
void elements_button_right(Canvas* canvas, const char* text) {
    put(127, 64, "Right: ", text, "");
}
int canvas_height(Canvas* canvas) {
    return 64;
}
int canvas_string_width(Canvas* canvas, const char* text) {
    return 6 * strlen(text);
}
#define canvas_set_font(canvas, font) (void)(font)
#define canvas_draw_rframe(...)
#define canvas_draw_rbox(...)
#define canvas_draw_line(...)
#define canvas_draw_circle(...)
#define canvas_invert_color(canvas)

void* view_port_alloc(void) {
    return anything;
}
void view_port_draw_callback_set(ViewPort* port, void (*callback)(Canvas*, void*), void* context) {
    draw = callback;
    draw_context = context;
}
void view_port_update(ViewPort* port) {
    picture[0] = 0;
    draw(NULL, draw_context);
    if (every_picture) {
        puts(picture);
    }
}
#define view_port_enabled_set(port, enabled)
#define view_port_free(port)
#define gui_add_view_port(gui, port, layer)
#define gui_remove_view_port(gui, port)

// What happens.

static void (*input)(InputEvent*, void*);
static void* input_context;
static void (*timer)(void*);
static void* timer_context;
static uint8_t queue[32][64];
static size_t item_size, first, last;

void view_port_input_callback_set(ViewPort* port, void (*callback)(InputEvent*, void*), void* context) {
    input = callback;
    input_context = context;
}
void* furi_timer_alloc(void (*callback)(void*), int type, void* context) {
    timer = callback;
    timer_context = context;
    return anything;
}
#define furi_timer_start(timer, ticks)
#define furi_timer_free(timer)
#define furi_kernel_get_tick_frequency() 1000

void* furi_message_queue_alloc(int count, int size) {
    item_size = size;
    return anything;
}
FuriStatus furi_message_queue_put(FuriMessageQueue* to, const void* item, int wait) {
    memcpy(queue[last++ % 32], item, item_size);
    return FuriStatusOk;
}
#define furi_message_queue_free(queue)

static void key(char letter, InputType type) {
    static const char letters[] = "UDRLOB";
    const char* at = strchr(letters, letter);
    if (!at) {
        fprintf(stderr, "there is no key %c\n", letter);
        exit(1);
    }
    InputEvent event = {.key = at - letters, .type = type};
    input(&event, input_context);
}

FuriStatus furi_message_queue_get(FuriMessageQueue* from, void* item, int wait) {
    while (first == last) {
        int letter = getchar();
        int count;
        switch (letter) {
        case EOF:
        case '\n':
            exit(0);
        case '.':
            return FuriStatusErrorTimeout;
        case 't':
            timer(timer_context);
            break;
        case '?':
            puts(picture);
            break;
        case '!':
            every_picture = true;
            break;
        case '(':
            letter = getchar();
            scanf("%d)", &count);
            key(letter, InputTypePress);
            key(letter, InputTypeLong);
            while (count--) {
                key(letter, InputTypeRepeat);
            }
            key(letter, InputTypeRelease);
            break;
        default:
            key(letter, InputTypePress);
            key(letter, InputTypeShort);
            key(letter, InputTypeRelease);
        }
    }
    memcpy(item, queue[first++ % 32], item_size);
    return FuriStatusOk;
}
#define furi_mutex_alloc(type) (void*)anything
#define furi_mutex_acquire(mutex, wait) FuriStatusOk
#define furi_mutex_release(mutex)
#define furi_mutex_free(mutex)
#define furi_record_open(name) (void*)anything
#define furi_record_close(name)

void furi_hal_rtc_get_datetime(DateTime* now) {
    *now = (DateTime){.hour = getenv("HOUR") ? atoi(getenv("HOUR")) : 9, .year = 2026, .month = 1, .day = 1};
}

static char* numbers;
static int given_number(void) {
    if (!*numbers) {
        fprintf(stderr, "more random numbers are needed\n");
        exit(1);
    }
    int number = strtol(numbers, &numbers, 10);
    numbers += *numbers == ',';
    return number;
}

// What is saved.

static uint8_t file[64];
static int file_length = -1;

#define storage_common_migrate(storage, from, to)
#define storage_file_alloc(storage) (void*)anything
#define storage_file_free(file)
#define storage_file_close(file)
bool storage_file_open(File* which, const char* path, int access, int mode) {
    if (access == FSAM_WRITE) {
        file_length = 0;
    }
    return file_length >= 0;
}
size_t storage_file_read(File* which, void* to, size_t length) {
    length = length < (size_t)file_length ? length : (size_t)file_length;
    memcpy(to, file, length);
    return length;
}
size_t storage_file_write(File* which, const void* from, size_t length) {
    memcpy(file, from, length);
    file_length = length;
    printf("file ");
    for (size_t at = 0; at < length; at++) {
        printf("%02x", file[at]);
    }
    puts("");
    return length;
}

// The memory that an app gets from the firmware is empty.
static void* empty_memory(size_t size) {
    return calloc(1, size);
}

// The one of the firmware does not empty the text before it writes there. The one of this computer does, and an app that
// writes a text over itself loses it here and not there.
static int text_of_firmware(char* to, size_t size, const char* format, ...) {
    char text[512];
    va_list values;
    va_start(values, format);
    int length = vsnprintf(text, sizeof text, format, values);
    va_end(values);
    size_t fits = (size_t)length < size ? (size_t)length : size - 1;
    memmove(to, text, fits);
    to[fits] = 0;
    return length;
}

#define malloc empty_memory
#define rand given_number
#define snprintf text_of_firmware
#include APP
#undef snprintf
#undef rand
#undef malloc

int main(int count, char** arguments) {
    numbers = arguments[1];
    const char* saved = arguments[2];
    if (*saved != '-') {
        for (file_length = 0; saved[2 * file_length]; file_length++) {
            sscanf(saved + 2 * file_length, "%2hhx", &file[file_length]);
        }
    }
    ENTRY(NULL);
    puts("end");
}
