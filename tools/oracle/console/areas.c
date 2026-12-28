// SPDX-License-Identifier: GPL-3.0-only
// The radios, the pins, the keys and the apps that the commands of the areas talk to, with things of our own around them.
// The same made-up world is in crates/device/tests/asked/world.rs, so that both can be asked the same.
#include <applications.h>
#include <applications/drivers/subghz/cc1101_ext/cc1101_ext_interconnect.h>
#include <bt/bt_service/bt.h>
#include <bt/bt_settings.h>
#include <flipper_format/flipper_format.h>
#include <furi.h>
#include <furi_hal.h>
#include <furi_hal_bt.h>
#include <furi_hal_nfc.h>
#include <furi_hal_subghz.h>
#include <infrared_worker.h>
#include <lib/ibutton/ibutton_worker.h>
#include <lib/infrared/signal/infrared_signal.h>
#include <lib/lfrfid/lfrfid_worker.h>
#include <lib/lfrfid/protocols/lfrfid_protocols.h>
#include <lib/nfc/nfc_listener.h>
#include <lib/nfc/nfc_poller.h>
#include <lib/nfc/nfc_scanner.h>
#include <lib/nfc/protocols/felica/felica_poller.h>
#include <lib/nfc/protocols/iso14443_3a/iso14443_3a_poller.h>
#include <lib/nfc/protocols/iso14443_3b/iso14443_3b_poller.h>
#include <lib/nfc/protocols/iso14443_4b/iso14443_4b_poller.h>
#include <lib/nfc/protocols/iso15693_3/iso15693_3_poller.h>
#include <lib/nfc/protocols/mf_ultralight/mf_ultralight_poller.h>
#include <lib/nfc/protocols/mf_ultralight/mf_ultralight_poller_sync.h>
#include <lib/one_wire/one_wire_host.h>
#include <lib/subghz/devices/cc1101_int/cc1101_int_interconnect.h>
#include <lib/subghz/devices/devices.h>
#include <lib/subghz/receiver.h>
#include <lib/subghz/subghz_file_encoder_worker.h>
#include <lib/subghz/subghz_keystore.h>
#include <lib/subghz/subghz_tx_rx_worker.h>
#include <lib/subghz/transmitter.h>
#include <lib/toolbox/tar/tar_archive.h>
#include <loader/loader.h>
#include <storage/storage.h>
#include <update_util/int_backup.h>
#include <update_util/update_operation.h>

#include "device.h"
#include "host.h"

static void note_bytes(const char* what, const uint8_t* bytes, size_t size) {
    char text[2 * 24 + 1] = "";
    for(size_t i = 0; i < size && i < 24; i++) {
        snprintf(text + 2 * i, 3, "%02x", bytes[i]);
    }
    note("%s%s", what, text);
}

// What goes on by itself while a command waits for it. Only one thing does at a time.

static struct {
    FuriThread* thread;
    FuriThreadCallback run;
    bool ends;
} work;

static void start_work(FuriThreadCallback run, void* context) {
    furi_check(!work.thread, "two radios at once");
    work.ends = false;
    work.thread = furi_thread_alloc_ex("work", 0, run, context);
    furi_thread_start(work.thread);
}

static void stop_work(void) {
    if(!work.thread) return;
    work.ends = true;
    furi_thread_join(work.thread);
    furi_thread_free(work.thread);
    work.thread = NULL;
}

static bool work_ends(void* context) {
    UNUSED(context);
    return work.ends;
}

// The pins.

#define PIN(number) &(const GpioPin){.port = 0, .pin = number}

const GpioPinRecord gpio_pins[] = {
    {.pin = PIN(0), .name = "PA7", .number = 2, .debug = false},
    {.pin = PIN(1), .name = "PA6", .number = 3, .debug = false},
    {.pin = PIN(2), .name = "PA4", .number = 4, .debug = false},
    {.pin = PIN(3), .name = "PB3", .number = 5, .debug = false},
    {.pin = PIN(4), .name = "PB2", .number = 6, .debug = false},
    {.pin = PIN(5), .name = "PC3", .number = 7, .debug = false},
    {.pin = PIN(6), .name = "PA14", .number = 10, .debug = true},
    {.pin = PIN(7), .name = "PA13", .number = 12, .debug = true},
    {.pin = PIN(8), .name = "PB6", .number = 13, .debug = true},
    {.pin = PIN(9), .name = "PB7", .number = 14, .debug = true},
    {.pin = PIN(10), .name = "PC1", .number = 15, .debug = false},
    {.pin = PIN(11), .name = "PC0", .number = 16, .debug = false},
    {.pin = PIN(12), .name = "PB14", .number = 17, .debug = true},
    {.pin = PIN(13), .name = "PB8", .number = 0, .debug = true},
    {.pin = PIN(14), .name = "PB9", .number = 0, .debug = true},
};
const size_t gpio_pins_count = COUNT_OF(gpio_pins);
const GpioPin gpio_ibutton = {.port = 1};
const GpioPin gpio_cc1101_g0 = {.port = 1};

// One of the pins is an input already, and something holds it high. No other one has a mode yet.
static uint32_t modes[COUNT_OF(gpio_pins)] = {3, 3, LL_GPIO_MODE_INPUT, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3};

uint32_t LL_GPIO_GetPinMode(uint8_t port, uint8_t pin) {
    UNUSED(port);
    return modes[pin];
}

void furi_hal_gpio_init_simple(const GpioPin* pin, GpioMode mode) {
    if(pin->port) return;
    modes[pin->pin] = mode == GpioModeInput ? LL_GPIO_MODE_INPUT : LL_GPIO_MODE_OUTPUT;
    note("%s %s", gpio_pins[pin->pin].name, mode == GpioModeInput ? "Input" : "Output");
}

void furi_hal_gpio_init(const GpioPin* pin, GpioMode mode, GpioPull pull, GpioSpeed speed) {
    UNUSED(pull);
    UNUSED(speed);
    furi_hal_gpio_init_simple(pin, mode);
}

