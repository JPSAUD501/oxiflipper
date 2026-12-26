// SPDX-License-Identifier: GPL-3.0-only

// As much of the firmware's interface as the decoders of Weather Station and TPMS Reader ask for, so that they run on a
// computer as they are. sensors.c is behind it.

#pragma once

#include <math.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// The memory that the firmware gives out is always zero.
#define malloc(size) calloc(1, size)

#define UNUSED(x) (void)(x)
#define COUNT_OF(x) (sizeof(x) / sizeof(x[0]))
#define EXT_PATH(path) "/ext/" path
#define FURI_LOG_D(...)
#define FURI_LOG_E(...)
#define FURI_LOG_I(...)
#define furi_assert(...)
#define furi_check(x, ...) \
    do {                   \
        if(!(x)) abort();  \
    } while(0)
#define furi_crash(...) abort()

typedef struct {
    char text[4096];
} FuriString, FlipperFormat, Stream;

FuriString* furi_string_alloc(void);
void furi_string_free(FuriString* string);
const char* furi_string_get_cstr(const FuriString* string);
void furi_string_set(FuriString* string, const char* text);
int furi_string_printf(FuriString* string, const char* format, ...);
int furi_string_cat_printf(FuriString* string, const char* format, ...);

Stream* flipper_format_get_raw_stream(FlipperFormat* file);
void stream_clean(Stream* stream);
bool flipper_format_rewind(FlipperFormat* file);
bool flipper_format_write_header_cstr(FlipperFormat* file, const char* kind, uint32_t version);
bool flipper_format_write_string_cstr(FlipperFormat* file, const char* key, const char* text);
bool flipper_format_write_uint32(FlipperFormat* file, const char* key, const uint32_t* numbers, uint16_t count);
bool flipper_format_write_float(FlipperFormat* file, const char* key, const float* numbers, uint16_t count);
bool flipper_format_write_hex(FlipperFormat* file, const char* key, const uint8_t* bytes, uint16_t count);
// The files are only written here.
bool flipper_format_read_uint32(FlipperFormat* file, const char* key, uint32_t* numbers, uint16_t count);
bool flipper_format_read_float(FlipperFormat* file, const char* key, float* numbers, uint16_t count);
bool flipper_format_read_hex(FlipperFormat* file, const char* key, uint8_t* bytes, uint16_t count);

typedef struct {
    int nothing;
} DateTime;

// The clock stands still.
void furi_hal_rtc_get_datetime(DateTime* now);
uint32_t datetime_datetime_to_timestamp(DateTime* time);
uint32_t furi_hal_rtc_get_timestamp(void);

float locale_fahrenheit_to_celsius(float fahrenheit);

// Only the text for the screen asks for these, and nothing here writes it.
typedef enum { FuriHalRtcLocaleUnitsMetric, FuriHalRtcLocaleUnitsImperial } FuriHalRtcLocaleUnits;
#define furi_hal_rtc_get_locale_units() FuriHalRtcLocaleUnitsMetric
#define locale_celsius_to_fahrenheit(celsius) ((celsius) * 1.8f + 32.f)
#define furi_string_cat(string, text) furi_string_cat_printf(string, "%s", text)
