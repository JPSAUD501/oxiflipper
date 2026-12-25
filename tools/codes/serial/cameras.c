// SPDX-License-Identifier: GPL-3.0-only

// The camera apps of Momentum, as far as record.py cuts them out: what they do with the bytes of the board, what they draw
// and what they save. THEIRS is the file with the cut parts, and SUITE, MAYHEM or TEXT says whose they are.

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define UNUSED(x) (void)(x)
#define furi_assert(x) (void)(x)
#define EXT_PATH(path) "/ext/" path
#define APP_DATA_PATH(path) "/data/" path
#define with_view_model(view, type, code, update) \
    {                                             \
        type = (void *)view;                      \
        {code};                                   \
    }

typedef void Gui, View, ViewDispatcher, NotificationApp, FuriThread, FuriStreamBuffer, FuriHalSerialHandle, Storage, File;
typedef struct { char text[256]; } FuriString;
typedef struct { uint16_t year; uint8_t month, day, hour, minute, second; } DateTime;
typedef const void *NotificationSequence[16];
typedef int CameraSuiteCustomEvent;

enum { FSAM_WRITE, FSOM_OPEN_ALWAYS, FSE_OK, FSE_NOT_EXIST };
#define RECORD_NOTIFICATION "notification"
#define RECORD_STORAGE "storage"
#define ColorBlack 1

static const int sequence_success, sequence_error;
static const int message_display_backlight_on, message_display_backlight_off, message_red_255, message_note_d5,
    message_note_b4, message_sound_off, message_delay_10, message_delay_50, message_delay_100;
static uint8_t shown[1024];
static uint8_t saved[2048];
static size_t saved_count;
static int alarms;

typedef void Canvas;
static void canvas_set_color(Canvas *canvas, int color) {
}
// The frame is not a part of the picture.
static void canvas_draw_frame(Canvas *canvas, int x, int y, int width, int height) {
}
static void canvas_draw_dot(Canvas *canvas, int x, int y) {
    shown[y * 16 + x / 8] |= 0x80 >> x % 8;
}

static void *furi_record_open(const char *name) {
    return NULL;
}
static void furi_record_close(const char *name) {
}
static void *storage_file_alloc(void *storage) {
    return NULL;
}
static int storage_common_stat(void *storage, const char *path, void *info) {
    return FSE_OK;
}
static bool storage_simply_mkdir(void *storage, const char *path) {
    return true;
}
static bool storage_file_open(void *file, const char *path, int access, int mode) {
    printf("name: \"%s\"\n", strrchr(path, '/') + 1);
    return true;
}
static size_t storage_file_write(void *file, const void *bytes, size_t count) {
    memcpy(saved + saved_count, bytes, count);
    saved_count += count;
    return count;
}
static void storage_file_close(void *file) {
}
static void storage_file_free(void *file) {
}
static void notification_message(void *app, const void *sequence) {
    alarms++;
}
static void furi_hal_rtc_get_datetime(DateTime *now) {
    *now = (DateTime){2026, 3, 9, 7, 5, 41};
}
static FuriString *furi_string_alloc(void) {
    return calloc(1, sizeof(FuriString));
}
static void furi_string_free(FuriString *string) {
    free(string);
}
static const char *furi_string_get_cstr(const FuriString *string) {
    return string->text;
}
static size_t furi_string_size(const FuriString *string) {
    return strlen(string->text);
}
static void furi_string_reset(FuriString *string) {
    string->text[0] = 0;
}
static void furi_string_push_back(FuriString *string, char letter) {
    const size_t length = strlen(string->text);
    string->text[length] = letter;
    string->text[length + 1] = 0;
}
#define furi_string_printf(string, ...) snprintf((string)->text, sizeof((string)->text), __VA_ARGS__)

#ifdef SUITE
typedef struct { uint32_t orientation, dither, flash, jpeg, haptic, speaker, led; } CameraSuite;
typedef void FlipperFormat;

