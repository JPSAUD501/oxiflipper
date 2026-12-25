// SPDX-License-Identifier: GPL-3.0-only

// AVR ISP of Momentum, whole but for its screens and its pins, with a chip that is made up here.
//
//     avr table                      every chip that it can find: signature, start and size of the flash, page, EEPROM,
//                                    fuses, lock bytes, name
//     avr enter CHIP CLOCK NEARLY    takes hold of a chip that is fast enough for CLOCK. Up to NEARLY it answers, and gives
//                                    another signature each time
//     avr detect CHIP FUSES          the same, and then what the chip is. FUSES are four bytes
//     avr read CHIP FUSES            saves a chip as `gate`: the lines of each of the three files
//     avr segments CHIP              reads a flash, and only shows each change of segment and what comes after it
//     avr write CHIP COUNT           writes files with so many bytes to a chip that has something else, as `file` and
//                                    `eeprom_file`, and shows the memories after that, 32 bytes in a line
//     avr fuses CHIP FUSES FUSES     changes the second fuses for the first, and shows what it told the chip
//     avr hex TEXT                   what it says of a text: whether it is good, and the state and data of each line
//     avr serial CHIP COMMAND...     a conversation with a computer: what it said, and what it was told
//
// In a line `step`, `take 400000 low` is that clock with RESET at that level, and the bytes are what was sent and what
// came back.

#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// The memory that the firmware gives out is always zero.
#define malloc(size) calloc(1, size)
// The app moves the bytes of a line over themselves. The firmware copies them one after the other, and that works.
#define memcpy(to, from, size) memmove(to, from, size)

#define UNUSED(x) (void)(x)
#define COUNT_OF(x) (sizeof(x) / sizeof(x[0]))
#define furi_assert(x)
#define furi_check(x)
#define furi_crash(x) abort()
#define FURI_LOG_D(...)
#define FURI_LOG_E(...)
#define FURI_LOG_RAW_E(...)

typedef void FuriThread, Storage;
#define RECORD_STORAGE "storage"
#define furi_record_open(name) NULL
#define furi_record_close(name)
#define furi_thread_alloc_ex(...) NULL
#define furi_thread_free(thread)
#define furi_thread_start(thread)
#define furi_thread_join(thread)
#define furi_thread_get_id(thread) 0
#define furi_thread_flags_set(id, flags)
#define furi_thread_flags_wait(...) 0
#define FuriWaitForever 0
#define furi_hal_pwm_is_running(output) false
#define furi_hal_pwm_start(...)
#define furi_hal_pwm_stop(...)

typedef struct {
    char text[1 << 16];
} FuriString;
#define furi_string_alloc() ((FuriString*)calloc(1, sizeof(FuriString)))
#define furi_string_free(string) free(string)
#define furi_string_reset(string) ((string)->text[0] = 0)
#define furi_string_get_cstr(string) ((const char*)(string)->text)
#define furi_string_size(string) strlen((string)->text)
#define furi_string_printf(string, ...) snprintf((string)->text, sizeof(FuriString), __VA_ARGS__)
#define furi_string_cat_printf(string, ...) \
    snprintf((string)->text + strlen((string)->text), sizeof(FuriString) - strlen((string)->text), __VA_ARGS__)

typedef struct {
    uint8_t bytes[1024];
    size_t from, to;
} FuriStreamBuffer;
#define furi_stream_buffer_alloc(size, trigger) ((FuriStreamBuffer*)calloc(1, sizeof(FuriStreamBuffer)))
#define furi_stream_buffer_free(buffer) free(buffer)
#define furi_stream_buffer_spaces_available(buffer) 320
static size_t furi_stream_buffer_send(FuriStreamBuffer* buffer, const void* bytes, size_t count, uint32_t wait) {
    UNUSED(wait);
    memcpy(buffer->bytes + buffer->to, bytes, count);
    buffer->to += count;
    return count;
}
static size_t furi_stream_buffer_receive(FuriStreamBuffer* buffer, void* bytes, size_t count, uint32_t wait) {
    size_t left = buffer->to - buffer->from;
    if(count > left) count = left;
    // It would wait forever for the rest of a command.
    if(wait && !count) abort();
    memcpy(bytes, buffer->bytes + buffer->from, count);
    buffer->from += count;
    if(buffer->from == buffer->to) buffer->from = buffer->to = 0;
    return count;
}