void furi_hal_gpio_write(const GpioPin* pin, bool high) {
    if(pin->port || modes[pin->pin] != LL_GPIO_MODE_OUTPUT) return;
    note("%s %s", gpio_pins[pin->pin].name, high ? "true" : "false");
}

bool furi_hal_gpio_read(const GpioPin* pin) {
    return pin->pin == 2;
}

bool furi_hal_i2c_is_device_ready(const FuriHalI2cBusHandle* handle, uint8_t address, uint32_t timeout) {
    UNUSED(handle);
    UNUSED(timeout);
    return address >> 1 == 0x3C || address >> 1 == 0x68;
}

// The apps.

const FlipperInternalApplication FLIPPER_APPS[] = {{.name = "Sub-GHz"}, {.name = "NFC"}};
const size_t FLIPPER_APPS_COUNT = COUNT_OF(FLIPPER_APPS);
const FlipperExternalApplication FLIPPER_EXTERNAL_APPS[] = {{.name = "Snake Game"}};
const size_t FLIPPER_EXTERNAL_APPS_COUNT = COUNT_OF(FLIPPER_EXTERNAL_APPS);
const FlipperExternalApplication FLIPPER_SETTINGS_APPS[] = {{.name = "Bluetooth"}, {.name = "System"}};
const size_t FLIPPER_SETTINGS_APPS_COUNT = COUNT_OF(FLIPPER_SETTINGS_APPS);

static const char* running;

static const char* find_app(const char* name) {
    static const char* const names[] = {"Sub-GHz", "NFC", "Snake Game", "Bluetooth", "System"};
    for(size_t i = 0; i < COUNT_OF(names); i++) {
        if(strcmp(names[i], name) == 0) return names[i];
    }
    return NULL;
}

LoaderStatus loader_start(Loader* loader, const char* name, const char* args, FuriString* error) {
    UNUSED(loader);
    // As loader.c says both.
    if(running) {
        furi_string_printf(error, "Loader is locked, please close the \"%s\" first", running);
        return LoaderStatusErrorAppStarted;
    }
    running = find_app(name);
    if(!running) {
        furi_string_printf(error, "Application \"%s\" not found", name);
        return LoaderStatusErrorUnknownApp;
    }
    note("open %s [%s]", running, args ? args : "");
    return LoaderStatusOk;
}

bool loader_is_locked(Loader* loader) {
    UNUSED(loader);
    return running;
}

bool loader_get_application_name(Loader* loader, FuriString* name) {
    UNUSED(loader);
    if(running) furi_string_set(name, running);
    return running;
}

// The game does not close by itself, and every app knows one signal.
bool loader_signal(Loader* loader, uint32_t signal, void* arg) {
    UNUSED(loader);
    if(signal != FuriSignalExit) {
        note("signal %u %#x", signal, (unsigned)(uintptr_t)arg);
        return signal == FuriSignalCustom;
    }
    if(strcmp(running, "Snake Game") == 0) return false;
    running = NULL;
    note("close");
    return true;
}

// The keys inside of the chip.

#define KEYS 11

static uint8_t key_slot;
static uint8_t key_iv[16];

bool furi_hal_crypto_enclave_load_key(uint8_t slot, const uint8_t* iv) {
    if(!slot || slot > KEYS) return false;
    key_slot = slot;
    memcpy(key_iv, iv, sizeof(key_iv));
    return true;
}

bool furi_hal_crypto_enclave_unload_key(uint8_t slot) {
    UNUSED(slot);
    return true;
}

bool furi_hal_crypto_encrypt(const uint8_t* input, uint8_t* output, size_t size) {
    if(size % 16) return false;
    for(size_t i = 0; i < size; i++) {
        output[i] = input[i] ^ key_iv[i % 16] ^ key_slot;
    }
    return true;
}

bool furi_hal_crypto_decrypt(const uint8_t* input, uint8_t* output, size_t size) {
    return furi_hal_crypto_encrypt(input, output, size);
}

bool furi_hal_crypto_enclave_store_key(FuriHalCryptoKey* key, uint8_t* slot) {
    UNUSED(key);
    UNUSED(slot);
    furi_crash("nobody keeps a key here");
}

// Bluetooth.

void bt_get_settings(Bt* bt, BtSettings* settings) {
    UNUSED(bt);
    settings->enabled = true;
}

void bt_disconnect(Bt* bt) {
    UNUSED(bt);
}

bool bt_profile_restore_default(Bt* bt) {
    UNUSED(bt);
    return true;
}

void furi_hal_bt_start_advertising(void) {
}

void furi_hal_bt_reinit(void) {
}

bool furi_hal_bt_is_testing_supported(void) {
    return true;
}

void furi_hal_bt_dump_state(FuriString* buffer) {
    // As furi_hal_bt.c says it.
    furi_string_cat_printf(
        buffer,
        "Ret: %d, HCI_Version: %d, HCI_Revision: %d, LMP_PAL_Version: %d, Manufacturer_Name: %d, LMP_PAL_Subversion: %d",
        0,
        12,
        309,
        12,
        48,
        8449);
}

void furi_hal_bt_start_tone_tx(uint8_t channel, uint8_t power) {
    note("send a tone %d %d", channel, power - 0x19);
}

void furi_hal_bt_stop_tone_tx(void) {
    note("the test ends");
}

void furi_hal_bt_start_packet_tx(uint8_t channel, uint8_t pattern, uint8_t datarate) {
    note("send packets %d %d %d", channel, pattern, datarate);
}

void furi_hal_bt_start_packet_rx(uint8_t channel, uint8_t datarate) {
    note("hear packets %d %d", channel, datarate);
}

uint16_t furi_hal_bt_stop_packet_test(void) {
    note("the test ends");
    return 1200;
}

uint32_t furi_hal_bt_get_transmitted_packets(void) {
    return 1200;
}

float furi_hal_bt_get_rssi(void) {
    return -47.5f;
}

// The iButton contacts.

struct OneWireHost {
    size_t next;
};

OneWireHost* onewire_host_alloc(const GpioPin* pin) {
    furi_check(pin == &gpio_ibutton);
    return malloc(sizeof(OneWireHost));
}

