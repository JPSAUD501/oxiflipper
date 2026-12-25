// SPDX-License-Identifier: GPL-3.0-only

// The parts of four of Momentum's apps that work something out, over stand-ins for the firmware. converters.py cuts them
// out of the source, and each file that is included here is one of them.
//
//     converters key cyfral|metakom BYTES     each way and the number of the Dallas key
//     converters song BPM DURATION OCTAVE NOTES     the pulses, as they are in the file
//     converters list KEY     the file with the codes
//     converters recording PULSES     what is counted in one line of a recording
//     converters code FREQUENCY BITS TE BAUD REPEAT DELAY KEY     what is worked out of a code

#include <ctype.h>
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define UNUSED(x) (void)(x)
#define furi_crash(...) abort()
#define FURI_LOG_D(...)

typedef struct {
    char text[256];
} FuriString;
typedef void File;
typedef struct {
    int text_buffer;
} SubAnalyzerApp;

static const char* furi_string_get_cstr(const FuriString* string) {
    return string->text;
}
static size_t furi_string_size(const FuriString* string) {
    return strlen(string->text);
}
static bool furi_string_empty(const FuriString* string) {
    return !string->text[0];
}
static char furi_string_get_char(const FuriString* string, size_t at) {
    return at < strlen(string->text) ? string->text[at] : 0;
}
#define furi_string_printf(string, ...) snprintf((string)->text, sizeof((string)->text), __VA_ARGS__)
#define furi_string_cat_printf(string, ...) printf(__VA_ARGS__)

static void storage_file_write(File* file, const uint8_t* data, size_t count) {
    fwrite(data, 1, count, stdout);
}
static void fmf2sub_file_write(File* file, const char* text) {
    fputs(text, stdout);
}

// The common check of 1-Wire: x^8 + x^5 + x^4 + 1, with the lowest bit first.
static uint8_t maxim_crc8(const uint8_t* data, uint8_t count, uint8_t crc) {
    for(int at = 0; at < count; at++) {
        crc ^= data[at];
        for(int bit = 0; bit < 8; bit++)
            crc = crc & 1 ? crc >> 1 ^ 0x8C : crc >> 1;
    }
    return crc;
}

#include "ways.h"

static void key(const char* kind, const char* text) {
    uint8_t code[4] = {0}, dallas[8];
    for(int at = 0; at < 4 && sscanf(text + 2 * at, "%2hhx", &code[at]) == 1; at++)
        ;
#define WAY(name, call)                                                     \
    call;                                                                   \
    printf("%s: ", name);                                                    \
    for(int at = 0; at < 8; at++)                                           \
        printf("%02X", dallas[at]);                                        \
    puts("");
    if(!strcmp(kind, "metakom")) {
        WAY("direct", metakom_to_dallas(code, dallas, 0))
        WAY("reversed", metakom_to_dallas(code, dallas, 1))
        return;
    }
    WAY("C1", cyfral_to_dallas_c1(code, dallas))
    WAY("C2", cyfral_to_dallas_c2(code, dallas))
    WAY("C2 Alt", cyfral_to_dallas_c2_alt(code, dallas))
    WAY("C3", cyfral_to_dallas_c3(code, dallas))
    WAY("C4", cyfral_to_dallas_c4(code, dallas))
    WAY("C5", cyfral_to_dallas_c5(code, dallas))
    WAY("C6", cyfral_to_dallas_c6(code, dallas))
    WAY("C7", cyfral_to_dallas_c7(code, dallas))
}

typedef struct {
    struct {
        FuriString* notes;
        uint32_t bpm, duration, octave;
    } data;
} Model;

static void song(char** words) {
    FuriString text, string, *tmp_string = &string;
    furi_string_printf(&text, "%s", words[3]);
    Model of = {{&text, atoi(words[0]), atoi(words[1]), atoi(words[2])}}, *model = &of;
    File* file = NULL;
#include "notes.h"
}

static void list(const char* text) {
    FuriString string, *key = &string;
    furi_string_printf(key, "%s", text);
    File* file = NULL;
    bool ok = true;
#include "list.h"
}

static void recording(const char* raw_str) {
#include "recording.h"
}

static void code(char** words) {
    uint32_t numbers[6];
    for(int at = 0; at < 6; at++)
        numbers[at] = atoi(words[at]);
    uint32_t frequency = numbers[0], bits = numbers[1], te = numbers[2];
    uint32_t baud = numbers[3], repeat = numbers[4], delay = numbers[5];
    FuriString string, *key_data = &string;
    furi_string_printf(key_data, "%s", words[6]);
#include "calculations.h"
}

int main(int count, char** words) {
    const char* what = words[1];
    if(!strcmp(what, "key")) key(words[2], words[3]);
    if(!strcmp(what, "song")) song(words + 2);
    if(!strcmp(what, "list")) list(words[2]);
    if(!strcmp(what, "recording")) recording(words[2]);
    if(!strcmp(what, "code")) code(words + 2);
    return 0;
}
