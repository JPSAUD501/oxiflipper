// SPDX-License-Identifier: GPL-3.0-only
// The device that the commands and the messages ask about, and its card. The same made-up one is in
// crates/device/tests/asked/fake.rs, so that both can be asked the same.
//
// The card is real blocks in memory. Momentum's own FatFs, its driver and its storage service read and write them.
#include "device.h"

#include <ble_glue.h>
#include <bt/bt_service/bt.h>
#include <bq25896.h>
#include <bq27220.h>
#include <furi.h>
#include <furi_hal.h>
#include <input/input.h>
#include <loader/loader.h>
#include <notification/notification_app.h>
#include <power/power_service/power.h>
#include <storage/storage_i.h>
#include <storage/storage_processing.h>
#include <storage/storages/storage_ext.h>
#include <update_util/update_operation.h>

#include "host.h"

#define BLOCK 512

static uint8_t* blocks;
static uint32_t blocks_count;

static char did[64][64];
static size_t did_count;

void note(const char* format, ...) {
    furi_check(did_count < COUNT_OF(did), "it did too much");
    va_list args;
    va_start(args, format);
    vsnprintf(did[did_count++], sizeof(did[0]), format, args);
    va_end(args);
}

void device_put_did(void) {
    open_list("did");
    for(size_t i = 0; i < did_count; i++) {
        put_text(NULL, did[i]);
    }
    close_list();
}

// Records.

static struct {
    const char* name;
    void* data;
} records[16];
static size_t records_count;

void furi_record_create(const char* name, void* data) {
    furi_check(records_count < COUNT_OF(records), "too many records");
    records[records_count].name = name;
    records[records_count++].data = data;
}

void* furi_record_open(const char* name) {
    for(size_t i = 0; i < records_count; i++) {
        if(strcmp(records[i].name, name) == 0) return records[i].data;
    }
    furi_crash("a record that the oracle does not have");
}

void furi_record_close(const char* name) {
    UNUSED(name);
}

// The card.

static void put_card(Word card) {
    // As crates/storage keeps its cards: how many blocks there are, and then each one that is not zeros, with its number.
    if(card.size < 4) refuse("this is no card");
    memcpy(&blocks_count, card.bytes, 4);
    blocks = calloc(blocks_count, BLOCK);
    for(size_t at = 4; at + 4 + BLOCK <= card.size; at += 4 + BLOCK) {
        uint32_t number;
        memcpy(&number, card.bytes + at, 4);
        if(number >= blocks_count) refuse("a block is past the end of the card");
        memcpy(blocks + number * BLOCK, card.bytes + at + 4, BLOCK);
    }
}

void furi_hal_sd_presence_init(void) {
}

bool furi_hal_sd_is_present(void) {
    return true;
}

uint8_t furi_hal_sd_max_mount_retry_count(void) {
    return 10;
}

FuriStatus furi_hal_sd_init(bool power_reset) {
    UNUSED(power_reset);
    return FuriStatusOk;
}

FuriStatus furi_hal_sd_get_card_state(void) {
    return FuriStatusOk;
}

FuriStatus furi_hal_sd_read_blocks(uint32_t* buffer, uint32_t first, uint32_t count) {
    if(first + count > blocks_count) return FuriStatusError;
    memcpy(buffer, blocks + first * BLOCK, count * BLOCK);
    return FuriStatusOk;
}

FuriStatus furi_hal_sd_write_blocks(const uint32_t* buffer, uint32_t first, uint32_t count) {
    if(first + count > blocks_count) return FuriStatusError;
    memcpy(blocks + first * BLOCK, buffer, count * BLOCK);
    return FuriStatusOk;
}

FuriStatus furi_hal_sd_info(FuriHalSdInfo* info) {
    *info = (FuriHalSdInfo){
        .capacity = (uint64_t)blocks_count * BLOCK,
        .block_size = BLOCK,
        .logical_block_count = blocks_count,
        .logical_block_size = BLOCK,
        .manufacturer_id = 0x03,
        .oem_id = "SD",
        .product_name = "SC16G",
        .product_revision_major = 8,
        .product_revision_minor = 0,
        .product_serial_number = 0x12345678,
        .manufacturing_month = 5,
        .manufacturing_year = 2021,
    };
    return FuriStatusOk;
}

