// SPDX-License-Identifier: GPL-3.0-only

// SPI Mem Manager of Momentum, whole but for its screens, with a chip that is made up here. Everything that goes over the
// bus is written down.
//
//     flash table                     every chip of the table
//     flash ACT NAME COUNT BUSY MORE  one job of its worker, with a file of COUNT bytes
//
// ACT is detect, read, verify, erase or write. The chip is busy for BUSY questions after it was told to do something.
// MORE is nothing, `other` (the file has another byte in it), or `gone N`: nobody is there after N
// exchanges.
//
// In a line `step`, what was sent is before the `>`, and what came back after it. `file 256` is so many bytes of the
// file from the address on, and `chip 256` so many of the chip.

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define UNUSED(x) (void)(x)
#define ARRAY_DEF(name, type, oplist) \
    typedef struct {                  \
        type items[64];               \
        size_t count;                 \
    } name##_t[1];
#define found_chips_reset(chips) ((chips)->count = 0)
#define found_chips_push_back(chips, chip) ((chips)->items[(chips)->count++] = (chip))
#define found_chips_size(chips) ((chips)->count)

#define SPI_MEM_SPI_TIMEOUT 1000
#define SPI_MEM_MAX_BLOCK_SIZE 256
#define SPI_MEM_FILE_BUFFER_SIZE 4096

typedef void FuriThread, FuriString, SPIMemApp;
typedef struct Handle Handle;
static struct Handle {
    int nothing;
} furi_hal_spi_bus_handle_external;

static void furi_hal_spi_acquire(Handle* handle);
static void furi_hal_spi_release(Handle* handle);
static bool furi_hal_spi_bus_tx(Handle* handle, const uint8_t* bytes, size_t count, uint32_t timeout);
static bool furi_hal_spi_bus_rx(Handle* handle, uint8_t* bytes, size_t count, uint32_t timeout);
static void furi_delay_tick(uint32_t ticks) {
    UNUSED(ticks);
}

// Written by record.py: the sources of the app, one after the other, without their includes.
#include "app.h"

enum { ROOM = 1 << 20 };
static uint8_t chip_bytes[ROOM], file_bytes[ROOM], dump[ROOM];
static size_t file_size, file_at, dump_size;

static struct {
    const SPIMemChip* chip;
    int busy_for, busy, gone_after;
    bool is_allowed;
    uint8_t sent[8 + 4096];
    size_t sent_count;
    int silent;
} wire;

static uint8_t content(size_t at) {
    return (uint8_t)(at * 31 + (at >> 8) * 7 + 5);
}

static void furi_hal_spi_acquire(Handle* handle) {
    UNUSED(handle);
    wire.sent_count = 0;
    if(wire.gone_after > 0 && --wire.gone_after == 0) wire.silent = 1 << 30;
    printf("step: ");
}

static bool furi_hal_spi_bus_tx(Handle* handle, const uint8_t* bytes, size_t count, uint32_t timeout) {
    UNUSED(handle);
    UNUSED(timeout);
    memcpy(wire.sent + wire.sent_count, bytes, count);
    wire.sent_count += count;
    return true;
}

static void print_sent(void) {
    size_t count = wire.sent_count;
    size_t head = count > 4 ? 4 : count;
    for(size_t i = 0; i < head; i++) printf("%02X", wire.sent[i]);
    if(count > 4) {
        size_t at = wire.sent[1] << 16 | wire.sent[2] << 8 | wire.sent[3];
        if(memcmp(wire.sent + 4, file_bytes + at, count - 4) != 0) abort();
        printf(" file %zu", count - 4);
    }
}

static bool furi_hal_spi_bus_rx(Handle* handle, uint8_t* bytes, size_t count, uint32_t timeout) {
    UNUSED(handle);
    UNUSED(timeout);
    print_sent();
    uint8_t command = wire.sent[0];
    wire.sent_count = 0;
    memset(bytes, 0xFF, count);
    if(wire.silent) {
        // First ones, then zeros: a wire that hangs in the air is either.
        if(command == 0x9F && wire.silent-- % 2 == 0) memset(bytes, 0, count);
    } else if(command == 0x9F) {
        uint8_t id[] = {wire.chip->vendor_id, wire.chip->type_id, wire.chip->capacity_id};
        memcpy(bytes, id, 3);
    } else if(command == 0x05) {
        bytes[0] = (wire.busy > 0) | wire.is_allowed << 1;
        if(wire.busy > 0 && --wire.busy == 0) wire.is_allowed = false;
    } else if(command == 0x03) {
        size_t at = wire.sent[1] << 16 | wire.sent[2] << 8 | wire.sent[3];
        memcpy(bytes, chip_bytes + at, count);
        printf(" > chip %zu\n", count);
        return true;
    }
    printf(" > ");
    for(size_t i = 0; i < count; i++) printf("%02X", bytes[i]);
    printf("\n");
    return true;
}