void onewire_host_free(OneWireHost* host) {
    free(host);
}

void onewire_host_start(OneWireHost* host) {
    UNUSED(host);
}

void onewire_host_reset_search(OneWireHost* host) {
    host->next = 0;
}

bool onewire_host_search(OneWireHost* host, uint8_t* address, OneWireHostSearchMode mode) {
    UNUSED(mode);
    static const uint8_t addresses[][8] = {
        {0x01, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x93},
        {0x28, 0xFF, 0x64, 0x1E, 0x82, 0x16, 0x03, 0x0A},
    };
    if(host->next == COUNT_OF(addresses)) return false;
    memcpy(address, addresses[host->next++], 8);
    return true;
}

struct iButtonWorker {
    iButtonProtocols* protocols;
    iButtonWorkerReadCallback read;
    iButtonWorkerWriteCallback written;
    void* context;
};

iButtonWorker* ibutton_worker_alloc(iButtonProtocols* protocols) {
    iButtonWorker* worker = malloc(sizeof(iButtonWorker));
    worker->protocols = protocols;
    return worker;
}

void ibutton_worker_free(iButtonWorker* worker) {
    free(worker);
}

void ibutton_worker_start_thread(iButtonWorker* worker) {
    UNUSED(worker);
}

void ibutton_worker_stop_thread(iButtonWorker* worker) {
    UNUSED(worker);
}

void ibutton_worker_stop(iButtonWorker* worker) {
    UNUSED(worker);
}

void ibutton_worker_read_set_callback(iButtonWorker* worker, iButtonWorkerReadCallback callback, void* context) {
    worker->read = callback;
    worker->context = context;
}

void ibutton_worker_read_start(iButtonWorker* worker, iButtonKey* key) {
    ibutton_key_set_protocol_id(key, ibutton_protocols_get_id_by_name(worker->protocols, "DS1990"));
    iButtonEditableData data;
    ibutton_protocols_get_editable_data(worker->protocols, key, &data);
    memcpy(data.ptr, (uint8_t[]){0x01, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x93}, data.size);
    worker->read(worker->context);
}

static void note_key(const char* what, iButtonWorker* worker, iButtonKey* key) {
    note("%s %s", what, ibutton_protocols_get_name(worker->protocols, ibutton_key_get_protocol_id(key)));
    iButtonEditableData data;
    ibutton_protocols_get_editable_data(worker->protocols, key, &data);
    note_bytes("key ", data.ptr, data.size);
}

void ibutton_worker_write_set_callback(iButtonWorker* worker, iButtonWorkerWriteCallback callback, void* context) {
    worker->written = callback;
    worker->context = context;
}

// The second letter of a key says what the blank does with it.
void ibutton_worker_write_id_start(iButtonWorker* worker, iButtonKey* key) {
    note_key("write", worker, key);
    iButtonEditableData data;
    ibutton_protocols_get_editable_data(worker->protocols, key, &data);
    if(data.ptr[1] == 0xAA) return;
    worker->written(
        worker->context, data.ptr[1] == 0xBB ? iButtonWorkerWriteCannotWrite : iButtonWorkerWriteOK);
}

void ibutton_worker_emulate_start(iButtonWorker* worker, iButtonKey* key) {
    note_key("emulate", worker, key);
}

// The coil for tags.

struct LFRFIDWorker {
    ProtocolDict* dict;
};

static const uint8_t tag[] = {0x12, 0x34, 0x56, 0x78, 0x9A};

LFRFIDWorker* lfrfid_worker_alloc(ProtocolDict* dict) {
    LFRFIDWorker* worker = malloc(sizeof(LFRFIDWorker));
    worker->dict = dict;
    return worker;
}

void lfrfid_worker_free(LFRFIDWorker* worker) {
    free(worker);
}

void lfrfid_worker_start_thread(LFRFIDWorker* worker) {
    UNUSED(worker);
}

void lfrfid_worker_stop_thread(LFRFIDWorker* worker) {
    UNUSED(worker);
}

void lfrfid_worker_stop(LFRFIDWorker* worker) {
    UNUSED(worker);
}

void lfrfid_worker_read_start(
    LFRFIDWorker* worker,
    LFRFIDWorkerReadType type,
    LFRFIDWorkerReadCallback callback,
    void* context) {
    if(type == LFRFIDWorkerReadTypePSKOnly) return;
    protocol_dict_set_data(worker->dict, LFRFIDProtocolEM4100, tag, sizeof(tag));
    callback(LFRFIDWorkerReadDone, LFRFIDProtocolEM4100, context);
}

static void note_tag(const char* what, LFRFIDWorker* worker, LFRFIDProtocol protocol) {
    note("%s %s", what, protocol_dict_get_name(worker->dict, protocol));
    uint8_t data[32];
    size_t size = protocol_dict_get_data_size(worker->dict, protocol);
    protocol_dict_get_data(worker->dict, protocol, data, size);
    note_bytes("tag ", data, size);
}

// There is no blank for a Viking, and the one that is there does not take an AWID.
void lfrfid_worker_write_start(
    LFRFIDWorker* worker,
    LFRFIDProtocol protocol,
    LFRFIDWorkerWriteCallback callback,
    void* context) {
    note_tag("write", worker, protocol);
    callback(
        protocol == LFRFIDProtocolViking ? LFRFIDWorkerWriteProtocolCannotBeWritten :
        protocol == LFRFIDProtocolAwid   ? LFRFIDWorkerWriteFobCannotBeWritten :
                                           LFRFIDWorkerWriteOK,
        context);
}

void lfrfid_worker_emulate_start(LFRFIDWorker* worker, LFRFIDProtocol protocol) {
    note_tag("emulate", worker, protocol);
}

void lfrfid_worker_read_raw_start(
    LFRFIDWorker* worker,
    const char* path,
    LFRFIDWorkerReadType type,
    LFRFIDWorkerReadRawCallback callback,
    void* context) {
    UNUSED(worker);
    note("read pulses %s %s", type == LFRFIDWorkerReadTypePSKOnly ? "Psk" : "Ask", path);
    if(strstr(path, "bad")) callback(LFRFIDWorkerReadRawFileError, context);
    if(strstr(path, "slow")) callback(LFRFIDWorkerReadRawOverrun, context);
}

