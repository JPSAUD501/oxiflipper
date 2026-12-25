// SPDX-License-Identifier: GPL-3.0-only

// Espressif's esp-serial-flasher, as it is in Momentum's ESP Flasher, talking to a board that is made up here. The board
// has the registers that the flasher looks at, a flash in memory, and answers as the ROM does.

#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "esp_loader.h"
#include "esp_loader_io.h"
#include "esp_targets.h"
#include "md5_hash.h"

typedef struct {
    const char *name;
    uint32_t magic;
    int id;
    int status;
    uint32_t spi, usr, usr2, w0;
    uint32_t fuses, first_at, second_at, first, second;
    uint32_t address_at;
    uint8_t flash;
} board_t;

static const board_t boards[] = {
    {"ESP8266", 0xfff0c101, -1, 2, 0x60000200, 0x1c, 0x24, 0x40, 0, 0, 0, 0, 0, 0, 0x16},
    // Its flash is on pins of its own: 6, 17, 8, 11 and 16, and then on 33 and 32.
    {"ESP32", 0x00f01d83, -1, 4, 0x3ff42000, 0x1c, 0x24, 0x80, 0x3ff5a000, 20, 12, 0x5a226, 0x100, 4, 0x16},
    {"ESP32", 0x00f01d83, -1, 4, 0x3ff42000, 0x1c, 0x24, 0x80, 0x3ff5a000, 20, 12, 0x5a3df, 0x1e0, 4, 0x17},
    {"ESP32-S2", 0x000007c6, 2, 2, 0x3f402000, 0x18, 0x20, 0x58, 0x3f41a000, 72, 76, 0x2412, 0, 0x44, 0x16},
    {"ESP32-C3", 0x1b31506f, 5, 4, 0x60002000, 0x18, 0x20, 0x58, 0x60008800, 72, 76, 0x12342412, 0x56789, 0x44, 0x16},
    {"ESP32-S3", 0x00000009, 9, 4, 0x60002000, 0x18, 0x20, 0x58, 0x60007000, 72, 76, 0x2412, 0, 0x44, 0x37},
    {"ESP32-C2", 0x6f51306f, 12, 4, 0x60002000, 0x18, 0x20, 0x58, 0x60008800, 0, 0, 0, 0, 0x40, 0x15},
    {"ESP32-C5", 0x1101406f, 23, 4, 0x60003000, 0x18, 0x20, 0x58, 0x600b4800, 0, 0, 0, 0, 0x44, 0x16},
    {"ESP32-H2", 0xd7b73e80, 16, 4, 0x60003000, 0x18, 0x20, 0x58, 0x600b0800, 0, 0, 0, 0, 0x44, 0x16},
    {"ESP32-C6", 0x2ce0806f, 13, 4, 0x60003000, 0x18, 0x20, 0x58, 0x600b0800, 0, 0, 0, 0, 0x44, 0x17},
    {"ESP32-P4", 0, 18, 4, 0x5008d000, 0x18, 0x20, 0x58, 0x5012d000, 72, 76, 0x2412, 0, 0x44, 0x18},
};
#define BOARDS (sizeof(boards) / sizeof(boards[0]))

static const board_t *board;
static int knows_security;
static int silent; // How many commands are not heard yet.

static uint32_t usr, usr2;
static uint8_t flash[128 * 1024];
static uint32_t flash_at, block_size;

static uint8_t sent[4096], heard[4096];
static size_t sent_count, ends, heard_count, heard_at;
static uint32_t timer;

static uint32_t word(const uint8_t *at) {
    return at[0] | at[1] << 8 | at[2] << 16 | (uint32_t)at[3] << 24;
}

static void hex(const char *key, const uint8_t *bytes, size_t count) {
    printf("%s: ", key);
    for (size_t at = 0; at < count; at++) printf("%02X", bytes[at]);
    printf("\n");
}

static void put(uint8_t byte) {
    heard[heard_count++] = byte;
}

static void put_escaped(uint8_t byte) {
    if (byte == 0xc0) put(0xdb), put(0xdc);
    else if (byte == 0xdb) put(0xdb), put(0xdd);
    else put(byte);
}

