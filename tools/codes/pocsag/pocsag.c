// SPDX-License-Identifier: GPL-3.0-only

// Asks the decoder of Momentum's POCSAG Pager what it hears. app.c has its source, without the includes, and what it wants
// from the firmware is here. Each line that comes in is a signal: how long it was high, or low with a minus, in
// microseconds. Each line that goes out has what was heard: the address, the function, the speed, the text and the file,
// the last two in hex.

#include <inttypes.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define FURI_LOG_E(...)
#define UNUSED(x) (void)(x)
#define furi_assert(x)
#define DURATION_DIFF(x, y) (((x) < (y)) ? ((y) - (x)) : ((x) - (y)))
// Memory of the Flipper is zero when it is given, and the decoder counts on that.
#define malloc(size) calloc(1, size)

typedef struct {
    char text[1 << 16];
    size_t length;
} FuriString;

static FuriString* furi_string_alloc(void) {
    return malloc(sizeof(FuriString));
}

static void furi_string_free(FuriString* string) {
    free(string);
}

static void furi_string_reset(FuriString* string) {
    string->length = 0;
    string->text[0] = 0;
}

static void furi_string_cat_str(FuriString* string, const char* text) {
    string->length += sprintf(string->text + string->length, "%s", text);
}

static void furi_string_cat(FuriString* string, const FuriString* other) {
    furi_string_cat_str(string, other->text);
}

static void furi_string_push_back(FuriString* string, char letter) {
    string->text[string->length++] = letter;
    string->text[string->length] = 0;
}

static void furi_string_cat_printf(FuriString* string, const char* format, ...) {
    va_list values;
    va_start(values, format);
    string->length += vsprintf(string->text + string->length, format, values);
    va_end(values);
}

#define furi_string_printf(string, ...) (furi_string_reset(string), furi_string_cat_printf(string, __VA_ARGS__))

static const char* furi_string_get_cstr(const FuriString* string) {
    return string->text;
}

static size_t furi_string_size(const FuriString* string) {
    return string->length;
}

static char furi_string_get_char(const FuriString* string, size_t at) {
    return string->text[at];
}

static void furi_string_set_strn(FuriString* string, const char* text, size_t length) {
    furi_string_reset(string);
    while(length--) furi_string_push_back(string, *text++);
}

static const char* text_of_string(const FuriString* string) {
    return string->text;
}

static const char* text_of_text(const char* text) {
    return text;
}

#define furi_string_set(string, other)                                                           \
    (furi_string_reset(string),                                                                  \
     furi_string_cat_str(                                                                        \
         string, _Generic((other), FuriString *: text_of_string, default: text_of_text)(other)))

static FuriString* furi_string_alloc_set(const FuriString* other) {
    FuriString* string = furi_string_alloc();
    furi_string_cat(string, other);
    return string;
}

// The text format of the files, as crates/golden/recorded/format has it.
typedef FuriString FlipperFormat;

static FlipperFormat* flipper_format_get_raw_stream(FlipperFormat* file) {
    return file;
}

static void stream_clean(FlipperFormat* file) {
    furi_string_reset(file);
}

static bool flipper_format_write_string_cstr(FlipperFormat* file, const char* key, const char* text) {
    furi_string_cat_printf(file, "%s: %s\n", key, text);
    return true;
}

static bool flipper_format_write_string(FlipperFormat* file, const char* key, FuriString* text) {
    return flipper_format_write_string_cstr(file, key, text->text);
}

static bool flipper_format_write_uint32(FlipperFormat* file, const char* key, const uint32_t* number, uint16_t count) {
    furi_string_cat_printf(file, "%s: %" PRIu32 "\n", key, *number);
    return count == 1;
}

static bool flipper_format_write_header_cstr(FlipperFormat* file, const char* type, uint32_t version) {
    flipper_format_write_string_cstr(file, "Filetype", type);
    return flipper_format_write_uint32(file, "Version", &version, 1);
}

static bool flipper_format_write_hex(FlipperFormat* file, const char* key, const uint8_t* bytes, uint16_t count) {
    furi_string_cat_printf(file, "%s:", key);
    while(count--) furi_string_cat_printf(file, " %02X", *bytes++);
    furi_string_cat_str(file, "\n");
    return true;
}

// Only what listens is asked, so nothing is read here.
static bool flipper_format_rewind(FlipperFormat* file) {
    UNUSED(file);
    abort();
}

static bool flipper_format_read_string(FlipperFormat* file, const char* key, FuriString* text) {
    UNUSED(key), UNUSED(text);
    return flipper_format_rewind(file);
}

