// SPDX-License-Identifier: GPL-3.0-only

// What the Authenticator wants from the firmware, for all of its headers.

#pragma once

#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

typedef struct FuriString FuriString;

#define FURI_HAL_CRYPTO_ENCLAVE_USER_KEY_SLOT_START 12
#define FURI_HAL_CRYPTO_ENCLAVE_USER_KEY_SLOT_END 100
#define FURI_LOG_I(...)
#define furi_check(yes, ...) \
    do {                     \
        if(!(yes)) abort();  \
    } while(0)

extern const uint8_t device_id[8];
#define UID64_BASE device_id
#define furi_hal_version_uid_size() 8

void furi_hal_random_fill_buf(uint8_t* into, uint32_t count);
bool furi_hal_crypto_enclave_load_key(uint8_t slot, const uint8_t* iv);
bool furi_hal_crypto_enclave_unload_key(uint8_t slot);
bool furi_hal_crypto_encrypt(const uint8_t* in, uint8_t* out, size_t count);
bool furi_hal_crypto_decrypt(const uint8_t* in, uint8_t* out, size_t count);
