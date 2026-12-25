// SPDX-License-Identifier: GPL-3.0-only

// Feeds signals to the decoders of Weather Station, or with the word "tires" to those of TPMS Reader, and writes the
// files that the app would save.
//
//   sensors [tires] < signals > files
//
// Each line of the input has a 0 for the preset AM650 or a 1 for one of its own, and then the pulses in microseconds,
// positive when high. The answer is one line in quotes for each message that was heard, and then an empty one. The
// decoders are new for each line.

#include "firmware.h"

#include <lib/subghz/protocols/base.h>
#include <lib/subghz/registry.h>

extern const SubGhzProtocolRegistry weather_station_protocol_registry;
extern const SubGhzProtocolRegistry tpms_protocol_registry;

FuriString* furi_string_alloc(void) {
    return malloc(sizeof(FuriString));
}

void furi_string_free(FuriString* string) {
    free(string);
}

const char* furi_string_get_cstr(const FuriString* string) {
    return string->text;
}

void furi_string_set(FuriString* string, const char* text) {
    snprintf(string->text, sizeof(string->text), "%s", text);
}

static int add(FuriString* string, const char* format, va_list words) {
    size_t length = strlen(string->text);
    return vsnprintf(string->text + length, sizeof(string->text) - length, format, words);
}

int furi_string_printf(FuriString* string, const char* format, ...) {
    va_list words;
    va_start(words, format);
    string->text[0] = 0;
    int length = add(string, format, words);
    va_end(words);
    return length;
}

int furi_string_cat_printf(FuriString* string, const char* format, ...) {
    va_list words;
    va_start(words, format);
    int length = add(string, format, words);
    va_end(words);
    return length;
}

Stream* flipper_format_get_raw_stream(FlipperFormat* file) {
    return file;
}

void stream_clean(Stream* stream) {
    stream->text[0] = 0;
}

bool flipper_format_rewind(FlipperFormat* file) {
    return true;
}

bool flipper_format_write_header_cstr(FlipperFormat* file, const char* kind, uint32_t version) {
    furi_string_cat_printf(file, "Filetype: %s\nVersion: %u\n", kind, version);
    return true;
}

bool flipper_format_write_string_cstr(FlipperFormat* file, const char* key, const char* text) {
    furi_string_cat_printf(file, "%s: %s\n", key, text);
    return true;
}

bool flipper_format_write_uint32(FlipperFormat* file, const char* key, const uint32_t* numbers, uint16_t count) {
    furi_string_cat_printf(file, "%s: %u\n", key, *numbers);
    return true;
}

bool flipper_format_write_float(FlipperFormat* file, const char* key, const float* numbers, uint16_t count) {
    furi_string_cat_printf(file, "%s: %f\n", key, *numbers);
    return true;
}

bool flipper_format_write_hex(FlipperFormat* file, const char* key, const uint8_t* bytes, uint16_t count) {
    furi_string_cat_printf(file, "%s:", key);
    for(uint16_t i = 0; i < count; i++) furi_string_cat_printf(file, " %02X", bytes[i]);
    furi_string_cat_printf(file, "\n");
    return true;
}

bool flipper_format_read_uint32(FlipperFormat* file, const char* key, uint32_t* numbers, uint16_t count) {
    return false;
}

bool flipper_format_read_float(FlipperFormat* file, const char* key, float* numbers, uint16_t count) {
    return false;
}

bool flipper_format_read_hex(FlipperFormat* file, const char* key, uint8_t* bytes, uint16_t count) {
    return false;
}

void furi_hal_rtc_get_datetime(DateTime* now) {
}

uint32_t datetime_datetime_to_timestamp(DateTime* time) {
    return furi_hal_rtc_get_timestamp();
}

uint32_t furi_hal_rtc_get_timestamp(void) {
    return 1735689600;
}

// The same as the firmware's (applications/services/locale/locale.c).
float locale_fahrenheit_to_celsius(float fahrenheit) {
    return (fahrenheit - 32.f) / 1.8f;
}

#define MOST 32

static void* decoders[MOST];
static size_t count;
static SubGhzRadioPreset preset;

// The app starts to listen again after every message.
static void heard(SubGhzProtocolDecoderBase* decoder, void* context) {
    static FlipperFormat file;
    if(subghz_protocol_decoder_base_serialize(decoder, &file, &preset) != SubGhzProtocolStatusOk) abort();
    putchar('"');
    for(const char* c = file.text; *c; c++) {
        if(*c == '\n') {
            printf("\\n");
        } else {
            putchar(*c);
        }
    }
    printf("\"\n");
    for(size_t i = 0; i < count; i++) {
        SubGhzProtocolDecoderBase* other = decoders[i];
        other->protocol->decoder->reset(other);
    }
}

int main(int argc, char** argv) {
    static uint8_t registers[] = {0x02, 0x0D, 0x0B, 0x06, 0x08, 0x32, 0x00, 0x00, 0x00, 0xC0, 0, 0, 0, 0, 0, 0};
    const SubGhzProtocolRegistry* registry =
        argc > 1 && !strcmp(argv[1], "tires") ? &tpms_protocol_registry : &weather_station_protocol_registry;
    preset.name = furi_string_alloc();
    preset.frequency = 433920000;
    preset.data = registers;
    preset.data_size = sizeof(registers);
    count = registry->size;
    if(count > MOST) abort();

    char* line = NULL;
    size_t room = 0;
    while(getline(&line, &room, stdin) > 0) {
        for(size_t i = 0; i < count; i++) {
            decoders[i] = registry->items[i]->decoder->alloc(NULL);
            subghz_protocol_decoder_base_set_decoder_callback(decoders[i], heard, NULL);
            registry->items[i]->decoder->reset(decoders[i]);
        }
        char* at = line;
        furi_string_set(preset.name, strtol(at, &at, 10) ? "Own" : "AM650");
        for(char* end; true; at = end) {
            long pulse = strtol(at, &end, 10);
            if(end == at) break;
            for(size_t i = 0; i < count; i++) {
                registry->items[i]->decoder->feed(decoders[i], pulse > 0, labs(pulse));
            }
        }
        for(size_t i = 0; i < count; i++) registry->items[i]->decoder->free(decoders[i]);
        printf("\n");
    }
}