typedef struct {
    char name[64];
    char text[1 << 20];
    size_t size;
} MadeUpFile;
static MadeUpFile files[4];

static MadeUpFile* file_named(const char* name, bool is_new) {
    for(size_t i = 0; i < COUNT_OF(files); i++) {
        if(strcmp(files[i].name, name) == 0 || (is_new && !files[i].name[0])) {
            strcpy(files[i].name, name);
            if(is_new) files[i].size = 0;
            return &files[i];
        }
    }
    return NULL;
}
static bool next_line(MadeUpFile* file, size_t* at, char* line) {
    size_t length = 0;
    while(*at < file->size) {
        char letter = file->text[(*at)++];
        if(letter == '\r') continue;
        line[length++] = letter;
        if(letter == '\n') break;
    }
    line[length] = 0;
    return length > 0;
}

typedef struct {
    MadeUpFile* file;
    size_t at;
} Stream, FlipperFormat;
enum { FSAM_READ, FSAM_WRITE };
enum { FSOM_OPEN_EXISTING, FSOM_CREATE_ALWAYS };
#define file_stream_alloc(storage) ((Stream*)calloc(1, sizeof(Stream)))
#define stream_free(stream) free(stream)
#define file_stream_close(stream)
#define stream_rewind(stream) ((stream)->at = 0)
#define stream_read_line(stream, string) next_line((stream)->file, &(stream)->at, (string)->text)
static bool file_stream_open(Stream* stream, const char* name, int access, int mode) {
    UNUSED(mode);
    stream->file = file_named(name, access == FSAM_WRITE);
    return stream->file != NULL;
}
static void append(MadeUpFile* file, const char* format, ...) {
    va_list values;
    va_start(values, format);
    file->size += vsprintf(file->text + file->size, format, values);
    va_end(values);
}
#define stream_write_string(stream, string) append((stream)->file, "%s", (string)->text)

#define flipper_format_file_alloc(storage) ((FlipperFormat*)calloc(1, sizeof(FlipperFormat)))
#define flipper_format_free(format) free(format)
#define flipper_format_file_open_always(format, name) (((format)->file = file_named(name, true)) != NULL)
#define flipper_format_file_open_existing(format, name) (((format)->file = file_named(name, false)) != NULL)
#define flipper_format_write_header_cstr(format, kind, version) \
    (append((format)->file, "Filetype: %s\nVersion: %d\n", kind, version), true)
#define flipper_format_write_string_cstr(format, key, value) (append((format)->file, "%s: %s\n", key, value), true)
static bool flipper_format_write_hex(FlipperFormat* format, const char* key, const uint8_t* bytes, size_t count) {
    append(format->file, "%s:", key);
    for(size_t i = 0; i < count; i++) append(format->file, " %02X", bytes[i]);
    append(format->file, "\n");
    return true;
}
static bool flipper_format_read_string(FlipperFormat* format, const char* key, FuriString* value) {
    char line[1024];
    while(next_line(format->file, &format->at, line)) {
        char* colon = strchr(line, ':');
        if(!colon) continue;
        *colon = 0;
        line[strcspn(colon + 1, "\n") + (colon + 1 - line)] = 0;
        if(strcmp(line, key) == 0) {
            strcpy(value->text, colon + 2);
            return true;
        }
    }
    return false;
}
static bool flipper_format_read_hex(FlipperFormat* format, const char* key, uint8_t* bytes, size_t count) {
    FuriString value;
    if(!flipper_format_read_string(format, key, &value)) return false;
    for(size_t i = 0; i < count; i++) bytes[i] = strtoul(value.text + 3 * i, NULL, 16);
    return true;
}
static bool flipper_format_read_header(FlipperFormat* format, FuriString* kind, uint32_t* version) {
    FuriString number;
    if(!flipper_format_read_string(format, "Filetype", kind)) return false;
    if(!flipper_format_read_string(format, "Version", &number)) return false;
    *version = atoi(number.text);
    return true;
}

static int digit_of(char letter) {
    if(letter >= '0' && letter <= '9') return letter - '0';
    letter |= 0x20;
    return letter >= 'a' && letter <= 'f' ? letter - 'a' + 10 : -1;
}
static bool hex_char_to_uint8(char high, char low, uint8_t* value) {
    int a = digit_of(high), b = digit_of(low);
    if(a < 0 || b < 0) return false;
    *value = a << 4 | b;
    return true;
}

