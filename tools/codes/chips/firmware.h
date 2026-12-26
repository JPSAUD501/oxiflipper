// SPDX-License-Identifier: GPL-3.0-only

// What the drivers of Momentum's apps ask of the firmware, over a chip that is not there: each program here says what
// the chip answers in bus_tx and bus_rx, which get the address with its lowest bit empty.
#pragma once

#include <ctype.h>
#include <math.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef __cplusplus
extern "C" {
#endif

bool bus_tx(uint8_t address, const uint8_t* data, size_t length);
bool bus_rx(uint8_t address, uint8_t* data, size_t length);

#define UNUSED(value) (void)(value)
#define COUNT_OF(list) (sizeof(list) / sizeof(list[0]))
#define CLAMP(value, most, least) ((value) > (most) ? (most) : (value) < (least) ? (least) : (value))
#define furi_check(...)
#define furi_assert(...)
#define FURI_LOG_E(...)
#define FURI_LOG_W(...)
#define FURI_LOG_I(...)
#define FURI_LOG_D(...)
#define FURI_LOG_T(...)
#ifndef M_PI
#define M_PI 3.14159265358979323846
#endif

typedef struct {
    int nothing;
} FuriHalI2cBusHandle, FuriHalSpiBusHandle, GpioPin;
static const FuriHalI2cBusHandle furi_hal_i2c_handle_external = {0};

static inline void furi_delay_ms(uint32_t time) {
    UNUSED(time);
}
static inline void furi_hal_i2c_acquire(const FuriHalI2cBusHandle* bus) {
    UNUSED(bus);
}
static inline void furi_hal_i2c_release(const FuriHalI2cBusHandle* bus) {
    UNUSED(bus);
}

#define furi_hal_i2c_is_device_ready(bus, address, timeout) bus_tx(address, NULL, 0)
#define furi_hal_i2c_tx(bus, address, data, length, timeout) bus_tx(address, (const uint8_t*)(data), length)
#define furi_hal_i2c_rx(bus, address, data, length, timeout) bus_rx(address, data, length)
#define furi_hal_i2c_tx_ext(bus, address, ten, data, length, begin, end, timeout) bus_tx(address, data, length)
#define furi_hal_i2c_rx_ext(bus, address, ten, data, length, begin, end, timeout) bus_rx(address, data, length)
#define furi_hal_i2c_trx(bus, address, sent, count, data, length, timeout) \
    (bus_tx(address, sent, count) && bus_rx(address, data, length))

static inline bool furi_hal_i2c_read_mem(
    const void* bus, uint8_t address, uint8_t reg, uint8_t* data, size_t length, uint32_t timeout) {
    return bus_tx(address, &reg, 1) && bus_rx(address, data, length);
}
static inline bool furi_hal_i2c_write_mem(
    const void* bus, uint8_t address, uint8_t reg, const uint8_t* data, size_t length, uint32_t timeout) {
    uint8_t all[64] = {reg};
    memcpy(all + 1, data, length);
    return bus_tx(address, all, length + 1);
}
static inline bool furi_hal_i2c_read_reg_8(
    const void* bus, uint8_t address, uint8_t reg, uint8_t* data, uint32_t timeout) {
    return furi_hal_i2c_read_mem(bus, address, reg, data, 1, timeout);
}
static inline bool furi_hal_i2c_write_reg_8(
    const void* bus, uint8_t address, uint8_t reg, uint8_t data, uint32_t timeout) {
    return furi_hal_i2c_write_mem(bus, address, reg, &data, 1, timeout);
}
static inline bool furi_hal_i2c_read_reg_16(
    const void* bus, uint8_t address, uint8_t reg, uint16_t* data, uint32_t timeout) {
    uint8_t bytes[2];
    if(!furi_hal_i2c_read_mem(bus, address, reg, bytes, 2, timeout)) return false;
    *data = bytes[0] << 8 | bytes[1];
    return true;
}
static inline bool furi_hal_i2c_write_reg_16(
    const void* bus, uint8_t address, uint8_t reg, uint16_t data, uint32_t timeout) {
    uint8_t bytes[2] = {(uint8_t)(data >> 8), (uint8_t)data};
    return furi_hal_i2c_write_mem(bus, address, reg, bytes, 2, timeout);
}

static inline uint32_t furi_get_tick(void) {
    static uint32_t now;
    return ++now;
}
#define furi_hal_rtc_get_timestamp() 0

typedef struct {
    char text[2048];
} FuriString;
static inline FuriString* furi_string_alloc(void) {
    return (FuriString*)calloc(1, sizeof(FuriString));
}
static inline void furi_string_free(FuriString* string) {
    free(string);
}
static inline const char* furi_string_get_cstr(const FuriString* string) {
    return string->text;
}
static inline size_t furi_string_size(const FuriString* string) {
    return strlen(string->text);
}
static inline int furi_string_cat_printf(FuriString* string, const char* format, ...) {
    va_list values;
    va_start(values, format);
    size_t length = strlen(string->text);
    int result = vsnprintf(string->text + length, sizeof(string->text) - length, format, values);
    va_end(values);
    return result;
}

// Text as crates/golden has it.
static inline void quote(const char* key, const char* text) {
    printf("%s: \"", key);
    for(; *text; text++) {
        if(*text == '\n')
            printf("\\n");
        else if(*text == '\r')
            printf("\\r");
        else if(*text == '\t')
            printf("\\t");
        else
            putchar(*text);
    }
    printf("\"\n");
}

static inline void hex(const char* key, const uint8_t* bytes, size_t length) {
    printf("%s: ", key);
    for(size_t at = 0; at < length; at++) printf("%02x", bytes[at]);
    printf("\n");
}

#ifdef __cplusplus
}
#endif