void lfrfid_worker_emulate_raw_start(
    LFRFIDWorker* worker,
    const char* path,
    LFRFIDWorkerEmulateRawCallback callback,
    void* context) {
    UNUSED(worker);
    note("send pulses %s", path);
    if(strstr(path, "bad")) callback(LFRFIDWorkerEmulateRawFileError, context);
    if(strstr(path, "slow")) callback(LFRFIDWorkerEmulateRawOverrun, context);
}

// One pulse is enough to know a tag.
ProtocolId protocol_dict_decoders_feed(ProtocolDict* dict, bool level, uint32_t duration) {
    if(!level || duration != 100) return PROTOCOL_NO;
    protocol_dict_set_data(dict, LFRFIDProtocolEM4100, tag, sizeof(tag));
    return LFRFIDProtocolEM4100;
}

// The eye and the diode.

struct InfraredWorkerSignal {
    bool is_decoded;
    InfraredMessage message;
};

static const uint32_t pulses[] = {9000, 4500, 560, 1690, 560, 40000, 560};

struct InfraredWorker {
    bool decodes;
    InfraredWorkerReceivedSignalCallback received;
    void* context;
};

bool furi_hal_infrared_is_busy(void) {
    return false;
}

InfraredWorker* infrared_worker_alloc(void) {
    return malloc(sizeof(InfraredWorker));
}

void infrared_worker_free(InfraredWorker* worker) {
    free(worker);
}

void infrared_worker_rx_enable_signal_decoding(InfraredWorker* worker, bool enable) {
    worker->decodes = enable;
}

void infrared_worker_rx_set_received_signal_callback(
    InfraredWorker* worker,
    InfraredWorkerReceivedSignalCallback callback,
    void* context) {
    worker->received = callback;
    worker->context = context;
}

static int32_t see_light(void* context) {
    InfraredWorker* worker = context;
    if(host_wait(work_ends, NULL, 100)) return 0;
    if(worker->decodes) {
        InfraredWorkerSignal known = {true, {InfraredProtocolNEC, 0x04, 0x08, false}};
        worker->received(worker->context, &known);
        known.message.repeat = true;
        worker->received(worker->context, &known);
    }
    InfraredWorkerSignal unknown = {.is_decoded = false};
    worker->received(worker->context, &unknown);
    return 0;
}

void infrared_worker_rx_start(InfraredWorker* worker) {
    start_work(see_light, worker);
}

void infrared_worker_rx_stop(InfraredWorker* worker) {
    UNUSED(worker);
    stop_work();
}

bool infrared_worker_signal_is_decoded(const InfraredWorkerSignal* signal) {
    return signal->is_decoded;
}

const InfraredMessage* infrared_worker_get_decoded_signal(const InfraredWorkerSignal* signal) {
    return &signal->message;
}

void infrared_worker_get_raw_signal(const InfraredWorkerSignal* signal, const uint32_t** timings, size_t* count) {
    UNUSED(signal);
    *timings = pulses;
    *count = COUNT_OF(pulses);
}

void infrared_signal_transmit(const InfraredSignal* signal) {
    if(infrared_signal_is_raw(signal)) {
        const InfraredRawSignal* raw = infrared_signal_get_raw_signal(signal);
        uint32_t sum = 0;
        for(size_t i = 0; i < raw->timings_size; i++) {
            sum += raw->timings[i];
        }
        int duty = (int)(raw->duty_cycle * 100 + 0.5f);
        note("send light %u %d %zu %u", raw->frequency, duty, raw->timings_size, sum);
    } else {
        const InfraredMessage* message = infrared_signal_get_message(signal);
        note(
            "send %s %#x %#x",
            infrared_get_protocol_name(message->protocol),
            message->address,
            message->command);
    }
}

// The radio for remotes. The one on the pins is there too. It may not send above 800 MHz, and is always a little lower
// than it was asked to be.

#define MAY_SEND_UNTIL 800000000
#define LOWER          43
#define STRENGTH       -63.5f
#define TIME_TO_SEND   500
// Here somebody else sends without an end, and no chat starts.
#define NOISY          434420000

static const char* const radios[] = {SUBGHZ_DEVICE_CC1101_INT_NAME, SUBGHZ_DEVICE_CC1101_EXT_NAME};
static uint32_t frequency_set;
static uint32_t sending_since;
static char loaded[48];

void subghz_devices_init(void) {
}

void subghz_devices_deinit(void) {
}

const SubGhzDevice* subghz_devices_get_by_name(const char* name) {
    for(size_t i = 0; i < COUNT_OF(radios); i++) {
        if(strcmp(radios[i], name) == 0) return (const SubGhzDevice*)&radios[i];
    }
    return NULL;
}

const char* subghz_devices_get_name(const SubGhzDevice* device) {
    return *(const char* const*)device;
}

static bool is_inside(const SubGhzDevice* device) {
    return (const char* const*)device == radios;
}

bool subghz_devices_begin(const SubGhzDevice* device) {
    UNUSED(device);
    return true;
}

void subghz_devices_end(const SubGhzDevice* device) {
    UNUSED(device);
}

bool subghz_devices_is_connect(const SubGhzDevice* device) {
    UNUSED(device);
    return true;
}

void subghz_devices_reset(const SubGhzDevice* device) {
    UNUSED(device);
}

void subghz_devices_sleep(const SubGhzDevice* device) {
    UNUSED(device);
}

void subghz_devices_load_preset(const SubGhzDevice* device, FuriHalSubGhzPreset preset, uint8_t* data) {
    UNUSED(device);
    UNUSED(preset);
    UNUSED(data);
}

// As furi_hal_subghz.c has them.
bool furi_hal_subghz_is_frequency_valid(uint32_t value) {
    return (value >= 281000000 && value <= 361000000) || (value >= 378000000 && value <= 481000000) ||
           (value >= 749000000 && value <= 962000000);
}