void sd_notify_wait(NotificationApp* app) {
    UNUSED(app);
}

void sd_notify_wait_off(NotificationApp* app) {
    UNUSED(app);
}

void sd_notify_success(NotificationApp* app) {
    UNUSED(app);
}

void sd_notify_error(NotificationApp* app) {
    UNUSED(app);
}

void sd_notify_eject(NotificationApp* app) {
    UNUSED(app);
}

// Queues. The one of the card has no thread behind it: whoever asks is answered at once.

static Storage* storage;

struct FuriMessageQueue {
    size_t size;
    size_t capacity;
    size_t count;
    uint8_t messages[];
};

FuriMessageQueue* furi_message_queue_alloc(uint32_t count, uint32_t size) {
    FuriMessageQueue* queue = malloc(sizeof(FuriMessageQueue) + count * size);
    queue->capacity = count;
    queue->size = size;
    return queue;
}

void furi_message_queue_free(FuriMessageQueue* queue) {
    free(queue);
}

FuriStatus furi_message_queue_reset(FuriMessageQueue* queue) {
    queue->count = 0;
    return FuriStatusOk;
}

static bool has_place(void* what) {
    const FuriMessageQueue* queue = what;
    return queue->count < queue->capacity;
}

static bool has_message(void* what) {
    return ((FuriMessageQueue*)what)->count > 0;
}

FuriStatus furi_message_queue_put(FuriMessageQueue* queue, const void* message, uint32_t timeout) {
    if(queue == storage->message_queue) {
        StorageMessage asked = *(const StorageMessage*)message;
        storage_process_message(storage, &asked);
        return FuriStatusOk;
    }
    if(!host_wait(has_place, queue, timeout)) return FuriStatusErrorTimeout;
    memcpy(queue->messages + queue->count++ * queue->size, message, queue->size);
    return FuriStatusOk;
}

FuriStatus furi_message_queue_get(FuriMessageQueue* queue, void* message, uint32_t timeout) {
    if(!host_wait(has_message, queue, timeout)) return FuriStatusErrorTimeout;
    memcpy(message, queue->messages, queue->size);
    queue->count--;
    memmove(queue->messages, queue->messages + queue->size, queue->count * queue->size);
    return FuriStatusOk;
}

// The clock and what is set.

static DateTime clock = {.hour = 18, .minute = 5, .second = 9, .day = 25, .month = 12, .year = 2026, .weekday = 5};
static uint32_t flags = FuriHalRtcFlagHandOrient;

void furi_hal_rtc_get_datetime(DateTime* datetime) {
    *datetime = clock;
}

void furi_hal_rtc_set_datetime(DateTime* datetime) {
    clock = *datetime;
}

bool furi_hal_rtc_is_flag_set(FuriHalRtcFlag flag) {
    return flags & flag;
}

static const char* name_of(FuriHalRtcFlag flag) {
    switch(flag) {
    case FuriHalRtcFlagDebug:
        return "Debug";
    case FuriHalRtcFlagLegacySleep:
        return "LightSleep";
    default:
        furi_crash("another flag");
    }
}

void furi_hal_rtc_set_flag(FuriHalRtcFlag flag) {
    flags |= flag;
    note("%s true", name_of(flag));
}

void furi_hal_rtc_reset_flag(FuriHalRtcFlag flag) {
    flags &= ~flag;
    // The card says this one each time that it starts.
    if(flag != FuriHalRtcFlagStorageFormatInternal) note("%s false", name_of(flag));
}

void furi_hal_rtc_reset_registers(void) {
    note("all settings are lost");
}

void furi_hal_rtc_set_heap_track_mode(FuriHalRtcHeapTrackMode mode) {
    static const char* const names[] = {"None", "Main", "Tree", "All"};
    note("HeapTrack %s", names[mode]);
}

