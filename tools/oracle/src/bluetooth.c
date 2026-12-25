// SPDX-License-Identifier: GPL-3.0-only
#include <bt/bt_service/bt_keys_storage.h>
#include <bt/bt_settings.h>
#include <bt/bt_settings_filename.h>
#include <extra_profiles/hid_profile.h>
#include <furi.h>
#include <furi_hal.h>
#include <gap.h>
#include <profiles/serial_profile.h>
#include <services/battery_service.h>
#include <storage/storage.h>

#include "../shim/computer.h"
#include "../shim/stack.h"
#include "../shim/worker.h"
#include "oracle.h"

// The one of the remote and the one of Bad KB have the same name (see the Makefile).
#define ble_profile_hid_ext ble_profile_hid_remote
#include <system/hid_app/helpers/ble_hid_ext_profile.h>

#define KEYS_PATH "/int/.bt.keys"

// In gap.c, where nobody else sees it.
#define GAP_COMMAND_KILL_THREAD 3

static const GapRootSecurityKeys root_keys = {
    .erk = {0xE0, 0xE1, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xEA, 0xEB, 0xEC, 0xED, 0xEE, 0xEF},
    .irk = {0xD0, 0xD1, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA, 0xDB, 0xDC, 0xDD, 0xDE, 0xDF},
};

static GapConfig config;

static bool on_event(GapEvent event, void* context) {
    UNUSED(event);
    UNUSED(context);
    return true;
}

// As furi_hal_bt_start_app does.
static FuriHalBleProfileBase*
    start(const FuriHalBleProfileTemplate* profile, FuriHalBleProfileParams params) {
    gap_extra_beacon_init();
    furi_check(gap_init(&config, &root_keys, on_event, NULL));
    return profile->start(params);
}

void bluetooth_start(void) {
    ble_profile_serial->get_gap_config(&config, NULL);
    start(ble_profile_serial, NULL);
    stack_forget_lines();
}

// All that the device says from when Bluetooth starts until it is seen less often.
static void put_start(const FuriHalBleProfileTemplate* profile, FuriHalBleProfileParams params) {
    put_number("interval_from", config.conn_param.conn_int_min);
    put_number("interval_to", config.conn_param.conn_int_max);
    start(profile, params);
    gap_start_advertising();
    worker_plan(60 * 1000 + 1, worker_end, NULL, 0);
    worker_run(GAP_COMMAND_KILL_THREAD);
    stack_put_lines("asked");
}

static void answer_profile(Words* words) {
    const char* name = next_name(words);
    if(strcmp(name, "serial") == 0) {
        case_color = next_number_between(words, FuriHalVersionColorUnknown, FuriHalVersionColorTransparent);
        branch = next_name(words);
        ble_profile_serial->get_gap_config(&config, NULL);
        put_start(ble_profile_serial, NULL);
    } else if(strcmp(name, "remote") == 0) {
        BleProfileHidExtParams params = {0};
        strlcpy(params.name, next_name(words), sizeof(params.name));
        ble_profile_hid_ext->get_gap_config(&config, &params);
        put_start(ble_profile_hid_ext, &params);
    } else {
        refuse("there is no profile %s", name);
    }
}

// The same device with another way to pair.
static void answer_pairing(Words* words) {
    ble_profile_serial->get_gap_config(&config, NULL);
    config.pairing_method = next_number_between(words, GapPairingNone, GapPairingPinCodeVerifyYesNo);
    config.bonding_mode = next_number_between(words, 0, 1);
    put_start(ble_profile_serial, NULL);
}

static uint16_t on_serial(SerialServiceEvent event, void* context) {
    UNUSED(context);
    if(event.event == SerialServiceEventTypeDataReceived) {
        stack_note("received %u", event.data.size);
    } else if(event.event == SerialServiceEventTypesBleResetRequest) {
        stack_note("start over");
    }
    return 0;
}

// What happens is one word each: phone:<bytes>, read, send:<bytes>, open, close, session:<hex>.
static void answer_serial(Words* words) {
    // The stack tells of a longer one in pieces.
    uint8_t bytes[240] = {0};
    ble_profile_serial->get_gap_config(&config, NULL);
    FuriHalBleProfileBase* profile = start(ble_profile_serial, NULL);
    stack_forget_lines();
    ble_profile_serial_set_event_callback(profile, next_number_between(words, 1, UINT16_MAX), on_serial, NULL);
    while(more_words(words)) {
        char* event = next_word(words).bytes;
        char* value = strchr(event, ':');
        Words rest = {value ? value + 1 : ""};
        if(value) *value = 0;
        if(strcmp(event, "phone") == 0) {
            size_t size = next_number_between(&rest, 1, sizeof(bytes));
            stack_write("19ed82ae-ed21-4c9d-4145-228e62fe0000", bytes, size);
        } else if(strcmp(event, "read") == 0) {
            ble_profile_serial_notify_buffer_is_empty(profile);
        } else if(strcmp(event, "send") == 0) {
            static uint8_t message[UINT16_MAX];
            bool is_sent = ble_profile_serial_tx(profile, message, next_number_between(&rest, 1, UINT16_MAX));
            if(!is_sent) stack_note("too long");
        } else if(strcmp(event, "open") == 0 || strcmp(event, "close") == 0) {
            ble_profile_serial_set_rpc_active(profile, strcmp(event, "open") == 0);
        } else if(strcmp(event, "session") == 0) {
            size_t size = next_hex(&rest, bytes, sizeof(bytes));
            stack_write("19ed82ae-ed21-4c9d-4145-228e64fe0000", bytes, size);
        } else {
            refuse("nothing is called %s", event);
        }
    }
    stack_put_lines("asked");
}