static void furi_delay_ms(uint32_t milliseconds);
static uint32_t furi_get_tick(void);

// Written by record.py: the sources of the app, one after the other, without their includes.
#include "app.h"

struct AvrIspSpiSw {
    AvrIspSpiSwSpeed speed;
};

static enum { ShowNothing, ShowAll, ShowSegments, ShowOrders } show;

static struct {
    const AvrIspChipArr* model;
    uint32_t clock, nearly;
    uint8_t flash[1 << 18], eeprom[1 << 13], page[256], fuses[4];
    uint8_t segment, sent[4], heard[4], count, turns;
    bool shows_next;
} chip;

static uint32_t now;
static void furi_delay_ms(uint32_t milliseconds) {
    now += milliseconds;
    if(show == ShowAll) printf("step: wait %u\n", milliseconds);
}
static uint32_t furi_get_tick(void) {
    return now++;
}

static uint32_t hertz(AvrIspSpiSwSpeed speed) {
    switch(speed) {
    case AvrIspSpiSwSpeed1Mhz:
        return 1000000;
    case AvrIspSpiSwSpeed400Khz:
        return 400000;
    case AvrIspSpiSwSpeed250Khz:
        return 250000;
    case AvrIspSpiSwSpeed125Khz:
        return 125000;
    case AvrIspSpiSwSpeed60Khz:
        return 60000;
    case AvrIspSpiSwSpeed40Khz:
        return 40000;
    case AvrIspSpiSwSpeed20Khz:
        return 20000;
    case AvrIspSpiSwSpeed10Khz:
        return 10000;
    case AvrIspSpiSwSpeed5Khz:
        return 5000;
    case AvrIspSpiSwSpeed1Khz:
        return 1000;
    }
    abort();
}

static bool is_taken;
AvrIspSpiSw* avr_isp_spi_sw_init(AvrIspSpiSwSpeed speed) {
    AvrIspSpiSw* pins = calloc(1, sizeof(AvrIspSpiSw));
    pins->speed = speed;
    is_taken = false;
    chip.count = 0;
    if(show == ShowAll) printf("step: take %u ", hertz(speed));
    return pins;
}
void avr_isp_spi_sw_free(AvrIspSpiSw* pins) {
    free(pins);
    if(show == ShowAll) printf("step: release\n");
}
void avr_isp_spi_sw_res_set(AvrIspSpiSw* pins, bool level) {
    UNUSED(pins);
    if(show == ShowAll) printf("%s%s\n", is_taken ? "step: reset " : "", level ? "high" : "low");
    is_taken = true;
}
void avr_isp_spi_sw_sck_set(AvrIspSpiSw* pins, bool level) {
    UNUSED(pins);
    if(level) abort();
}

static uint8_t obey(const uint8_t* sent) {
    uint32_t at = chip.segment << 17 | sent[1] << 9 | sent[2] << 1 | (sent[0] >> 3 & 1);
    uint32_t size = chip.model->pagesize;
    switch(sent[0]) {
    case 0xAC:
        if(sent[1] == 0x80) {
            memset(chip.flash, 0xFF, sizeof(chip.flash));
            memset(chip.eeprom, 0xFF, sizeof(chip.eeprom));
            chip.fuses[3] = 0xFF;
        }
        if(sent[1] == 0xA0) chip.fuses[0] = sent[3];
        if(sent[1] == 0xA8) chip.fuses[1] = sent[3];
        if(sent[1] == 0xA4) chip.fuses[2] = sent[3];
        if(sent[1] == 0xE0) chip.fuses[3] = sent[3];
        return sent[2];
    case 0x30:
        return chip.model->sigs[sent[2] & 3];
    case 0x20:
    case 0x28:
        return chip.flash[at];
    case 0x40:
    case 0x48:
        chip.page[at % size] = sent[3];
        return sent[2];
    case 0x4C:
        for(uint32_t i = 0; i < size; i++) chip.flash[at / size * size + i] &= chip.page[i];
        memset(chip.page, 0xFF, sizeof(chip.page));
        return sent[2];
    case 0x4D:
        chip.segment = sent[2];
        return sent[2];
    case 0xA0:
        return chip.eeprom[sent[1] << 8 | sent[2]];
    case 0xC0:
        chip.eeprom[sent[1] << 8 | sent[2]] = sent[3];
        return sent[2];
    case 0x50:
        return chip.fuses[sent[1] ? 2 : 0];
    case 0x58:
        return chip.fuses[sent[1] ? 1 : 3];
    }
    abort();
}

