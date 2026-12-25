// SPDX-License-Identifier: GPL-3.0-only
// Google's tests reach our key by its pipes, so these only have to be there. See stubs.c.
#pragma once
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct hid_device hid_device;

int hid_init(void);
int hid_exit(void);
hid_device* hid_open_path(const char* path);
void hid_close(hid_device* device);
int hid_write(hid_device* device, const unsigned char* data, size_t length);
int hid_read_timeout(hid_device* device, unsigned char* data, size_t length, int milliseconds);

#ifdef __cplusplus
}
#endif