static void furi_hal_spi_release(Handle* handle) {
    UNUSED(handle);
    if(wire.sent_count == 0) return;
    print_sent();
    printf("\n");
    if(wire.silent) return;
    uint8_t command = wire.sent[0];
    if(command == 0x06) wire.is_allowed = true;
    if(command == 0x04) wire.is_allowed = false;
    if((command == 0x02 || command == 0xC7) && wire.is_allowed) {
        wire.busy = wire.busy_for;
        if(!wire.busy) wire.is_allowed = false;
    }
}

bool spi_mem_worker_check_for_stop(SPIMemWorker* worker) {
    UNUSED(worker);
    return false;
}
size_t spi_mem_file_get_size(void* app) {
    UNUSED(app);
    return file_size;
}
bool spi_mem_file_create_open(void* app) {
    UNUSED(app);
    return true;
}
bool spi_mem_file_open(void* app) {
    UNUSED(app);
    return true;
}
void spi_mem_file_close(void* app) {
    UNUSED(app);
}
bool spi_mem_file_write_block(void* app, uint8_t* bytes, size_t size) {
    UNUSED(app);
    memcpy(dump + dump_size, bytes, size);
    dump_size += size;
    return true;
}
bool spi_mem_file_read_block(void* app, uint8_t* bytes, size_t size) {
    UNUSED(app);
    memcpy(bytes, file_bytes + file_at, size);
    file_at += size;
    return true;
}

static SPIMemCustomEventWorker end;
static void hear(void* context, SPIMemCustomEventWorker event) {
    UNUSED(context);
    end = event;
}

static const char* mode(const SPIMemChip* chip) {
    switch(chip->write_mode) {
    case SPIMemChipWriteModePage:
        return "pages";
    case SPIMemChipWriteModeAAIByte:
        return "bytes";
    case SPIMemChipWriteModeAAIWord:
        return "words";
    default:
        abort();
    }
}

static void print_chip(const char* key, const SPIMemChip* chip) {
    printf(
        "%s: %02X%02X%02X %s %zu %zu %s, %s\n",
        key,
        chip->vendor_id,
        chip->type_id,
        chip->capacity_id,
        mode(chip),
        chip->size,
        chip->page_size,
        chip->model_name,
        spi_mem_chip_get_vendor_name(chip));
}

int main(int count, char** words) {
    if(count == 2 && strcmp(words[1], "table") == 0) {
        for(const SPIMemChip* chip = SPIMemChips; chip->model_name; chip++) print_chip("chip", chip);
        return 0;
    }
    const char* act = words[1];
    for(wire.chip = SPIMemChips; strcmp(wire.chip->model_name, words[2]) != 0;) wire.chip++;
    file_size = atoi(words[3]);
    wire.busy_for = atoi(words[4]);
    for(size_t at = 0; at < ROOM; at++) file_bytes[at] = chip_bytes[at] = content(at);
    if(count > 5 && strcmp(words[5], "other") == 0) chip_bytes[file_size - 10] ^= 1;
    if(count > 6) wire.gone_after = atoi(words[6]);

    SPIMemChip chip = *wire.chip;
    found_chips_t found = {0};
    SPIMemWorker worker = {.chip_info = &chip, .found_chips = &found, .callback = hear};
    SPIMemWorkerMode which = SPIMemWorkerModeRead;
    if(strcmp(act, "detect") == 0) {
        which = SPIMemWorkerModeChipDetect;
        wire.silent = 3;
    }
    if(strcmp(act, "verify") == 0) which = SPIMemWorkerModeVerify;
    if(strcmp(act, "erase") == 0) which = SPIMemWorkerModeErase;
    if(strcmp(act, "write") == 0) which = SPIMemWorkerModeWrite;
    spi_mem_worker_modes[which].process(&worker);
    for(size_t i = 0; which == SPIMemWorkerModeChipDetect && i < found->count; i++) print_chip("found", found->items[i]);
    printf("end: %s\n", end == SPIMemCustomEventWorkerChipFail ? "chip" : end == SPIMemCustomEventWorkerVerifyFail ? "other" : "done");
    if(which == SPIMemWorkerModeRead && end == SPIMemCustomEventWorkerDone) {
        if(dump_size != chip.size || memcmp(dump, chip_bytes, dump_size) != 0) abort();
    }
    return 0;
}