FuriHalRtcHeapTrackMode furi_hal_rtc_get_heap_track_mode(void) {
    return FuriHalRtcHeapTrackModeNone;
}

FuriHalRtcBootMode furi_hal_rtc_get_boot_mode(void) {
    return FuriHalRtcBootModeNormal;
}

FuriHalRtcLocaleTimeFormat furi_hal_rtc_get_locale_timeformat(void) {
    return FuriHalRtcLocaleTimeFormat24h;
}

FuriHalRtcLocaleDateFormat furi_hal_rtc_get_locale_dateformat(void) {
    return FuriHalRtcLocaleDateFormatDMY;
}

void furi_hal_rtc_set_log_level(uint8_t level) {
    static const char* const names[] = {"Default", "None", "Error", "Warn", "Info", "Debug", "Trace"};
    note("Log %s", names[level]);
}

uint8_t furi_hal_rtc_get_log_level(void) {
    return 0;
}

// Which device it is.

const char* furi_hal_version_get_model_name(void) {
    return "Flipper Zero";
}

const char* furi_hal_version_get_name_ptr(void) {
    return "Lontra";
}

size_t furi_hal_version_uid_size(void) {
    return 8;
}

const uint8_t* furi_hal_version_uid(void) {
    static const uint8_t uid[] = {0, 1, 2, 0xAB, 0xCD, 0xEF, 0x80, 0xFF};
    return uid;
}

FuriHalVersionOtpVersion furi_hal_version_get_otp_version(void) {
    return FuriHalVersionOtpVersion2;
}

uint32_t furi_hal_version_get_hw_timestamp(void) {
    return 1600000000;
}

uint8_t furi_hal_version_get_hw_version(void) {
    return 12;
}

uint8_t furi_hal_version_get_hw_target(void) {
    return 7;
}

uint8_t furi_hal_version_get_hw_body(void) {
    return 9;
}

uint8_t furi_hal_version_get_hw_connect(void) {
    return 6;
}

FuriHalVersionDisplay furi_hal_version_get_hw_display(void) {
    return 1;
}

FuriHalVersionColor furi_hal_version_get_hw_color(void) {
    return 2;
}

FuriHalVersionRegion furi_hal_version_get_hw_region(void) {
    return 3;
}

const char* furi_hal_region_get_name(void) {
    return "BR";
}

const uint8_t* furi_hal_version_get_ble_mac(void) {
    static const uint8_t address[] = {0x80, 0xE1, 0x26, 0x00, 0x0A, 0xFF};
    return address;
}

const Version* furi_hal_version_get_firmware_version(void) {
    return (const Version*)"";
}

const char* version_get_githash(const Version* version) {
    UNUSED(version);
    return "96f9670";
}

const char* version_get_gitbranch(const Version* version) {
    UNUSED(version);
    return "main";
}

const char* version_get_gitbranchnum(const Version* version) {
    UNUSED(version);
    return "120";
}

const char* version_get_builddate(const Version* version) {
    UNUSED(version);
    return "25-12-2026";
}

const char* version_get_version(const Version* version) {
    UNUSED(version);
    return "1.0.0";
}

uint8_t version_get_target(const Version* version) {
    UNUSED(version);
    return 7;
}

bool version_get_dirty_flag(const Version* version) {
    UNUSED(version);
    return false;
}

const char* version_get_firmware_origin(const Version* version) {
    UNUSED(version);
    return "Oxiflipper";
}

const char* version_get_git_origin(const Version* version) {
    UNUSED(version);
    return "https://github.com/JPSAUD501/oxiflipper";
}

void furi_hal_info_get_api_version(uint16_t* major, uint16_t* minor) {
    *major = 87;
    *minor = 1;
}

bool furi_hal_bt_is_alive(void) {
    return true;
}