static bool flipper_format_read_uint32(FlipperFormat* file, const char* key, uint32_t* number, uint16_t count) {
    UNUSED(key), UNUSED(number), UNUSED(count);
    return flipper_format_rewind(file);
}

static bool flipper_format_read_hex(FlipperFormat* file, const char* key, uint8_t* bytes, uint16_t count) {
    UNUSED(key), UNUSED(bytes), UNUSED(count);
    return flipper_format_rewind(file);
}

typedef struct SubGhzEnvironment SubGhzEnvironment;
typedef enum { SubGhzProtocolStatusOk, SubGhzProtocolStatusError } SubGhzProtocolStatus;
enum { SubGhzProtocolTypeStatic };
enum {
    SubGhzProtocolFlag_FM = 1,
    SubGhzProtocolFlag_Decodable = 2,
    SubGhzProtocolFlag_Save = 4,
    SubGhzProtocolFlag_Load = 8,
};

typedef struct {
    FuriString* name;
    uint32_t frequency;
    uint8_t* data;
    size_t data_size;
} SubGhzRadioPreset;

typedef struct {
    uint16_t te_long, te_short, te_delta;
    uint8_t min_count_bit_for_found;
} SubGhzBlockConst;

typedef struct {
    uint32_t parser_step, te_last;
    uint64_t decode_data;
    uint8_t decode_count_bit;
} SubGhzBlockDecoder;

static void subghz_protocol_blocks_add_bit(SubGhzBlockDecoder* decoder, uint8_t bit) {
    decoder->decode_data = decoder->decode_data << 1 | bit;
    decoder->decode_count_bit++;
}

typedef struct {
    void* (*alloc)(SubGhzEnvironment*);
    void (*free)(void*);
    void (*reset)(void*);
    void (*feed)(void*, bool, uint32_t);
    uint8_t (*get_hash_data)(void*);
    SubGhzProtocolStatus (*serialize)(void*, FlipperFormat*, SubGhzRadioPreset*);
    SubGhzProtocolStatus (*deserialize)(void*, FlipperFormat*);
    void (*get_string)(void*, FuriString*);
} SubGhzProtocolDecoder;

typedef struct {
    void *alloc, *free, *deserialize, *stop, *yield;
} SubGhzProtocolEncoder;

typedef struct {
    const char* name;
    int type, flag;
    const SubGhzProtocolDecoder* decoder;
    const SubGhzProtocolEncoder* encoder;
} SubGhzProtocol;

typedef struct SubGhzProtocolDecoderBase SubGhzProtocolDecoderBase;
struct SubGhzProtocolDecoderBase {
    const SubGhzProtocol* protocol;
    void (*callback)(SubGhzProtocolDecoderBase*, void*);
    void* context;
};

#include "app.c"

static void print_hex(const FuriString* string) {
    for(size_t at = 0; at < string->length; at++) printf("%02x", (uint8_t)string->text[at]);
}

static void heard(SubGhzProtocolDecoderBase* base, void* context) {
    SubGhzProtocolDecoderPocsag* decoder = (SubGhzProtocolDecoderPocsag*)base;
    FlipperFormat* file = furi_string_alloc();
    subghz_protocol_pocsag_decoder.serialize(decoder, file, context);
    printf("%" PRIu32 " %u %" PRIu32 " ", decoder->ric, decoder->func, decoder->version);
    print_hex(decoder->done_msg);
    printf(" ");
    print_hex(file);
    printf(" ");
    furi_string_free(file);
}

int main(int count, char** words) {
    static char line[1 << 20];
    static uint8_t registers[256];
    SubGhzRadioPreset preset = {.name = furi_string_alloc(), .data = registers};
    if(count != 4) return 1;
    preset.frequency = strtoul(words[1], NULL, 10);
    furi_string_cat_str(preset.name, words[2]);
    for(char* pair = words[3]; pair[0]; pair += 2) {
        sscanf(pair, "%2hhx", &registers[preset.data_size++]);
    }
    while(fgets(line, sizeof(line), stdin)) {
        SubGhzProtocolDecoderPocsag* decoder = subghz_protocol_pocsag_decoder.alloc(NULL);
        decoder->base.callback = heard;
        decoder->base.context = &preset;
        for(char* pulse = strtok(line, " \n"); pulse; pulse = strtok(NULL, " \n")) {
            long length = strtol(pulse, NULL, 10);
            subghz_protocol_pocsag_decoder.feed(decoder, length > 0, labs(length));
        }
        subghz_protocol_pocsag_decoder.free(decoder);
        printf("\n");
    }
    return 0;
}
