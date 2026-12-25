// SPDX-License-Identifier: GPL-3.0-only

// Runs 4 in a Row or Game 15 of Momentum whole, with a pretend firmware around it that knows nothing of its rules. The
// authors of both gave no license. So this file only names what the firmware offers to any app, and puzzles.py finds
// the rest at the time of building.
//
// A line has three words: the file on the card, in hex, or - for none; the random numbers, from 0 to 99, two digits
// each, or - for none, which are given again from the first when they run out; and the keys:
//
//     < > ^ v    an arrow, pressed and let go      +    after a key: it was held for a second
//     o b        OK and Back                       .    a turn of the clock of the app, if it has one
//
// When the keys run out, Back is pressed until the app closes.
//
// The answer is a list of words, in the order in which things happened:
//
//     saved=HEX    the file was written
//     buzz=N@K     N vibrations, after K turns of the clock, and beeps=N the sounds in between
//     says=TEXT@K  a text of more than seven letters came up at key K, with _ for each space
//     random=N     how many random numbers were taken, at the end
//     closed=K     the app closed at key K
//     board=.XO    the letters on the last picture, from the top row, and at=N the column of the marks around one
//     turn=X       whose turn the last picture says it is, and score=X-O the score there
//
// In the recorded files, `file` is what is on the card before, `deals` the board that a new game would come to with the
// numbers that were given, and `dealt` whether the app plays with a board or shuffles it again.

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define UNUSED(x) (void)(x)
#define furi_assert(x)
#define FURI_LOG_E(...)
#define EXT_PATH(path) "/ext/" path
#define STORAGE_APP_DATA_PATH_PREFIX "/data"
enum { RECORD_GUI, RECORD_NOTIFICATION, RECORD_STORAGE };
enum { FuriWaitForever = -1 };
enum { FuriMutexTypeNormal, FuriTimerTypePeriodic, GuiLayerFullscreen, DolphinDeedPluginGameStart };
enum { ColorWhite, ColorBlack, FontPrimary, FontSecondary, AlignCenter };
enum { FSAM_READ, FSAM_WRITE, FSOM_OPEN_EXISTING, FSOM_CREATE_ALWAYS };
typedef enum { FuriStatusOk, FuriStatusError } FuriStatus;
typedef enum { InputKeyUp, InputKeyDown, InputKeyRight, InputKeyLeft, InputKeyOk, InputKeyBack } InputKey;
typedef enum { InputTypePress, InputTypeRelease, InputTypeShort, InputTypeLong, InputTypeRepeat } InputType;
typedef struct {
    InputKey key;
    InputType type;
} InputEvent;
typedef void Canvas, FuriMutex, FuriMessageQueue, FuriTimer, ViewPort, Gui, NotificationApp, Storage, File;

typedef const char* const NotificationSequence[];
static const char message_vibro_on = '!', message_note_ds4 = '~';
static const char message_vibro_off, message_delay_10, message_sound_off;
static NotificationSequence sequence_single_vibro = {"!", NULL};
static NotificationSequence sequence_double_vibro = {"!", "!", NULL};
static NotificationSequence sequence_display_backlight_enforce_on = {NULL};
static NotificationSequence sequence_display_backlight_enforce_auto = {NULL};

static const char* next_key;
static const char* first_key;
static const char* random_numbers;
static int random_count;
static int turns;

static uint8_t file[256];
static int file_length = -1;

static void (*on_draw)(Canvas*, void*);
static void* draw_context;
static void (*on_input)(InputEvent*, void*);
static void* input_context;
static void (*on_turn)(void*);

static char board[7][8];
static int marks;
static char turn;
static char score[2][16];
static char said[64];
static bool is_saying;

static struct {
    size_t size;
    int first, count;
    uint8_t bytes[64][64];
} queue;

static void notify(const char* const* sequence) {
    int buzzes = 0, beeps = 0;
    for (; *sequence; sequence++) {
        buzzes += **sequence == '!';
        beeps += **sequence == '~';
    }
    if (buzzes) {
        printf(" buzz=%d@%d", buzzes, turns);
    }
    if (beeps) {
        printf(" beeps=%d", beeps);
    }
}
#define notification_message(app, sequence) notify(*(sequence))
#define notification_message_block(app, sequence) notify(*(sequence))

static int given_number(void) {
    if (random_numbers[0] == '-') {
        return 0;
    }
    const char* number = random_numbers + 2 * (random_count++ % (strlen(random_numbers) / 2));
    return (number[0] - '0') * 10 + number[1] - '0';
}