bool subghz_devices_is_frequency_valid(const SubGhzDevice* device, uint32_t frequency) {
    UNUSED(device);
    return furi_hal_subghz_is_frequency_valid(frequency);
}

uint32_t subghz_devices_set_frequency(const SubGhzDevice* device, uint32_t frequency) {
    UNUSED(device);
    frequency_set = frequency;
    return frequency - LOWER;
}

bool subghz_devices_start_async_tx(const SubGhzDevice* device, void* callback, void* context) {
    UNUSED(callback);
    UNUSED(context);
    if(frequency_set > MAY_SEND_UNTIL) return false;
    note("send %s %u %s", is_inside(device) ? "Inside" : "Outside", frequency_set, loaded);
    sending_since = furi_get_tick();
    return true;
}

bool subghz_devices_is_async_complete_tx(const SubGhzDevice* device) {
    UNUSED(device);
    return furi_get_tick() - sending_since >= TIME_TO_SEND;
}

void subghz_devices_stop_async_tx(const SubGhzDevice* device) {
    UNUSED(device);
}

// A remote is pressed near it, and its last pulse is enough to know which one.
static const struct {
    bool level;
    uint32_t duration;
} pressed[] = {{true, 400}, {false, 800}, {true, 1234}};

static FuriHalSubGhzCaptureCallback captured;

static int32_t hear_remote(void* context) {
    if(host_wait(work_ends, NULL, 100)) return 0;
    if(frequency_set == NOISY) {
        // More than a command has room for, and none of them says anything.
        for(size_t i = 0; i < 1100; i++) {
            captured(i % 2 == 0, 50, context);
        }
        if(host_wait(work_ends, NULL, 100)) return 0;
        // What comes after what was lost only says that there was more.
        captured(false, 50, context);
    }
    for(size_t i = 0; i < COUNT_OF(pressed); i++) {
        captured(pressed[i].level, pressed[i].duration, context);
    }
    return 0;
}

void subghz_devices_start_async_rx(const SubGhzDevice* device, void* callback, void* context) {
    UNUSED(device);
    captured = callback;
    start_work(hear_remote, context);
}

void subghz_devices_stop_async_rx(const SubGhzDevice* device) {
    UNUSED(device);
    stop_work();
}

static SubGhzReceiverCallback decoded;
static void* decoded_context;

void subghz_receiver_set_filter(SubGhzReceiver* receiver, SubGhzProtocolFlag filter) {
    UNUSED(receiver);
    UNUSED(filter);
}

void subghz_receiver_set_rx_callback(SubGhzReceiver* receiver, SubGhzReceiverCallback callback, void* context) {
    UNUSED(receiver);
    decoded = callback;
    decoded_context = context;
}

void subghz_receiver_decode(SubGhzReceiver* receiver, bool level, uint32_t duration) {
    if(level && duration == 1234) decoded(receiver, NULL, decoded_context);
}

void subghz_receiver_reset(SubGhzReceiver* receiver) {
    UNUSED(receiver);
}

bool subghz_protocol_decoder_base_get_string(SubGhzProtocolDecoderBase* decoder, FuriString* output) {
    UNUSED(decoder);
    furi_string_set(output, "Princeton 24bit\r\nKey:0x0074BADE\r\nTe:403us\r\n");
    return true;
}

bool subghz_environment_load_keystore(SubGhzEnvironment* environment, const char* path) {
    UNUSED(environment);
    return strcmp(path, SUBGHZ_KEYSTORE_DIR_NAME) == 0;
}

// The commands ask the real one for the names, which starts a decoder for each protocol. Nobody reads what they need.
struct SubGhzFileEncoderWorker {
    size_t next;
};

SubGhzFileEncoderWorker* subghz_file_encoder_worker_alloc(void) {
    return malloc(sizeof(SubGhzFileEncoderWorker));
}

void subghz_file_encoder_worker_free(SubGhzFileEncoderWorker* worker) {
    free(worker);
}

bool subghz_file_encoder_worker_start(SubGhzFileEncoderWorker* worker, const char* path, const char* radio) {
    UNUSED(worker);
    UNUSED(path);
    UNUSED(radio);
    return true;
}

LevelDuration subghz_file_encoder_worker_get_level_duration(void* context) {
    SubGhzFileEncoderWorker* worker = context;
    if(worker->next == COUNT_OF(pressed)) return level_duration_reset();
    size_t i = worker->next++;
    return level_duration_make(pressed[i].level, pressed[i].duration);
}

bool subghz_file_encoder_worker_is_running(SubGhzFileEncoderWorker* worker) {
    UNUSED(worker);
    return false;
}

void subghz_file_encoder_worker_stop(SubGhzFileEncoderWorker* worker) {
    UNUSED(worker);
}

struct SubGhzTransmitter {
    bool is_raw;
};

SubGhzTransmitter* subghz_transmitter_alloc_init(SubGhzEnvironment* environment, const char* name) {
    UNUSED(environment);
    bool is_raw = strcmp(name, "RAW") == 0;
    if(!is_raw && strcmp(name, "Princeton") != 0) return NULL;
    SubGhzTransmitter* transmitter = malloc(sizeof(SubGhzTransmitter));
    transmitter->is_raw = is_raw;
    return transmitter;
}

void subghz_transmitter_free(SubGhzTransmitter* transmitter) {
    free(transmitter);
}

SubGhzProtocolStatus subghz_transmitter_deserialize(SubGhzTransmitter* transmitter, FlipperFormat* format) {
    if(transmitter->is_raw) {
        strcpy(loaded, "RAW");
        return SubGhzProtocolStatusOk;
    }
    uint8_t key[8];
    uint32_t te, repeat;
    flipper_format_rewind(format);
    bool is_whole = flipper_format_read_hex(format, "Key", key, sizeof(key)) &&
                    flipper_format_read_uint32(format, "TE", &te, 1) &&
                    flipper_format_read_uint32(format, "Repeat", &repeat, 1);
    if(!is_whole) return SubGhzProtocolStatusErrorParserOthers;
    snprintf(loaded, sizeof(loaded), "%02x%02x%02x %u %u", key[5], key[6], key[7], te, repeat);
    return SubGhzProtocolStatusOk;
}

