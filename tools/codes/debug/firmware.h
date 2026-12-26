// SPDX-License-Identifier: GPL-3.0-only
//
// What SWD Probe needs of the firmware, as far as its scripts and its search for the pins go: eight pins of which two
// touch the chip of chip.h, files in a folder of the computer, and lines of text for what a person would see.

#include <math.h>
#include <stdarg.h>
#include <stddef.h>
#include <stdlib.h>
#include "chip.h"

#define EXT_PATH(path) "/ext/" path
#define UNUSED(x) (void)(x)
#define furi_assert(x) (void)(x)
#define FURI_LOG_E(...)
#define FuriWaitForever 0
#define furi_mutex_acquire(...)
#define furi_mutex_release(...)
#define furi_message_queue_get_count(...) 0
// The tune of an error that nobody asked for is not worth a line.
#define notification_message_block(notification, tune) \
    if(#tune[0] != '&') printf("beep: %d\n", (const void*)(tune) == (const void*)&seq_error)

typedef int FuriMutex, FuriMessageQueue, FuriTimer, Gui, DialogsApp, NotificationApp, UsbUart, Canvas, InputEvent;
typedef int FuriLogLevel, Storage;
enum { FuriLogLevelDefault, FuriLogLevelDebug, FuriLogLevelWarn, FuriLogLevelError };
typedef struct {
    int nothing;
} ViewPort;
typedef const void* NotificationSequence[];
static const int message_note_c4, message_note_ds4, message_note_g4, message_delay_10, message_delay_50;
static const int message_delay_100, message_delay_500, message_sound_off, message_vibro_on, message_vibro_off;

// Pins

typedef struct {
    int number;
} GpioPin;
typedef enum { GpioModeInput, GpioModeOutputPushPull, GpioModeOutputOpenDrain } GpioMode;
enum { GpioPullNo, GpioPullUp, GpioSpeedVeryHigh };
static const GpioPin gpio_ext_pc0 = {0}, gpio_ext_pc1 = {1}, gpio_ext_pc3 = {2}, gpio_ext_pb2 = {3};
static const GpioPin gpio_ext_pb3 = {4}, gpio_ext_pa4 = {5}, gpio_ext_pa6 = {6}, gpio_ext_pa7 = {7};
static GpioMode pin_modes[8];
static int pin_levels[8], clock_pin, data_pin, last_clock;

static int pin_line(int pin) {
    if(pin_modes[pin] == GpioModeOutputPushPull) return pin_levels[pin];
    if(pin_modes[pin] == GpioModeOutputOpenDrain && !pin_levels[pin]) return 0;
    return pin == data_pin && chip.out >= 0 ? chip.out : 1;
}

static void pins_changed(void) {
    int clock = pin_line(clock_pin);
    if(clock && !last_clock) chip_edge(pin_line(data_pin));
    last_clock = clock;
}

static void furi_hal_gpio_init(const GpioPin* pin, GpioMode mode, int pull, int speed) {
    pin_modes[pin->number] = mode;
    pins_changed();
}
static void furi_hal_gpio_write(const GpioPin* pin, bool level) {
    pin_levels[pin->number] = level;
    pins_changed();
}
static bool furi_hal_gpio_read(const GpioPin* pin) { return pin_line(pin->number); }

static void furi_delay_us(uint32_t wait) {}
static void furi_delay_ms(uint32_t wait) { printf("wait: %u\n", wait); }

// Text

typedef struct {
    char bytes[512];
} FuriString;
static FuriString* furi_string_alloc(void) { return calloc(1, sizeof(FuriString)); }
static void furi_string_free(FuriString* text) { free(text); }
static const char* furi_string_get_cstr(FuriString* text) { return text->bytes; }
static size_t furi_string_size(FuriString* text) { return strlen(text->bytes); }
static void furi_string_cat_str(FuriString* text, const char* more) { strcat(text->bytes, more); }
static void furi_string_cat_printf(FuriString* text, const char* format, ...) {
    va_list words;
    va_start(words, format);
    vsprintf(text->bytes + strlen(text->bytes), format, words);
    va_end(words);
}
static void furi_string_cat_vprintf(FuriString* text, const char* format, va_list words) {
    vsprintf(text->bytes + strlen(text->bytes), format, words);
}
static void path_extract_dirname(const char* path, FuriString* text) {
    strcpy(text->bytes, path);
    *strrchr(text->bytes, '/') = 0;
}

// The text of a message goes nowhere else than to the display and this log.
static void furi_log_print_format(FuriLogLevel level, const char* tag, const char* format, ...) {
    if(strcmp(format, "%s: Status: %s")) return;
    va_list words;
    va_start(words, format);
    va_arg(words, const char*);
    const char* text = va_arg(words, const char*);
    va_end(words);
    const char* others[] = {"CMD: ", "Dump ", "Failed ", "Scan AP "};
    for(int i = 0; i < 4; i++) {
        if(!strncmp(text, others[i], strlen(others[i]))) return;
    }
    printf("message: %s\n", text);
}
static void view_port_update(ViewPort* view_port) {}

// What a command found, without what it says about itself.
static bool usb_uart_tx_data(UsbUart* uart, uint8_t* bytes, size_t length) {
    const char* others[] = {"ERROR: ", "write ", "read reg "};
    for(int i = 0; i < 3; i++) {
        if(!strncmp((char*)bytes, others[i], strlen(others[i]))) return true;
    }
    if(!strstr((char*)bytes, " -> ")) printf("said: %.*s", (int)length, bytes);
    return true;
}

// Dialogs

typedef struct {
    char text[256];
} DialogMessage;
enum { DialogMessageButtonLeft, DialogMessageButtonCenter, AlignLeft, AlignTop };
static const int I_app;
static bool is_yes = true;
static bool has_failed;
static DialogMessage* dialog_message_alloc(void) { return calloc(1, sizeof(DialogMessage)); }
static void dialog_message_free(DialogMessage* message) { free(message); }
#define dialog_message_set_header(...)
#define dialog_message_set_icon(...)
#define dialog_message_set_buttons(...)
#define dialog_message_set_text(message, words, ...) strcpy(message->text, words)
static int dialog_message_show(DialogsApp* dialogs, DialogMessage* message) {
    int line;
    if(sscanf(message->text, "Line %d failed", &line) == 1) {
        // Each file that called the one that failed says so again.
        if(!has_failed) printf("failed: %d\n", line);
        has_failed = true;
        return DialogMessageButtonLeft;
    }
    printf("asks: %s\n", message->text);
    return is_yes ? DialogMessageButtonCenter : DialogMessageButtonLeft;
}

// Files

typedef struct {
    FILE* file;
} File;
enum { FSAM_READ, FSAM_WRITE, FSOM_OPEN_EXISTING, FSOM_CREATE_ALWAYS };
static const char* card;
static char written[256];
static const char* on_card(const char* path) {
    static char whole[512];
    snprintf(whole, sizeof(whole), "%s%s", card, path);
    return whole;
}
static bool storage_file_exists(Storage* storage, const char* path) {
    FILE* file = fopen(on_card(path), "rb");
    if(file) fclose(file);
    return file;
}
static File* storage_file_alloc(Storage* storage) { return calloc(1, sizeof(File)); }
static void storage_file_free(File* file) { free(file); }
static bool storage_file_open(File* file, const char* path, int access, int mode) {
    if(access == FSAM_WRITE) strcpy(written, path);
    file->file = fopen(on_card(path), access == FSAM_READ ? "rb" : "wb");
    return file->file;
}
static void storage_file_close(File* file) { fclose(file->file); }
static size_t storage_file_read(File* file, void* bytes, size_t length) { return fread(bytes, 1, length, file->file); }
static size_t storage_file_write(File* file, const void* bytes, size_t length) {
    return fwrite(bytes, 1, length, file->file);
}
static uint64_t storage_file_tell(File* file) { return ftell(file->file); }
static bool storage_file_seek(File* file, uint32_t place, bool from_start) { return !fseek(file->file, place, SEEK_SET); }
static bool storage_file_eof(File* file) {
    int byte = fgetc(file->file);
    ungetc(byte, file->file);
    return byte == EOF;
}