static bool is_order(const uint8_t* sent) {
    return sent[0] == 0xAC && sent[1] != 0x53;
}

uint8_t avr_isp_spi_sw_txrx(AvrIspSpiSw* pins, uint8_t byte) {
    size_t at = chip.count++;
    chip.sent[at] = byte;
    uint8_t heard = at ? chip.sent[at - 1] : 0;
    bool is_last = at == 3;
    if(is_last) heard = obey(chip.sent);
    if(hertz(pins->speed) > chip.nearly) heard = 0xFF;
    else if(hertz(pins->speed) > chip.clock && is_last) heard += ++chip.turns;
    chip.heard[at] = heard;
    if(!is_last) return heard;
    chip.count = 0;
    bool shows = show == ShowAll || (show == ShowOrders && is_order(chip.sent)) ||
                 (show == ShowSegments && (chip.shows_next || chip.sent[0] == 0x4D));
    chip.shows_next = chip.sent[0] == 0x4D;
    if(shows) {
        printf("step: ");
        for(size_t i = 0; i < 4; i++) printf("%02X", chip.sent[i]);
        printf(" > ");
        for(size_t i = 0; i < 4; i++) printf("%02X", chip.heard[i]);
        printf("\n");
    }
    return heard;
}

static uint8_t content(size_t at) {
    return (uint8_t)(at * 31 + (at >> 8) * 7 + 5);
}

static void take_chip(const char* name) {
    for(size_t i = 0; i < avr_isp_chip_arr_size; i++) {
        if(strcmp(avr_isp_chip_arr[i].name, name) == 0) chip.model = &avr_isp_chip_arr[i];
    }
    for(size_t at = 0; at < sizeof(chip.flash); at++) chip.flash[at] = content(at);
    for(size_t at = 0; at < sizeof(chip.eeprom); at++) chip.eeprom[at] = content(at + 77);
    memset(chip.page, 0xFF, sizeof(chip.page));
    chip.clock = chip.nearly = 1000000;
}
static void set_fuses(const char* text) {
    for(size_t i = 0; i < 4; i++) hex_char_to_uint8(text[2 * i], text[2 * i + 1], &chip.fuses[i]);
}
static void print_bytes(const char* key, const uint8_t* bytes, size_t count) {
    for(size_t at = 0; at < count; at++) {
        if(at % 32 == 0) printf("%s: ", key);
        printf("%02X", bytes[at]);
        if(at % 32 == 31 || at + 1 == count) printf("\n");
    }
}
static void print_file(const char* key, const char* name, const char* line_end) {
    MadeUpFile* file = file_named(name, false);
    if(!file) return;
    file->text[file->size] = 0;
    for(char* line = file->text; *line;) {
        char* end = strstr(line, line_end);
        *end = 0;
        printf("%s: %s\n", key, line);
        *end = line_end[0];
        line = end + strlen(line_end);
    }
}

static void hear_name(void* context, const char* name, bool is_known, uint32_t size) {
    UNUSED(context);
    printf("found: %d %s %u\n", is_known, name, size);
}