bool subghz_transmitter_stop(SubGhzTransmitter* transmitter) {
    UNUSED(transmitter);
    return true;
}

LevelDuration subghz_transmitter_yield(void* context) {
    UNUSED(context);
    return level_duration_reset();
}

void subghz_protocol_raw_gen_fff_data(FlipperFormat* format, const char* path, const char* radio) {
    UNUSED(format);
    UNUSED(path);
    UNUSED(radio);
}

void furi_hal_subghz_reset(void) {
}

void furi_hal_subghz_sleep(void) {
}

void furi_hal_subghz_rx(void) {
}

bool furi_hal_subghz_tx(void) {
    if(frequency_set > MAY_SEND_UNTIL) return false;
    note("send a wave %u", frequency_set);
    return true;
}

void furi_hal_subghz_set_path(FuriHalSubGhzPath path) {
    UNUSED(path);
}

uint32_t furi_hal_subghz_set_frequency_and_path(uint32_t value) {
    frequency_set = value;
    return value - LOWER;
}

void furi_hal_subghz_load_custom_preset(const uint8_t* data) {
    UNUSED(data);
}

void furi_hal_subghz_start_async_rx(FuriHalSubGhzCaptureCallback callback, void* context) {
    captured = callback;
    start_work(hear_remote, context);
}

void furi_hal_subghz_stop_async_rx(void) {
    stop_work();
}

float furi_hal_subghz_get_rssi(void) {
    return STRENGTH;
}

void furi_hal_power_suppress_charge_enter(void) {
}

void furi_hal_power_suppress_charge_exit(void) {
}

bool furi_hal_region_is_frequency_allowed(uint32_t frequency) {
    return frequency <= MAY_SEND_UNTIL;
}

bool subghz_keystore_load(SubGhzKeystore* keystore, const char* path) {
    UNUSED(keystore);
    note("read keys %s", path);
    return !strstr(path, "bad");
}

bool subghz_keystore_save(SubGhzKeystore* keystore, const char* path, uint8_t* iv) {
    UNUSED(keystore);
    note("write keys %s", path);
    note_bytes("iv ", iv, 16);
    return !strstr(path, "bad");
}

bool subghz_keystore_raw_encrypted_save(const char* from, const char* to, uint8_t* iv) {
    note("encrypt %s %s", from, to);
    note_bytes("iv ", iv, 16);
    return !strstr(from, "bad");
}

// Someone else is in the chat, and answers each line that has a word in it.
struct SubGhzTxRxWorker {
    bool is_running;
    size_t heard;
    size_t next;
    SubGhzTxRxWorkerCallbackHaveRead have_read;
    void* context;
};

static const char answer[] = "\033[0;33mBorsuk\033[0m: hello\r\n";

SubGhzTxRxWorker* subghz_tx_rx_worker_alloc(void) {
    return malloc(sizeof(SubGhzTxRxWorker));
}

void subghz_tx_rx_worker_free(SubGhzTxRxWorker* worker) {
    free(worker);
}

static bool has_question(void* context) {
    SubGhzTxRxWorker* worker = context;
    return work.ends || worker->heard;
}

static int32_t talk(void* context) {
    SubGhzTxRxWorker* worker = context;
    while(host_wait(has_question, worker, FuriWaitForever) && !work.ends) {
        worker->heard--;
        if(host_wait(work_ends, NULL, 100)) break;
        worker->next = 0;
        worker->have_read(worker->context);
    }
    return 0;
}

bool subghz_tx_rx_worker_start(SubGhzTxRxWorker* worker, const SubGhzDevice* device, uint32_t frequency) {
    UNUSED(device);
    if(frequency == NOISY) return false;
    worker->is_running = true;
    worker->next = strlen(answer);
    start_work(talk, worker);
    return true;
}

void subghz_tx_rx_worker_stop(SubGhzTxRxWorker* worker) {
    worker->is_running = false;
    stop_work();
}

bool subghz_tx_rx_worker_is_running(SubGhzTxRxWorker* worker) {
    return worker->is_running;
}

void subghz_tx_rx_worker_set_callback_have_read(
    SubGhzTxRxWorker* worker,
    SubGhzTxRxWorkerCallbackHaveRead callback,
    void* context) {
    worker->have_read = callback;
    worker->context = context;
}

bool subghz_tx_rx_worker_write(SubGhzTxRxWorker* worker, uint8_t* data, size_t size) {
    // Without its colors and the end of the line.
    note("say %.*s", (int)size - 2, data);
    if(memchr(data, ':', size)) worker->heard++;
    return true;
}

size_t subghz_tx_rx_worker_available(SubGhzTxRxWorker* worker) {
    return strlen(answer) - worker->next;
}

size_t subghz_tx_rx_worker_read(SubGhzTxRxWorker* worker, uint8_t* data, size_t size) {
    size_t part = MIN(size, subghz_tx_rx_worker_available(worker));
    memcpy(data, answer + worker->next, part);
    worker->next += part;
    return part;
}

// The antenna for cards, with a different card for each way to ask.

Nfc* nfc_alloc(void) {
    return malloc(1);
}

void nfc_free(Nfc* nfc) {
    free(nfc);
}

FuriHalNfcError furi_hal_nfc_low_power_mode_stop(void) {
    return FuriHalNfcErrorNone;
}

FuriHalNfcError furi_hal_nfc_low_power_mode_start(void) {
    note("the field is off");
    return FuriHalNfcErrorNone;
}

FuriHalNfcError furi_hal_nfc_poller_field_on(void) {
    note("the field is on");
    return FuriHalNfcErrorNone;
}

struct NfcScanner {
    NfcScannerCallback callback;
    void* context;
};

NfcScanner* nfc_scanner_alloc(Nfc* nfc) {
    UNUSED(nfc);
    return malloc(sizeof(NfcScanner));
}

void nfc_scanner_free(NfcScanner* scanner) {
    free(scanner);
}

