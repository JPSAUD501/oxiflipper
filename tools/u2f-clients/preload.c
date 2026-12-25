// SPDX-License-Identifier: GPL-3.0-only
// Loaded into a program that uses libfido2, such as ssh-keygen, so that the only key it finds is ours, on the two pipes that
// OXI_KEY names (`$OXI_KEY-in` and `$OXI_KEY-out`, seen from the key). Everything else of libfido2 stays as it is.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

// From fido.h and fido/types.h of libfido2 1.14, which are not installed where only the library is.
typedef struct fido_dev fido_dev_t;
typedef struct fido_dev_info fido_dev_info_t;
typedef struct {
    void* (*open)(const char*);
    void (*close)(void*);
    int (*read)(void*, unsigned char*, size_t, int);
    int (*write)(void*, const unsigned char*, size_t);
} fido_dev_io_t;

int fido_dev_set_io_functions(fido_dev_t*, const fido_dev_io_t*);
int fido_dev_info_set(
    fido_dev_info_t*,
    size_t,
    const char*,
    const char*,
    const char*,
    const fido_dev_io_t*,
    const void*);

typedef struct {
    int to;
    int from;
} Key;

static void* key_open(const char* path) {
    char name[4096];
    Key* key = calloc(1, sizeof(Key));
    snprintf(name, sizeof(name), "%s-out", path);
    key->from = open(name, O_RDWR);
    snprintf(name, sizeof(name), "%s-in", path);
    key->to = open(name, O_RDWR);
    return key;
}

static void key_close(void* handle) {
    Key* key = handle;
    close(key->to);
    close(key->from);
    free(key);
}

static int key_write(void* handle, const unsigned char* report, size_t size) {
    Key* key = handle;
    uint8_t request[8 + 64] = {4, 0, 0, 0, 64};
    // The first byte is the number of the report, which this device does not have.
    if(size != 65) return -1;
    memcpy(request + 8, report + 1, 64);
    return write(key->to, request, sizeof(request)) == sizeof(request) ? (int)size : -1;
}

static int key_read(void* handle, unsigned char* report, size_t size, int milliseconds) {
    Key* key = handle;
    if(size != 64) return -1;
    for(int waited = 0; milliseconds < 0 || waited <= milliseconds; waited++) {
        const uint8_t request[8] = {5};
        uint8_t head[8];
        if(write(key->to, request, sizeof(request)) != sizeof(request)) return -1;
        if(read(key->from, head, sizeof(head)) != sizeof(head)) return -1;
        if(head[4] == 64) return read(key->from, report, 64) == 64 ? 64 : -1;
        nanosleep(&(struct timespec){.tv_nsec = 1000000}, NULL);
    }
    return -1;
}

static const fido_dev_io_t io = {key_open, key_close, key_read, key_write};

int fido_dev_info_manifest(fido_dev_info_t* list, size_t room, size_t* found) {
    *found = room ? 1 : 0;
    return room ? fido_dev_info_set(list, 0, getenv("OXI_KEY"), "Oxiflipper", "Test", &io, NULL) : 0;
}

int fido_dev_open(fido_dev_t* device, const char* path) {
    int (*next)(fido_dev_t*, const char*) = dlsym(RTLD_NEXT, "fido_dev_open");
    int error = fido_dev_set_io_functions(device, &io);
    return error ? error : next(device, path);
}