const BleGlueC2Info* ble_glue_get_c2_info(void) {
    static const BleGlueC2Info info = {
        .mode = BleGlueC2ModeStack,
        .VersionMajor = 1,
        .VersionMinor = 20,
        .VersionSub = 0,
        .VersionBranch = 0,
        .VersionReleaseType = 3,
        .MemorySizeSram2B = 19,
        .MemorySizeSram2A = 14,
        .MemorySizeSram1 = 0,
        .MemorySizeFlash = 33,
        .StackType = 3,
        .FusVersionMajor = 1,
        .FusVersionMinor = 2,
        .FusVersionSub = 0,
        .FusMemorySizeSram2B = 16,
        .FusMemorySizeSram2A = 0,
        .FusMemorySizeFlash = 6,
    };
    return &info;
}

bool furi_hal_crypto_enclave_verify(uint8_t* keys, uint8_t* valid_keys) {
    *keys = 10;
    *valid_keys = 10;
    return true;
}

void furi_hal_usb_lock(void) {
}

void furi_hal_usb_unlock(void) {
}

// The battery.

uint8_t furi_hal_power_get_pct(void) {
    return 87;
}

bool furi_hal_power_is_charging(void) {
    return false;
}

bool furi_hal_power_is_charging_done(void) {
    return false;
}

float furi_hal_power_get_battery_charge_voltage_limit(void) {
    return 4.208f;
}

float furi_hal_power_get_battery_voltage(FuriHalPowerIC chip) {
    UNUSED(chip);
    return 4.0115f;
}

float furi_hal_power_get_battery_current(FuriHalPowerIC chip) {
    UNUSED(chip);
    return -0.0235f;
}

float furi_hal_power_get_battery_temperature(FuriHalPowerIC chip) {
    UNUSED(chip);
    return 27.4f;
}

uint8_t furi_hal_power_get_bat_health_pct(void) {
    return 98;
}

uint32_t furi_hal_power_get_battery_remaining_capacity(void) {
    return 1790;
}

uint32_t furi_hal_power_get_battery_full_capacity(void) {
    return 2061;
}

uint32_t furi_hal_power_get_battery_design_capacity(void) {
    return 2100;
}

void power_off(Power* power) {
    UNUSED(power);
    note("Off");
}

void power_reboot(Power* power, PowerBootMode mode) {
    UNUSED(power);
    note(mode == PowerBootModeNormal ? "Restart" : mode == PowerBootModeDfu ? "Dfu" : "Update");
}

void power_enable_otg(Power* power, bool enable) {
    UNUSED(power);
    static bool is_on;
    if(is_on != enable) note("FiveVolts %s", enable ? "true" : "false");
    is_on = enable;
}

void furi_hal_power_enable_external_3_3v(void) {
    note("ThreeVolts true");
}

void furi_hal_power_disable_external_3_3v(void) {
    note("ThreeVolts false");
}

// Lights, the motor and the keys.

const NotificationSequence sequence_set_vibro_on = {NULL};
const NotificationSequence sequence_reset_vibro = {NULL};
const NotificationSequence sequence_audiovisual_alert = {NULL};
const NotificationSequence sequence_single_vibro = {NULL};
const NotificationMessage message_sound_off = {.type = NotificationMessageTypeSoundOff};
const NotificationMessage message_do_not_reset = {.type = NotificationMessageTypeDoNotReset};

void notification_message(NotificationApp* app, const NotificationSequence* sequence) {
    UNUSED(app);
    note(sequence == &sequence_single_vibro ? "vibrate once" : "alert");
}

void notification_message_block(NotificationApp* app, const NotificationSequence* sequence) {
    UNUSED(app);
    const NotificationMessage* message = (*sequence)[0];
    if(message && message->type == NotificationMessageTypeSoundOn) {
        note("sound %.2f", (double)message->data.sound.frequency);
        return;
    }
    if(message == &message_sound_off) {
        note("silence");
        return;
    }
    note("vibrate %s", sequence == &sequence_set_vibro_on ? "true" : "false");
}

void notification_internal_message_block(NotificationApp* app, const NotificationSequence* sequence) {
    UNUSED(app);
    const NotificationMessage* message = (*sequence)[0];
    static const char* const lights[] = {
        [NotificationMessageTypeLedRed] = "Red",
        [NotificationMessageTypeLedGreen] = "Green",
        [NotificationMessageTypeLedBlue] = "Blue",
        [NotificationMessageTypeLedDisplayBacklight] = "Display",
    };
    note("%s %d", lights[message->type], message->data.led.value);
}