static int32_t scan(void* context) {
    NfcScanner* scanner = context;
    if(host_wait(work_ends, NULL, 100)) return 0;
    NfcProtocol found[] = {NfcProtocolMfUltralight, NfcProtocolMfDesfire};
    NfcScannerEvent event = {NfcScannerEventTypeDetected, {COUNT_OF(found), found}};
    scanner->callback(event, scanner->context);
    return 0;
}

void nfc_scanner_start(NfcScanner* scanner, NfcScannerCallback callback, void* context) {
    scanner->callback = callback;
    scanner->context = context;
    start_work(scan, scanner);
}

void nfc_scanner_stop(NfcScanner* scanner) {
    UNUSED(scanner);
    stop_work();
}

static MfUltralightData* ultralight;

static void fill_ultralight(void) {
    if(ultralight) return;
    ultralight = mf_ultralight_alloc();
    *ultralight->iso14443_3a_data = (Iso14443_3aData){
        .uid = {0x04, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66},
        .uid_len = 7,
        .atqa = {0x44, 0x00},
        .sak = 0x00,
    };
    ultralight->type = MfUltralightTypeNTAG213;
    ultralight->version = (MfUltralightVersion){0x00, 0x04, 0x04, 0x02, 0x01, 0x00, 0x0F, 0x03};
    for(size_t i = 0; i < sizeof(ultralight->signature.data); i++) {
        ultralight->signature.data[i] = i * 7;
    }
    ultralight->counter[2].counter = 5;
    for(size_t i = 0; i < MF_ULTRALIGHT_TEARING_FLAG_NUM; i++) {
        ultralight->tearing_flag[i].data = MF_ULTRALIGHT_TEARING_FLAG_DEFAULT;
    }
    static const MfUltralightPage first[] = {
        {{0x04, 0x11, 0x22, 0xBF}},
        {{0x33, 0x44, 0x55, 0x66}},
        {{0x44, 0x48, 0x00, 0x00}},
        {{0xE1, 0x10, 0x12, 0x00}},
        {{0x03, 0x00, 0xFE, 0x00}},
    };
    memcpy(ultralight->page, first, sizeof(first));
    ultralight->pages_read = 41;
    ultralight->pages_total = 45;
}

struct NfcPoller {
    // The commands find this one at the start of what they talk to.
    Nfc* nfc;
    NfcProtocol protocol;
    NfcGenericCallback callback;
    NfcGenericCallbackEx callback_ex;
    void* context;
};

NfcPoller* nfc_poller_alloc(Nfc* nfc, NfcProtocol protocol) {
    NfcPoller* poller = malloc(sizeof(NfcPoller));
    poller->nfc = nfc;
    poller->protocol = protocol;
    return poller;
}

void nfc_poller_free(NfcPoller* poller) {
    free(poller);
}

static int32_t poll(void* context) {
    NfcPoller* poller = context;
    if(poller->callback_ex) {
        NfcEvent ready = {.type = NfcEventTypePollerReady};
        while(poller->callback_ex((NfcGenericEventEx){poller, &ready}, poller->context) != NfcCommandStop) {
        }
        return 0;
    }
    MfUltralightPollerEvent read = {.type = MfUltralightPollerEventTypeReadSuccess};
    Iso14443_4bPollerEvent ready = {.type = Iso14443_4bPollerEventTypeReady};
    NfcGenericEvent event = {poller->protocol, poller, NULL};
    if(poller->protocol == NfcProtocolMfUltralight) event.event_data = &read;
    if(poller->protocol == NfcProtocolIso14443_4b) event.event_data = &ready;
    if(event.event_data) {
        while(poller->callback(event, poller->context) != NfcCommandStop) {
        }
    } else {
        host_wait(work_ends, NULL, FuriWaitForever);
    }
    return 0;
}

void nfc_poller_start(NfcPoller* poller, NfcGenericCallback callback, void* context) {
    poller->callback = callback;
    poller->context = context;
    start_work(poll, poller);
}

void nfc_poller_start_ex(NfcPoller* poller, NfcGenericCallbackEx callback, void* context) {
    poller->callback_ex = callback;
    poller->context = context;
    start_work(poll, poller);
}

void nfc_poller_stop(NfcPoller* poller) {
    UNUSED(poller);
    stop_work();
}

bool nfc_poller_detect(NfcPoller* poller) {
    return poller->protocol == NfcProtocolIso14443_4b;
}

const NfcDeviceData* nfc_poller_get_data(const NfcPoller* poller) {
    UNUSED(poller);
    fill_ultralight();
    return ultralight;
}

Iso14443_3aError iso14443_3a_poller_activate(Iso14443_3aPoller* poller, Iso14443_3aData* data) {
    UNUSED(poller);
    fill_ultralight();
    *data = *ultralight->iso14443_3a_data;
    return Iso14443_3aErrorNone;
}

Iso14443_3aError
    iso14443_3a_poller_txrx(Iso14443_3aPoller* poller, const BitBuffer* tx, BitBuffer* rx, uint32_t fwt) {
    UNUSED(poller);
    UNUSED(tx);
    note("wait %u", fwt);
    bit_buffer_copy_bytes(rx, ultralight->page[0].data, 16);
    return Iso14443_3aErrorNone;
}

Iso14443_3bError iso14443_3b_poller_activate(Iso14443_3bPoller* poller, Iso14443_3bData* data) {
    UNUSED(poller);
    UNUSED(data);
    return Iso14443_3bErrorNotPresent;
}

Iso15693_3Error iso15693_3_poller_inventory(Iso15693_3Poller* poller, uint8_t* uid) {
    UNUSED(poller);
    memcpy(uid, (uint8_t[]){0xE0, 0x04, 0x01, 0x50, 0x12, 0x34, 0x56, 0x78}, 8);
    return Iso15693_3ErrorNone;
}

FelicaError felica_poller_activate(FelicaPoller* poller, FelicaData* data) {
    UNUSED(poller);
    memcpy(data->idm.data, (uint8_t[]){0x01, 0x2E, 0x3D, 0x4C, 0x5B, 0x6A, 0x79, 0x88}, FELICA_IDM_SIZE);
    memcpy(data->pmm.data, (uint8_t[]){0x03, 0x01, 0x4B, 0x02, 0x4F, 0x49, 0x93, 0xFF}, FELICA_PMM_SIZE);
    return FelicaErrorNone;
}

