// SPDX-License-Identifier: GPL-3.0-only
#include "hidapi.h"

int hid_init(void) {
    return 0;
}

int hid_exit(void) {
    return 0;
}

hid_device* hid_open_path(const char* path) {
    (void)path;
    return NULL;
}

void hid_close(hid_device* device) {
    (void)device;
}

int hid_write(hid_device* device, const unsigned char* data, size_t length) {
    (void)device;
    (void)data;
    (void)length;
    return -1;
}

int hid_read_timeout(hid_device* device, unsigned char* data, size_t length, int milliseconds) {
    (void)device;
    (void)data;
    (void)length;
    (void)milliseconds;
    return -1;
}
