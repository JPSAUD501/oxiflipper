// SPDX-License-Identifier: GPL-3.0-only
// What a library names, but nothing here may reach: no request sends anything, and nobody types.
//
// The headers that declare these are left out on purpose, because only the names count.
#include <furi_hal_crypto.h>
#include <furi_hal_random.h>
#include <furi_hal_rtc.h>
#include <furi_hal_subghz.h>
#include <mbedtls/aes.h>
#include <string.h>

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
NOT_HERE(scene_manager_get_scene_state)
NOT_HERE(variable_item_list_add)
NOT_HERE(variable_item_list_reset)
NOT_HERE(variable_item_list_set_enter_callback)
NOT_HERE(variable_item_list_set_header)
NOT_HERE(variable_item_list_set_selected_item)
NOT_HERE(view_dispatcher_send_custom_event)
NOT_HERE(view_dispatcher_switch_to_view)
NOT_HERE(furi_thread_stdin_unread)
NOT_HERE(icon_animation_set_update_callback)
NOT_HERE(infrared_send)
NOT_HERE(infrared_send_raw_ext)
NOT_HERE(one_shot_view_alloc)
NOT_HERE(one_shot_view_free)
NOT_HERE(one_shot_view_get_view)
NOT_HERE(one_shot_view_set_interact_callback)
NOT_HERE(one_shot_view_start_animation)
NOT_HERE(u8g2_GetKerning)
NOT_HERE(u8g2_GetKerningByTable)
NOT_HERE(u8x8_capture_get_pixel_1)
NOT_HERE(u8x8_capture_get_pixel_2)
NOT_HERE(u8x8_capture_write_pbm_buffer)
NOT_HERE(u8x8_capture_write_pbm_pre)
NOT_HERE(u8x8_capture_write_xbm_buffer)
NOT_HERE(u8x8_capture_write_xbm_pre)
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

// The Flipper is not locked and nobody looks for defects.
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
NOBODY_SETS(furi_hal_rtc_get_datetime, DateTime*)

// The clock always says the same, so an answer is the same tomorrow.
uint32_t furi_hal_rtc_get_timestamp(void) {
    return 1700000000;
}

// This is what a new Flipper has.
int32_t counter_step = 1;

int32_t furi_hal_subghz_get_rolling_counter_mult(void) {
    return counter_step;
}

int32_t rand_gives;

int flipper_rand(void) {
    return rand_gives;
}

// Chance gives the same bytes each time: 1, 2, 3 and so on.
void furi_hal_random_fill_buf(uint8_t* bytes, uint32_t size) {
    static uint8_t next = 1;
    for(uint32_t i = 0; i < size; i++) {
        bytes[i] = next++;
    }
}

bool is_chance_set;
uint32_t chance;

uint32_t furi_hal_random_get(void) {
    if(is_chance_set) return chance;
    uint32_t number;
    furi_hal_random_fill_buf((uint8_t*)&number, sizeof(number));
    return number;
}

// The real cipher has keys that never leave the Flipper. For the keystore of sub-GHz it changes nothing here, so a table can
// be written plainly. The two keys that U2F uses are made up: 32 times 0x22 for the one from the factory, and 32 times
// 0x11 for the one that each Flipper makes for itself.
#define SLOT_OF_THE_FACTORY 2
#define SLOT_OF_ITS_OWN     FURI_HAL_CRYPTO_ENCLAVE_UNIQUE_KEY_SLOT

static uint8_t loaded_slot;
static uint8_t last_block[16];

static bool is_real(void) {
    return loaded_slot == SLOT_OF_THE_FACTORY || loaded_slot == SLOT_OF_ITS_OWN;
}

// The chip is told that its input is numbers of 32 bits (CRYPTO_DATATYPE_32B) and gets them from memory as they are, with
// the lowest byte first. So each four bytes are the other way round from what AES has them. This is read in
// furi_hal_crypto.c and was not seen on a device. Its functions for CTR and GCM turn each number around to agree with the
// standard, which says the same.
static void turn_words(uint8_t* to, const uint8_t* from, size_t size) {
    for(size_t i = 0; i < size; i++) {
        to[i] = from[i ^ 3];
    }
}

static bool cipher(int mode, const uint8_t* input, uint8_t* output, size_t size) {
    if(!is_real()) {
        memcpy(output, input, size);
        return true;
    }
    uint8_t key[32];
    memset(key, loaded_slot == SLOT_OF_THE_FACTORY ? 0x22 : 0x11, sizeof(key));
    mbedtls_aes_context aes;
    mbedtls_aes_init(&aes);
    if(mode == MBEDTLS_AES_ENCRYPT) {
        mbedtls_aes_setkey_enc(&aes, key, 256);
    } else {
        mbedtls_aes_setkey_dec(&aes, key, 256);
    }
    for(size_t i = 0; i < size; i += 16) {
        uint8_t block[16];
        turn_words(block, input + i, 16);
        mbedtls_aes_crypt_cbc(&aes, mode, 16, last_block, block, block);
        turn_words(output + i, block, 16);
    }
    return true;
}

bool furi_hal_crypto_enclave_ensure_key(uint8_t slot) {
    (void)slot;
    return true;
}

bool furi_hal_crypto_enclave_load_key(uint8_t slot, const uint8_t* start) {
    loaded_slot = slot;
    if(is_real()) turn_words(last_block, start, sizeof(last_block));
    return true;
}

bool furi_hal_crypto_enclave_unload_key(uint8_t slot) {
    (void)slot;
    loaded_slot = 0;
    return true;
}

bool furi_hal_crypto_encrypt(const uint8_t* input, uint8_t* output, size_t size) {
    return cipher(MBEDTLS_AES_ENCRYPT, input, output, size);
}

bool furi_hal_crypto_decrypt(const uint8_t* input, uint8_t* output, size_t size) {
    return cipher(MBEDTLS_AES_DECRYPT, input, output, size);
}