static void answer(uint8_t command, uint32_t value, const uint8_t *data, size_t length, int error) {
    size_t size = length + board->status;
    uint8_t head[8] = {1, command, size, size >> 8, value, value >> 8, value >> 16, value >> 24};
    put(0xc0);
    for (size_t at = 0; at < 8; at++) put_escaped(head[at]);
    for (size_t at = 0; at < length; at++) put_escaped(data[at]);
    put(error != 0);
    put(error);
    for (int at = 2; at < board->status; at++) put(0);
    put(0xc0);
}

static uint32_t read_register(uint32_t address) {
    if (address == 0x40001000) return board->magic;
    if (address == 0x500d0000) return board->id == 18 ? 0x02207202 : 0;
    if (address == board->spi) return 0;
    if (address == board->spi + board->usr) return usr;
    if (address == board->spi + board->usr2) return usr2;
    if (address == board->spi + board->w0) return (uint32_t)board->flash << 16 | 0x40ef;
    if (address == board->fuses + board->first_at) return board->first;
    if (address == board->fuses + board->second_at) return board->second;
    if (address == board->fuses + board->address_at) return 0xc0dba5f0;
    if (address == board->fuses + board->address_at + 4) return 0x7b002412;
    return 0;
}

static void obey(const uint8_t *packet, size_t length) {
    const uint8_t command = packet[1];
    const uint8_t *body = packet + 8;
    if (silent > 0) {
        silent--;
        return;
    }
    heard_count = heard_at = 0;
    switch (command) {
    case 0x08:
        // What the board prints when it starts, and then the eight answers.
        for (const char *text = "\r\nwaiting for download\r\n"; *text; text++) put(*text);
        for (int at = 0; at < 8; at++) answer(command, 0x20120707, NULL, 0, 0);
        break;
    case 0x14: {
        uint8_t data[20] = {0x45, 0x01, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, board->id, 0, 0, 0, 3};
        if (knows_security) answer(command, 0, data, board->id == 2 ? 12 : 20, 0);
        else answer(command, 0, NULL, 0, 5);
        break;
    }
    case 0x0a:
        answer(command, read_register(word(body)), NULL, 0, 0);
        break;
    case 0x09:
        if (word(body) == board->spi + board->usr) usr = word(body + 4);
        if (word(body) == board->spi + board->usr2) usr2 = word(body + 4);
        answer(command, 0, NULL, 0, 0);
        break;
    case 0x02:
        flash_at = word(body + 12);
        block_size = word(body + 8);
        if (word(body)) memset(flash + flash_at, 0xff, (word(body) + 4095) / 4096 * 4096);
        answer(command, 0, NULL, 0, 0);
        break;
    case 0x03:
        memcpy(flash + flash_at + word(body + 4) * block_size, body + 16, word(body));
        answer(command, 0, NULL, 0, 0);
        break;
    case 0x0e:
        answer(command, 0, flash + word(body), 64, 0);
        break;
    case 0x13: {
        struct MD5Context context;
        uint8_t digest[16], text[33];
        MD5Init(&context);
        MD5Update(&context, flash + word(body), word(body + 4));
        MD5Final(digest, &context);
        for (int at = 0; at < 16; at++) sprintf((char *)text + at * 2, "%02x", digest[at]);
        answer(command, 0, text, 32, 0);
        break;
    }
    default:
        answer(command, 0, NULL, 0, 0);
    }
    hex("hear", heard, heard_count);
}

esp_loader_error_t loader_port_write(const uint8_t *data, uint16_t size, uint32_t timeout) {
    for (uint16_t at = 0; at < size; at++) {
        sent[sent_count++] = data[at];
        if (data[at] != 0xc0 || ++ends % 2) continue;
        hex("send", sent, sent_count);
        uint8_t packet[2048];
        size_t length = 0;
        for (size_t from = 1; from < sent_count - 1; from++) {
            uint8_t byte = sent[from];
            if (byte == 0xdb) byte = sent[++from] == 0xdc ? 0xc0 : 0xdb;
            packet[length++] = byte;
        }
        sent_count = 0;
        heard_count = heard_at = 0;
        obey(packet, length);
    }
    return ESP_LOADER_SUCCESS;
}