static void *camera_suite_open_storage(void) {
    return NULL;
}
static void camera_suite_close_storage(void) {
}
static void camera_suite_close_config_file(void *file) {
}
static bool storage_file_exists(void *storage, const char *path) {
    return false;
}
static bool storage_simply_remove(void *storage, const char *path) {
    return true;
}
static void *flipper_format_file_alloc(void *storage) {
    return NULL;
}
static bool flipper_format_file_open_new(void *file, const char *path) {
    return true;
}
static bool flipper_format_rewind(void *file) {
    return true;
}
static void flipper_format_write_header_cstr(void *file, const char *type, uint32_t version) {
    printf("Filetype: %s\\nVersion: %u\\n", type, version);
}
static void flipper_format_write_uint32(void *file, const char *key, const uint32_t *value, size_t count) {
    printf("%s: %u\\n", key, *value);
}
#define FURI_LOG_D(...)
#define FURI_LOG_E(...)
#endif

#include THEIRS

static void hex(const char *key, const uint8_t *bytes, size_t count) {
    printf("%s: ", key);
    for (size_t at = 0; at < count; at++) printf("%02X", bytes[at]);
    printf("\n");
}

// Bytes without a pattern, and always the same.
static uint8_t any(void) {
    static uint32_t state = 7;
    state = state * 1103515245 + 12345;
    return state >> 16;
}

#ifndef TEXT
static uint8_t line[8192];
static size_t line_count;

static void put(uint8_t byte) {
    line[line_count++] = byte;
}

static void put_row(int number) {
    put('Y');
    put(':');
    put(number);
    for (int at = 0; at < 16; at++) put(any() & any());
}

// A picture that begins in the middle of a row and has something else between two rows.
static void put_picture(int rows) {
    for (int at = 0; at < 9; at++) put(any());
    for (int row = 0; row < rows; row++) {
        if (row == 20) put('Y'), put('x');
        if (row == 30) put('\n'), put(0);
        put_row(row);
    }
}

static UartDumpModel model;

int main(void) {
#ifdef SUITE
    // Without the row 127, which Camera Suite puts in the place of the row 0.
    put_picture(127);
    printf("\n[suite]\n");
    hex("line", line, line_count);
    for (size_t at = 0; at < line_count; at++) process_ringbuffer(&model, line[at]);
    for (int orientation = 0; orientation < 4; orientation++) {
        memset(shown, 0, sizeof(shown));
        draw_image(NULL, model.pixels, orientation);
        printf("orientation: %d\n", orientation);
        hex("shown", shown, sizeof(shown));
    }
    save_image_to_flipper_sd_card(&model);
    hex("file", saved, saved_count);

    printf("\n[suite settings]\ntext: \"");
    CameraSuite settings = {2, 1, 0, 1, 1, 0, 1};
    camera_suite_save_settings(&settings);
    printf("\"\n");
#else
    put_picture(64);
    // A second picture that ends too soon, and one Y too many.
    put('Y');
    put_row(5);
    put('Y');
    printf("\n[mayhem]\n");
    hex("line", line, line_count);
    for (size_t at = 0; at < line_count; at++) process_ringbuffer(&model, line[at]);
    model.initialized = true;
    camera_view_draw_callback(NULL, &model);
    hex("shown", shown, sizeof(shown));
    UartEchoApp app = {.view = &model};
    save_image(&app);
    hex("file", saved, saved_count);
#endif
    return 0;
}
#else
int main(void) {
    static const char *const texts[] = {
        "Camera ready\r\nIP: 192.168.4.1\r\n\r\nConnect to it",
        "\033[0;32mI (31) boot: ESP-IDF\033[0m\r\nMotion!\nMotion!!\n",
        "A line that is longer than the display is wide\nand the next",
        "one\n\n\n\rtwo\tthree\x01\x7f\xff four[5]\n",
    };
    for (size_t at = 0; at < sizeof(texts) / sizeof(texts[0]); at++) {
        UartDumpModel model = {0};
        UartEchoApp app = {0};
        alarms = 0;
        for (size_t row = 0; row < LINES_ON_SCREEN; row++) {
            model.list[row] = calloc(1, sizeof(ListElement));
            model.list[row]->text = furi_string_alloc();
        }
        printf("\n[text %zu]\nline: ", at);
        for (const char *letter = texts[at]; *letter; letter++) printf("%02X", (uint8_t)*letter);
        for (const char *letter = texts[at]; *letter; letter++) uart_echo_push_to_list(&model, &app, *letter);
        printf("\nalarms: %d\n", alarms);
        for (size_t row = 0; row <= model.line; row++) printf("row: \"%s\"\n", model.list[row]->text->text);
    }
    return 0;
}
#endif