const char* input_get_key_name(InputKey key) {
    static const char* const names[] = {"Up", "Down", "Right", "Left", "OK", "Back"};
    return names[key];
}

const char* input_get_type_name(InputType type) {
    static const char* const names[] = {"Press", "Release", "Short", "Long", "Repeat"};
    return names[type];
}

static void hear_key(const void* message, void* context) {
    UNUSED(context);
    const InputEvent* event = message;
    static const char* const names[] = {"Up", "Down", "Right", "Left", "Ok", "Back"};
    note("%s %s", names[event->key], input_get_type_name(event->type));
}

static void hear_letter(const void* message, void* context) {
    UNUSED(context);
    note("letter %#x", ((const AsciiEvent*)message)->value);
}

bool loader_lock(Loader* loader) {
    UNUSED(loader);
    return true;
}

void loader_unlock(Loader* loader) {
    UNUSED(loader);
}

// The two chips of the battery.

uint16_t bq25896_get_vbus_voltage(const FuriHalI2cBusHandle* handle) {
    UNUSED(handle);
    return 0;
}

uint16_t bq25896_get_vsys_voltage(const FuriHalI2cBusHandle* handle) {
    UNUSED(handle);
    return 4024;
}

uint16_t bq25896_get_vbat_voltage(const FuriHalI2cBusHandle* handle) {
    UNUSED(handle);
    return 4004;
}

uint16_t bq25896_get_vreg_voltage(const FuriHalI2cBusHandle* handle) {
    UNUSED(handle);
    return 4208;
}

uint16_t bq25896_get_vbat_current(const FuriHalI2cBusHandle* handle) {
    UNUSED(handle);
    return 0;
}

uint32_t bq25896_get_ntc_mpct(const FuriHalI2cBusHandle* handle) {
    UNUSED(handle);
    return 46500;
}

uint16_t bq27220_get_full_charge_capacity(const FuriHalI2cBusHandle* handle) {
    UNUSED(handle);
    return 2061;
}

uint16_t bq27220_get_design_capacity(const FuriHalI2cBusHandle* handle) {
    UNUSED(handle);
    return 2100;
}

uint16_t bq27220_get_remaining_capacity(const FuriHalI2cBusHandle* handle) {
    UNUSED(handle);
    return 1790;
}

uint16_t bq27220_get_state_of_charge(const FuriHalI2cBusHandle* handle) {
    UNUSED(handle);
    return 87;
}

uint16_t bq27220_get_state_of_health(const FuriHalI2cBusHandle* handle) {
    UNUSED(handle);
    return 98;
}

uint16_t bq27220_get_voltage(const FuriHalI2cBusHandle* handle) {
    UNUSED(handle);
    return 4011;
}

int16_t bq27220_get_current(const FuriHalI2cBusHandle* handle) {
    UNUSED(handle);
    return -23;
}

bool bq27220_get_battery_status(const FuriHalI2cBusHandle* handle, Bq27220BatteryStatus* status) {
    UNUSED(handle);
    const uint16_t bits = 0x1049;
    memcpy(status, &bits, sizeof(bits));
    return true;
}

bool bq27220_get_operation_status(const FuriHalI2cBusHandle* handle, Bq27220OperationStatus* status) {
    UNUSED(handle);
    const uint16_t bits = 0x04D6;
    memcpy(status, &bits, sizeof(bits));
    return true;
}

float furi_hal_power_get_battery_temperature_internal(FuriHalPowerIC chip) {
    UNUSED(chip);
    return 27.0f;
}

// Memory and the threads.

size_t memmgr_get_total_heap(void) {
    return 190000;
}

size_t memmgr_get_free_heap(void) {
    return 100000;
}

size_t memmgr_get_minimum_free_heap(void) {
    return 90000;
}

size_t memmgr_heap_get_max_free_block(void) {
    return 80000;
}

size_t memmgr_pool_get_free(void) {
    return 14000;
}

size_t memmgr_pool_get_max_block(void) {
    return 13000;
}