esp_loader_error_t loader_port_read(uint8_t *data, uint16_t size, uint32_t timeout) {
    if (heard_at + size > heard_count) {
        printf("silence: %u\n", timer);
        return ESP_LOADER_ERROR_TIMEOUT;
    }
    memcpy(data, heard + heard_at, size);
    heard_at += size;
    return ESP_LOADER_SUCCESS;
}

void loader_port_start_timer(uint32_t ms) {
    timer = ms;
    printf("time: %u\n", ms);
}

uint32_t loader_port_remaining_time(void) {
    return timer;
}

void loader_port_delay_ms(uint32_t ms) {
    printf("rest: %u\n", ms);
}

void loader_port_debug_print(const char *text) {
}

void loader_port_enter_bootloader(void) {
}

void loader_port_reset_target(void) {
}

void loader_port_spi_set_cs(uint32_t level) {
}

esp_loader_error_t loader_port_change_transmission_rate(uint32_t speed) {
    return ESP_LOADER_SUCCESS;
}

static void start(const char *name, const board_t *with, int security) {
    printf("\n[%s %s]\nchip: %s\n", with->name, name, with->name);
    board = with;
    knows_security = security;
    silent = 0;
    usr = 0x80000040;
    usr2 = 0x7000001b;
    memset(flash, 0xff, sizeof(flash));
}

static void done(esp_loader_error_t error) {
    printf("done: %d\n", error);
}

static void connect_to(void) {
    printf("job: connect\n");
    esp_loader_connect_args_t arguments = ESP_LOADER_CONNECT_DEFAULT();
    done(esp_loader_connect(&arguments));
}

// The bytes of a file: some that have to be escaped, and no pattern that repeats with the block.
static uint8_t byte_of(uint32_t at) {
    return at % 5 == 0 ? 0xc0 : at % 7 == 0 ? 0xdb : at * 31 + (at >> 8);
}

static void write_file(uint32_t address, uint32_t length) {
    printf("job: write %u %u\n", address, length);
    static uint8_t payload[1024];
    esp_loader_error_t error = esp_loader_flash_start(address, length, sizeof(payload));
    for (uint32_t at = 0; at < length && !error; at += sizeof(payload)) {
        const uint32_t part = length - at < sizeof(payload) ? length - at : sizeof(payload);
        for (uint32_t byte = 0; byte < part; byte++) payload[byte] = byte_of(at + byte);
        error = esp_loader_flash_write(payload, part);
    }
    if (!error && board != &boards[0]) error = esp_loader_flash_verify();
    done(error);
}

int main(void) {
    for (size_t at = 0; at < BOARDS; at++) {
        const board_t *with = &boards[at];
        const int security = with->id >= 0;
        char name[32];
        sprintf(name, "%zu", at);
        start(name, with, security);
        connect_to();
        if (at == 0) {
            write_file(0, 1500);
            write_file(0xe000, 32 * 1024);
        } else {
            uint8_t address[6];
            printf("job: address\n");
            esp_loader_error_t error = esp_loader_read_mac(address);
            hex("address", address, 6);
            done(error);
            write_file(0x1000, at == 1 ? 1500 : 12);
            printf("job: speed 921600\n");
            done(esp_loader_change_transmission_rate(921600));
        }
        if (at == 1) {
            uint8_t bytes[150];
            printf("job: read 4196 150\n");
            esp_loader_error_t error = esp_loader_flash_read(bytes, 4196, sizeof(bytes));
            hex("bytes", bytes, sizeof(bytes));
            done(error);
        }
        printf("job: end\n");
        done(esp_loader_flash_finish(true));
    }

    // The same chips, by the older way.
    for (size_t at = 3; at < BOARDS; at++) {
        start("by its magic", &boards[at], 0);
        connect_to();
    }

    start("late", &boards[1], 0);
    silent = 2;
    connect_to();

    start("not there", &boards[1], 0);
    silent = 100;
    connect_to();

    board_t other = boards[1];
    other.magic = 0x12345678;
    start("unknown", &other, 0);
    connect_to();

    // A flash whose number says nothing, and one that is too small.
    other = boards[1];
    other.flash = 0x44;
    start("flash without a size", &other, 0);
    connect_to();
    write_file(0x10000, 4);
    write_file(0x1ffffc, 8);
    return 0;
}