// Only a FeliCa answers here, with a check that is wrong.
NfcError nfc_poller_trx(Nfc* nfc, const BitBuffer* tx, BitBuffer* rx, uint32_t fwt) {
    UNUSED(nfc);
    note("wait %u", fwt);
    if(bit_buffer_get_byte(tx, 0) != 0x06) return NfcErrorTimeout;
    bit_buffer_copy_bytes(rx, (uint8_t[]){0x04, 0x01, 0x00, 0x00}, 4);
    return NfcErrorNone;
}

Iso14443_4bError iso14443_4b_poller_send_block(Iso14443_4bPoller* poller, const BitBuffer* tx, BitBuffer* rx) {
    UNUSED(poller);
    note_bytes("send ", bit_buffer_get_data(tx), bit_buffer_get_size_bytes(tx));
    if(bit_buffer_get_byte(tx, 0) != 0x00) return Iso14443_4bErrorTimeout;
    bit_buffer_copy_bytes(rx, (uint8_t[]){0x90, 0x00}, 2);
    return Iso14443_4bErrorNone;
}

MfUltralightError mf_ultralight_poller_sync_read_card(
    Nfc* nfc,
    MfUltralightData* data,
    const MfUltralightPollerAuthContext* key) {
    UNUSED(nfc);
    UNUSED(key);
    fill_ultralight();
    mf_ultralight_copy(data, ultralight);
    return MfUltralightErrorNone;
}

// The last pages of a card want a password, and after them there is nothing.
static MfUltralightError reach(uint16_t page) {
    fill_ultralight();
    return page < ultralight->pages_read  ? MfUltralightErrorNone :
           page < ultralight->pages_total ? MfUltralightErrorAuth :
                                            MfUltralightErrorProtocol;
}

MfUltralightError mf_ultralight_poller_sync_read_page(Nfc* nfc, uint16_t page, MfUltralightPage* data) {
    UNUSED(nfc);
    MfUltralightError error = reach(page);
    if(error == MfUltralightErrorNone) *data = ultralight->page[page];
    return error;
}

MfUltralightError mf_ultralight_poller_sync_write_page(Nfc* nfc, uint16_t page, MfUltralightPage* data) {
    UNUSED(nfc);
    MfUltralightError error = reach(page);
    if(error == MfUltralightErrorNone) {
        note("write page %d", page);
        note_bytes("page ", data->data, sizeof(data->data));
    }
    return error;
}

struct NfcListener {
    NfcProtocol protocol;
};

NfcListener* nfc_listener_alloc(Nfc* nfc, NfcProtocol protocol, const NfcDeviceData* data) {
    UNUSED(nfc);
    UNUSED(data);
    NfcListener* listener = malloc(sizeof(NfcListener));
    listener->protocol = protocol;
    return listener;
}

void nfc_listener_free(NfcListener* listener) {
    free(listener);
}

void nfc_listener_start(NfcListener* listener, NfcGenericCallback callback, void* context) {
    UNUSED(listener);
    UNUSED(callback);
    UNUSED(context);
    note("emulate the card");
}

void nfc_listener_stop(NfcListener* listener) {
    UNUSED(listener);
}

// Of the cards that no command here reads.
void* mf_classic_key_cache_alloc(void);
void mf_classic_key_cache_free(void* cache);

void* mf_classic_key_cache_alloc(void) {
    return NULL;
}

void mf_classic_key_cache_free(void* cache) {
    UNUSED(cache);
}

// A new firmware, and what a person set.

UpdatePrepareResult update_operation_prepare(const char* path) {
    note("check %s", path);
    return strstr(path, "bad") ? UpdatePrepareResultManifestInvalid : UpdatePrepareResultOK;
}

const char* update_operation_describe_preparation_result(const UpdatePrepareResult value) {
    furi_check(value == UpdatePrepareResultManifestInvalid);
    // As update_operation.c says it.
    return "Invalid manifest data";
}

void furi_hal_power_reset(void) {
    note("restart into the update");
    host_end_thread();
}

bool int_backup_create(Storage* storage, const char* path) {
    UNUSED(storage);
    note("keep %s", path);
    return !strstr(path, "bad");
}

bool int_backup_unpack(Storage* storage, const char* path) {
    UNUSED(storage);
    note("take %s", path);
    return !strstr(path, "bad");
}

// An archive here is a text with what is in it. A folder ends with a stroke, and `!` is where it is broken.
struct TarArchive {
    File* file;
    tar_unpack_file_cb callback;
    void* context;
};

TarOpenMode tar_archive_get_mode_for_path(const char* path) {
    UNUSED(path);
    return TarOpenModeRead;
}

TarArchive* tar_archive_alloc(Storage* storage) {
    TarArchive* archive = malloc(sizeof(TarArchive));
    archive->file = storage_file_alloc(storage);
    return archive;
}

void tar_archive_free(TarArchive* archive) {
    storage_file_free(archive->file);
    free(archive);
}

bool tar_archive_open(TarArchive* archive, const char* path, TarOpenMode mode) {
    UNUSED(mode);
    return storage_file_open(archive->file, path, FSAM_READ, FSOM_OPEN_EXISTING);
}

void tar_archive_set_file_callback(TarArchive* archive, tar_unpack_file_cb callback, void* context) {
    archive->callback = callback;
    archive->context = context;
}

bool tar_archive_unpack_to(TarArchive* archive, const char* destination, TarArchiveNameConverter converter) {
    UNUSED(destination);
    UNUSED(converter);
    char names[256] = "";
    storage_file_read(archive->file, names, sizeof(names) - 1);
    for(char* name = strtok(names, "\r\n"); name; name = strtok(NULL, "\r\n")) {
        if(strcmp(name, "!") == 0) return false;
        size_t length = strlen(name);
        bool is_folder = name[length - 1] == '/';
        if(is_folder) name[length - 1] = '\0';
        archive->callback(name, is_folder, archive->context);
    }
    return true;
}
