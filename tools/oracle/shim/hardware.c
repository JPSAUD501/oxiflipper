// SPDX-License-Identifier: GPL-3.0-only
// What a library names, but nothing here may reach: no request sends anything, and nobody types.
//
// The headers that declare these are left out on purpose, because only the names count.
#include <furi_hal_crypto.h>
#include <furi_hal_random.h>
#include <furi_hal_rtc.h>
#include <furi_hal_subghz.h>
#include <string.h>

uint32_t crypto1_prng_successor(uint32_t state, uint32_t steps);
_Noreturn void oracle_crash(const char* what, const char* file, int line);

#define NOT_HERE(name)                                                     \
    void name(void);                                                       \
    void name(void) {                                                      \
        oracle_crash("the oracle has no " #name, __FILE_NAME__, __LINE__); \
    }

NOT_HERE(furi_hal_ibutton_emulate_set_next)
NOT_HERE(furi_hal_ibutton_emulate_start)
NOT_HERE(furi_hal_ibutton_emulate_stop)
NOT_HERE(furi_thread_stdin_read)
NOT_HERE(furi_thread_stdin_unread)
NOT_HERE(infrared_send)
NOT_HERE(infrared_send_raw_ext)
NOT_HERE(mf_classic_poller_sync_auth)
NOT_HERE(mf_classic_poller_sync_detect_type)
NOT_HERE(mf_classic_poller_sync_read)
NOT_HERE(mf_classic_poller_sync_read_block)
NOT_HERE(subghz_devices_is_async_complete_tx)

// The oracle plays the radio itself, and gives it no name.
const void* subghz_devices_get_by_name(const char* name);
const void* subghz_devices_get_by_name(const char* name) {
    (void)name;
    return NULL;
}

bool imperial_units;

FuriHalRtcLocaleUnits furi_hal_rtc_get_locale_units(void) {
    return imperial_units ? FuriHalRtcLocaleUnitsImperial : FuriHalRtcLocaleUnitsMetric;
}

// The rest of what a new Flipper is set to.
FuriHalRtcLocaleTimeFormat furi_hal_rtc_get_locale_timeformat(void) {
    return FuriHalRtcLocaleTimeFormat24h;
}

FuriHalRtcLocaleDateFormat furi_hal_rtc_get_locale_dateformat(void) {
    return FuriHalRtcLocaleDateFormatDMY;
}

bool furi_hal_rtc_is_flag_set(FuriHalRtcFlag flag) {
    (void)flag;
    return false;
}

#define NOBODY_SETS(name, type)                                            \
    void name(type value) {                                                \
        (void)value;                                                       \
        oracle_crash("the oracle has no " #name, __FILE_NAME__, __LINE__); \
    }

NOBODY_SETS(furi_hal_rtc_set_locale_dateformat, FuriHalRtcLocaleDateFormat)
NOBODY_SETS(furi_hal_rtc_set_locale_timeformat, FuriHalRtcLocaleTimeFormat)
NOBODY_SETS(furi_hal_rtc_set_locale_units, FuriHalRtcLocaleUnits)

// The clock always says the same, so an answer is the same tomorrow.
uint32_t furi_hal_rtc_get_timestamp(void) {
    return 1700000000;
}

// This is what a new Flipper has.
int32_t counter_step = 1;

int32_t furi_hal_subghz_get_rolling_counter_mult(void) {
    return counter_step;
}

// Chance gives the same bytes each time: 1, 2, 3 and so on.
bool weak_chance;

void furi_hal_random_fill_buf(uint8_t* bytes, uint32_t size) {
    static uint8_t next = 1;
    static uint32_t nonce = 0x01200145;
    if(weak_chance && size == sizeof(nonce)) {
        // As far as the generator of a card goes between two logins, more or less.
        nonce = crypto1_prng_successor(nonce, 160);
        for(uint32_t i = 0; i < size; i++) {
            bytes[i] = nonce >> (24 - 8 * i);
        }
        return;
    }
    for(uint32_t i = 0; i < size; i++) {
        bytes[i] = next++;
    }
}

uint32_t furi_hal_random_get(void) {
    uint32_t number = 0;
    furi_hal_random_fill_buf((uint8_t*)&number, sizeof(number));
    return number;
}

// The real cipher has a key that never leaves the Flipper. This one changes nothing, so a table can be written plainly.
bool furi_hal_crypto_enclave_load_key(uint8_t slot, const uint8_t* start) {
    (void)slot;
    (void)start;
    return true;
}

bool furi_hal_crypto_enclave_unload_key(uint8_t slot) {
    (void)slot;
    return true;
}

bool furi_hal_crypto_encrypt(const uint8_t* input, uint8_t* output, size_t size) {
    memcpy(output, input, size);
    return true;
}

bool furi_hal_crypto_decrypt(const uint8_t* input, uint8_t* output, size_t size) {
    memcpy(output, input, size);
    return true;
}