static void answer_battery(Words* words) {
    bluetooth_start();
    uint8_t percent = next_number_between(words, 0, 100);
    bool is_charging = next_number_between(words, 0, 1);
    ble_svc_battery_state_update(&percent, &is_charging);
    stack_put_lines("asked");
}

static void answer_beacon(Words* words) {
    GapExtraBeaconConfig beacon = {
        .min_adv_interval_ms = next_number_between(words, 0, UINT16_MAX),
        .max_adv_interval_ms = next_number_between(words, 0, UINT16_MAX),
        .adv_channel_map = GapAdvChannelMapAll,
        .adv_power_level = next_number_between(words, GapAdvPowerLevel_Neg40dBm, GapAdvPowerLevel_6dBm),
        .address_type = GapAddressTypePublic,
        .address = {0x66, 0x55, 0x44, 0x33, 0x22, 0x11},
    };
    uint8_t data[EXTRA_BEACON_MAX_DATA_SIZE];
    size_t size = next_hex(words, data, sizeof(data));
    bluetooth_start();
    furi_check(gap_extra_beacon_set_config(&beacon) && gap_extra_beacon_set_data(data, size));
    furi_check(gap_extra_beacon_start());
    stack_put_lines("asked");
}

static void put_card(const char* key, const char* path) {
    size_t size;
    const uint8_t* bytes = card_get(path, &size);
    if(bytes) put_hex(key, bytes, size);
}

// Reads a file of pairings, and says what is on the card after that.
static void answer_keys(Words* words) {
    static uint8_t file[4096];
    size_t size = next_hex(words, file, sizeof(file));
    card_put(KEYS_PATH, file, size);
    uint8_t* memory;
    uint16_t memory_size;
    furi_hal_bt_get_key_storage_buff(&memory, &memory_size);
    BtKeysStorage* storage = bt_keys_storage_alloc(KEYS_PATH);
    bool is_loaded = bt_keys_storage_load(storage);
    put_bool("loaded", is_loaded);
    if(is_loaded) {
        const GapRootSecurityKeys* keys = bt_keys_storage_get_root_keys(storage);
        put_hex("encryption", keys->erk, sizeof(keys->erk));
        put_hex("identity", keys->irk, sizeof(keys->irk));
        // Version 0 has no keys before the devices.
        size_t header = 8 + (file[1] ? sizeof(GapRootSecurityKeys) : 0);
        put_hex("devices", memory, size - header);
        put_card("file", KEYS_PATH);
    }
}

// Writes the file for the devices that the stack knows, with new keys: 1, 2, 3 and so on.
static void answer_keep(Words* words) {
    uint8_t* memory;
    uint16_t memory_size;
    furi_hal_bt_get_key_storage_buff(&memory, &memory_size);
    size_t size = next_hex(words, memory, memory_size);
    BtKeysStorage* storage = bt_keys_storage_alloc(KEYS_PATH);
    furi_check(bt_keys_storage_update(storage, memory, size));
    put_card("file", KEYS_PATH);
}

static void answer_switch(Words* words) {
    BtSettings settings = {.enabled = next_number_between(words, 0, 1)};
    bt_settings_save(&settings);
    put_card("file", BT_SETTINGS_PATH);
}

static void answer_settings(Words* words) {
    uint8_t file[64];
    size_t size = next_hex(words, file, sizeof(file));
    card_put(BT_SETTINGS_PATH, file, size);
    BtSettings settings;
    bt_settings_load(&settings);
    put_bool("on", settings.enabled);
}

void answer_bluetooth(Words* words) {
    static const struct {
        const char* name;
        void (*answer)(Words* words);
    } questions[] = {
        {"profile", answer_profile},
        {"pairing", answer_pairing},
        {"serial", answer_serial},
        {"battery", answer_battery},
        {"beacon", answer_beacon},
        {"keys", answer_keys},
        {"keep", answer_keep},
        {"settings", answer_settings},
        {"switch", answer_switch},
    };
    const char* name = next_name(words);
    for(size_t i = 0; i < COUNT_OF(questions); i++) {
        if(strcmp(questions[i].name, name) == 0) {
            questions[i].answer(words);
            return;
        }
    }
    refuse("bluetooth cannot %s", name);
}