int main(int count, char** words) {
    const char* act = words[1];
    if(strcmp(act, "table") == 0) {
        for(const AvrIspChipArr* row = avr_isp_chip_arr; row < avr_isp_chip_arr + avr_isp_chip_arr_size; row++) {
            if(row->avrarch != F_AVR8 || row->sigs[0] != 0x1E) continue;
            printf("chip: %02X%02X%02X ", row->sigs[0], row->sigs[1], row->sigs[2]);
            printf("%d %d %d %d ", row->flashoffset, row->flashsize, row->pagesize, row->eepromsize);
            printf("%d %d %s\n", row->nfuses, row->nlocks, row->name);
        }
        return 0;
    }
    if(strcmp(act, "hex") == 0) {
        append(file_named("text", true), "%s", words[2]);
        FlipperI32HexFile* file = flipper_i32hex_file_open_read("text");
        printf("good: %d\n", flipper_i32hex_file_check(file));
        while(file->stream->at < file->stream->file->size) {
            uint8_t data[288] = {0};
            FlipperI32HexFileRet line = flipper_i32hex_file_i32hex_to_bin_get_data(file, data, sizeof(data));
            printf("line: %d ", line.status);
            for(size_t i = 0; i < line.data_size; i++) printf("%02X", data[i]);
            printf("\n");
        }
        return 0;
    }

    take_chip(words[2]);
    show = ShowAll;
    AvrIspWorkerRW* worker = avr_isp_worker_rw_alloc("");
    avr_isp_worker_rw_set_callback(worker, hear_name, NULL);
    if(strcmp(act, "enter") == 0) {
        chip.clock = atoi(words[3]);
        chip.nearly = atoi(words[4]);
        printf("end: %d\n", avr_isp_auto_set_spi_speed_start_pmode(worker->avr_isp));
    } else if(strcmp(act, "detect") == 0) {
        set_fuses(words[3]);
        avr_isp_worker_rw_detect_chip(worker);
    } else if(strcmp(act, "read") == 0) {
        show = ShowNothing;
        set_fuses(words[3]);
        avr_isp_worker_rw_read_dump(worker, "", "gate");
        print_file("about", "/gate.avr", "\n");
        print_file("flash", "/gate_flash.hex", "\r\n");
        print_file("eeprom", "/gate_eeprom.hex", "\r\n");
    } else if(strcmp(act, "segments") == 0) {
        show = ShowNothing;
        avr_isp_worker_rw_detect_chip(worker);
        avr_isp_auto_set_spi_speed_start_pmode(worker->avr_isp);
        show = ShowSegments;
        avr_isp_worker_rw_get_dump_flash(worker, "flash");
    } else if(strcmp(act, "write") == 0) {
        show = ShowNothing;
        avr_isp_worker_rw_read_dump(worker, "", "gate");
        size_t size = atoi(words[3]);
        uint8_t* bytes = calloc(1, size);
        // Some pages stay empty.
        for(size_t at = 0; at < size; at++) bytes[at] = at / 128 % 4 == 2 ? 0xFF : content(at) ^ 0x55;
        FlipperI32HexFile* file = flipper_i32hex_file_open_write("/gate_flash.hex", 0);
        flipper_i32hex_file_bin_to_i32hex_set_data(file, bytes, size);
        flipper_i32hex_file_bin_to_i32hex_set_end_line(file);
        file = flipper_i32hex_file_open_write("/gate_eeprom.hex", 0);
        flipper_i32hex_file_bin_to_i32hex_set_data(file, bytes, 50);
        flipper_i32hex_file_bin_to_i32hex_set_end_line(file);
        print_file("file", "/gate_flash.hex", "\r\n");
        print_file("eeprom_file", "/gate_eeprom.hex", "\r\n");
        printf("end: %d\n", avr_isp_worker_rw_write_dump(worker, "", "gate"));
        printf("same: %d\n", avr_isp_worker_rw_verification(worker, "", "gate"));
        print_bytes("flash", chip.flash, chip.model->flashsize);
        print_bytes("eeprom", chip.eeprom, chip.model->eepromsize);
    } else if(strcmp(act, "fuses") == 0) {
        show = ShowNothing;
        set_fuses(words[4]);
        avr_isp_worker_rw_read_dump(worker, "", "gate");
        set_fuses(words[3]);
        show = ShowOrders;
        printf("end: %d\n", avr_isp_worker_rw_write_fuse(worker, "", "gate"));
        print_bytes("fuses", chip.fuses, 4);
    } else if(strcmp(act, "serial") == 0) {
        show = ShowNothing;
        AvrIspProg* programmer = avr_isp_prog_init();
        for(int i = 3; i < count; i++) {
            uint8_t bytes[512];
            size_t size = strlen(words[i]) / 2;
            for(size_t at = 0; at < size; at++) hex_char_to_uint8(words[i][2 * at], words[i][2 * at + 1], &bytes[at]);
            avr_isp_prog_rx(programmer, bytes, size);
            while(programmer->stream_rx->to) avr_isp_prog_avrisp(programmer);
            size = avr_isp_prog_tx(programmer, bytes, sizeof(bytes));
            printf("say: %s\nhear: ", words[i]);
            for(size_t at = 0; at < size; at++) printf("%02X", bytes[at]);
            printf("\n");
        }
        print_bytes("flash", chip.flash, 1024);
        print_bytes("eeprom", chip.eeprom, 64);
    } else {
        abort();
    }
    return 0;
}