void memmgr_heap_printf_free_blocks(void) {
    furi_crash("the oracle has no heap to list");
}

static FuriThreadListItem listed[] = {
    {.app_id = "gui", .name = "GuiSrv", .state = "Blocked", .priority = 16, .stack_address = 0x200123F0,
     .stack_size = 2048, .stack_min_free = 1100, .heap = 5120, .cpu = 12.3f},
    {.app_id = "storage", .name = "StorageSrv", .state = "Ready", .priority = 16, .stack_address = 0x200123F0,
     .stack_size = 2048, .stack_min_free = 1100, .heap = 5120, .cpu = 0.9f},
};

FuriThreadList* furi_thread_list_alloc(void) {
    return (FuriThreadList*)listed;
}

void furi_thread_list_free(FuriThreadList* list) {
    UNUSED(list);
}

bool furi_thread_enumerate(FuriThreadList* list) {
    UNUSED(list);
    return true;
}

size_t furi_thread_list_size(FuriThreadList* list) {
    UNUSED(list);
    return COUNT_OF(listed);
}

FuriThreadListItem* furi_thread_list_get_at(FuriThreadList* list, size_t position) {
    UNUSED(list);
    return &listed[position];
}

float furi_thread_list_get_isr_time(FuriThreadList* list) {
    UNUSED(list);
    return 1.05f;
}

// What is not asked here.

#define NOT_HERE(name)                          \
    void name(void);                            \
    void name(void) {                           \
        furi_crash("the oracle has no " #name); \
    }

NOT_HERE(tar_archive_add_dir)
NOT_HERE(tar_archive_finalize)
NOT_HERE(plugin_manager_alloc)
NOT_HERE(plugin_manager_free)
NOT_HERE(plugin_manager_get_count)
NOT_HERE(plugin_manager_get_ep)
NOT_HERE(plugin_manager_load_single)
NOT_HERE(nfc_cli_dump_poller_callback_felica)
NOT_HERE(nfc_cli_dump_poller_callback_iso14443_3b)
NOT_HERE(nfc_cli_dump_poller_callback_iso14443_4a)
NOT_HERE(nfc_cli_dump_poller_callback_iso14443_4b)
NOT_HERE(nfc_cli_dump_poller_callback_iso15693_3)
NOT_HERE(nfc_cli_dump_poller_callback_mf_classic)
NOT_HERE(nfc_cli_dump_poller_callback_mf_desfire)
NOT_HERE(nfc_cli_dump_poller_callback_mf_plus)
NOT_HERE(nfc_cli_dump_poller_callback_slix)
NOT_HERE(nfc_cli_dump_poller_callback_st25tb)

void device_start(Word card) {
    put_card(card);

    storage = malloc(sizeof(Storage));
    storage->message_queue = furi_message_queue_alloc(1, sizeof(StorageMessage));
    storage->pubsub = furi_pubsub_alloc();
    for(size_t i = 0; i < STORAGE_COUNT; i++) {
        storage_data_init(&storage->storage[i]);
        storage_data_timestamp(&storage->storage[i]);
    }
    storage_ext_init(&storage->storage[ST_EXT]);
    storage_mnt_init(&storage->storage[ST_MNT]);
    furi_record_create(RECORD_STORAGE, storage);

    NotificationApp* notification = malloc(sizeof(NotificationApp));
    notification->settings.vibro_on = true;
    notification->settings.speaker_volume = 1;
    furi_record_create(RECORD_NOTIFICATION, notification);

    FuriPubSub* keys = furi_pubsub_alloc();
    furi_pubsub_subscribe(keys, hear_key, NULL);
    furi_record_create(RECORD_INPUT_EVENTS, keys);
    FuriPubSub* letters = furi_pubsub_alloc();
    furi_pubsub_subscribe(letters, hear_letter, NULL);
    furi_record_create(RECORD_ASCII_EVENTS, letters);

    furi_record_create(RECORD_POWER, "");
    furi_record_create(RECORD_LOADER, "");
    furi_record_create(RECORD_BT, "");
}