#define furi_record_open(name) ((void*)1)
#define furi_record_close(name)
#define furi_kernel_get_tick_frequency() 1000
#define furi_delay_ms(time)
#define dolphin_deed(deed)
#define furi_mutex_alloc(type) ((void*)1)
#define furi_mutex_acquire(mutex, time) FuriStatusOk
#define furi_mutex_release(mutex)
#define furi_mutex_free(mutex)
#define furi_timer_start(timer, pace)
#define furi_timer_free(timer)
#define gui_add_view_port(gui, port, layer)
#define gui_remove_view_port(gui, port)
#define view_port_alloc() ((void*)1)
#define view_port_free(port)
#define view_port_enabled_set(port, is_enabled)
#define storage_common_migrate(storage, from, to)
#define storage_file_alloc(storage) ((void*)1)
#define storage_file_close(file)
#define storage_file_free(file)
#define canvas_clear(canvas)
#define canvas_set_font(canvas, font)
#define canvas_set_color(canvas, color)
#define canvas_draw_box(...)
#define canvas_draw_rbox(...)
#define canvas_draw_rframe(...)
#define canvas_draw_dot(...)
#define canvas_draw_xbm(...)
#define view_port_draw_callback_set(port, callback, context) (on_draw = (void*)(callback), draw_context = (context))
#define view_port_input_callback_set(port, callback, context) (on_input = (void*)(callback), input_context = (context))
#define furi_timer_alloc(callback, type, context) (on_turn = (callback), (void*)1)

static void show_text(int x, int y, const char* text) {
    if (strlen(text) > 7) {
        is_saying = true;
        if (strcmp(said, text)) {
            strcpy(said, text);
            printf(" says=");
            for (const char* letter = text; *letter; letter++) {
                putchar(*letter == ' ' ? '_' : *letter);
            }
            printf("@%d", (int)(next_key - first_key));
        }
        return;
    }
    if (!strcmp(text, "[ ]")) {
        marks = x / 10;
    } else if (!strncmp(text, "Turn: ", 6)) {
        turn = text[6];
    } else if (x < 80 && !text[1]) {
        board[(y - 10) / 10][(x - 10) / 10] = *text == '_' ? '.' : *text;
    } else if (x == 90) {
        strcpy(score[(y - 20) / 10], text);
    }
}
#define canvas_draw_str(canvas, x, y, text) show_text(x, y, text)
#define canvas_draw_str_aligned(canvas, x, y, across, down, text) show_text(x, y, text)

static void view_port_update(ViewPort* port) {
    is_saying = false;
    on_draw((void*)1, draw_context);
    if (!is_saying) {
        said[0] = 0;
    }
}

static FuriMessageQueue* furi_message_queue_alloc(int count, size_t size) {
    queue.size = size;
    return &queue;
}
#define furi_message_queue_free(which)

static FuriStatus furi_message_queue_put(FuriMessageQueue* which, const void* message, int time) {
    memcpy(queue.bytes[(queue.first + queue.count++) % 64], message, queue.size);
    return FuriStatusOk;
}

static void press(InputKey key, InputType type) {
    InputEvent event = {key, type};
    on_input(&event, input_context);
}

static FuriStatus furi_message_queue_get(FuriMessageQueue* which, void* message, int time) {
    while (!queue.count) {
        char letter = *next_key ? *next_key++ : 'b';
        if (letter == '.') {
            turns++;
            on_turn(NULL);
            continue;
        }
        InputKey key = strchr("^v><ob", letter) - "^v><ob";
        press(key, InputTypePress);
        if (*next_key == '+') {
            next_key++;
            press(key, InputTypeLong);
            for (int i = 0; i < 4; i++) {
                press(key, InputTypeRepeat);
            }
        } else {
            press(key, InputTypeShort);
        }
        press(key, InputTypeRelease);
    }
    memcpy(message, queue.bytes[queue.first], queue.size);
    queue.first = (queue.first + 1) % 64;
    queue.count--;
    return FuriStatusOk;
}

static bool storage_file_open(File* handle, const char* path, int access, int mode) {
    if (access == FSAM_WRITE) {
        file_length = 0;
    }
    return file_length >= 0;
}

static size_t storage_file_read(File* handle, void* to, size_t size) {
    size_t length = (size_t)file_length < size ? (size_t)file_length : size;
    memcpy(to, file, length);
    return length;
}

static size_t storage_file_write(File* handle, const void* from, size_t size) {
    memcpy(file, from, size);
    file_length = size;
    printf(" saved=");
    for (size_t i = 0; i < size; i++) {
        printf("%02x", file[i]);
    }
    return size;
}

#define rand given_number
#include "app.c"
#undef rand

int main(int count, char** words) {
    if (words[1][0] != '-') {
        file_length = strlen(words[1]) / 2;
        for (int i = 0; i < file_length; i++) {
            sscanf(words[1] + 2 * i, "%2hhx", &file[i]);
        }
    }
    random_numbers = words[2];
    first_key = next_key = words[3];
    ENTRY(NULL);
    printf(" random=%d closed=%d", random_count, (int)(next_key - first_key));
    if (turn) {
        printf(" board=%s", board[0]);
        for (int row = 1; row < 6; row++) {
            printf("/%s", board[row]);
        }
        printf(" at=%d turn=%c score=%s-%s", marks + 1, turn, score[0], score[1]);
    }
    printf("\n");
}
