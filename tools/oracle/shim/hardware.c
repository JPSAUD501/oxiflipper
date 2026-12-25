// SPDX-License-Identifier: GPL-3.0-only
// What a library names, but nothing here may reach: no request sends anything, and nobody types.
//
// The headers that declare these are left out on purpose, because only the names count.
#include <furi_hal_rtc.h>

_Noreturn void oracle_crash(const char* what, const char* file, int line);

#define NOT_HERE(name)                                                     \
    void name(void);                                                       \
    void name(void) {                                                      \
        oracle_crash("the oracle has no " #name, __FILE_NAME__, __LINE__); \
    }

NOT_HERE(furi_thread_stdin_read)
NOT_HERE(furi_thread_stdin_unread)
NOT_HERE(infrared_send)
NOT_HERE(infrared_send_raw_ext)

bool imperial_units;

FuriHalRtcLocaleUnits furi_hal_rtc_get_locale_units(void) {
    return imperial_units ? FuriHalRtcLocaleUnitsImperial : FuriHalRtcLocaleUnitsMetric;
}
