// SPDX-License-Identifier: GPL-3.0-only
// The parts of Furi that the libraries call: memory, the log, records, time.
#include <furi.h>
#include <storage/storage.h>

// Momentum's malloc, realloc and free are linked to the ones here (see symbols.txt). They keep the promises of its heap
// that code may lean on by accident: memory starts as zeros, and is wiped when it is let go (memmgr_heap.c, and
// configHEAP_CLEAR_MEMORY_ON_FREE). Nothing is ever used twice, because a request is short.
#define ARENA_SIZE (256u << 20)

typedef struct {
    size_t size;
    size_t is_free;
} Block;

static uint8_t arena[ARENA_SIZE] __attribute__((aligned(16)));
static size_t arena_used;

void* flipper_malloc(size_t size) {
    furi_check(size, "malloc(0)");
    size_t needed = sizeof(Block) + ((size + 7) & ~(size_t)7);
    furi_check(size < ARENA_SIZE && needed <= ARENA_SIZE - arena_used, "out of memory");
    Block* block = (Block*)&arena[arena_used];
    arena_used += needed;
    block->size = size;
    return block + 1;
}

void flipper_free(void* pointer) {
    if(!pointer) return;
    Block* block = (Block*)pointer - 1;
    furi_check(
        (uint8_t*)pointer > arena && (uint8_t*)pointer < arena + ARENA_SIZE, "free of a stranger");
    furi_check(!block->is_free, "free, twice");
    block->is_free = true;
    memset(pointer, 0, block->size);
}

void* flipper_calloc(size_t count, size_t size) {
    return flipper_malloc(count * size);
}

// Momentum copies the new size from the old block, and so reads past its end when it grows. What it finds there is not
// the same twice. Here it is zeros.
void* flipper_realloc(void* pointer, size_t size) {
    if(!size) {
        flipper_free(pointer);
        return NULL;
    }
    void* bigger = flipper_malloc(size);
    if(pointer) {
        memcpy(bigger, pointer, MIN(((Block*)pointer - 1)->size, size));
        flipper_free(pointer);
    }
    return bigger;
}

char* flipper_strdup(const char* text) {
    size_t size = strlen(text) + 1;
    return memcpy(flipper_malloc(size), text, size);
}

// Momentum's printf writes to the shell of whoever runs the command. There is nobody here.
size_t furi_thread_stdout_write(const char* data, size_t size) {
    UNUSED(data);
    return size;
}

int32_t furi_thread_stdout_flush(void) {
    return 0;
}

void furi_log_print_format(FuriLogLevel level, const char* tag, const char* format, ...) {
    UNUSED(level);
    UNUSED(tag);
    UNUSED(format);
}

FuriLogLevel furi_log_get_level(void) {
    return FuriLogLevelNone;
}

void* oracle_bluetooth(void);

void furi_log_print_raw_format(FuriLogLevel level, const char* format, ...) {
    UNUSED(level);
    UNUSED(format);
}

void* furi_record_open(const char* name) {
    if(strcmp(name, "bt") == 0) return oracle_bluetooth();
    // Nobody looks into the other ones.
    bool is_known = strcmp(name, RECORD_STORAGE) == 0 || strcmp(name, "power") == 0 || strcmp(name, "rpc") == 0;
    furi_check(is_known, "a record that the oracle does not have");
    return (void*)name;
}

void furi_record_close(const char* name) {
    UNUSED(name);
}
