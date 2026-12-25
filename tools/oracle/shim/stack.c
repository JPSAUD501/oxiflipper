// SPDX-License-Identifier: GPL-3.0-only
#include "stack.h"

#include <furi.h>

#include "app_common.h"
#include <ble/ble.h>
#include <furi_ble/event_dispatcher.h>
#include <furi_hal.h>
#include <interface/patterns/ble_thread/shci/shci.h>
#include <stdarg.h>
#include <stdio.h>

#include "../src/oracle.h"
#include "computer.h"

#define LINES_CAPACITY  256
#define VALUES_CAPACITY 32
#define UUID_TEXT       40
#define HID_INFORMATION "2A4A"
#define SESSION         "19ed82ae-ed21-4c9d-4145-228e64fe0000"

typedef struct {
    uint16_t handle;
    char uuid[UUID_TEXT];
    /** Of the descriptor that says which report of a keyboard it is, or zero. */
    uint8_t report;
    uint8_t size;
    uint8_t bytes[UINT8_MAX];
} Characteristic;

static char* lines[LINES_CAPACITY];
static size_t lines_count;
static Characteristic characteristics[VALUES_CAPACITY];
static size_t characteristics_count;
static uint16_t next_handle = 1;

static void add(char* line) {
    furi_check(lines_count < LINES_CAPACITY);
    lines[lines_count++] = line;
}

void stack_note(const char* format, ...) {
    char* line;
    va_list args;
    va_start(args, format);
    if(vasprintf(&line, format, args) < 0) refuse("no memory for a line");
    va_end(args);
    add(line);
}

void stack_forget_lines(void) {
    lines_count = 0;
}

void stack_put_lines(const char* key) {
    open_list(key);
    for(size_t i = 0; i < lines_count; i++) {
        put_text(NULL, lines[i]);
    }
    close_list();
}

static const char* hex(const void* bytes, size_t size) {
    static char text[2 * UINT8_MAX + 1];
    for(size_t i = 0; i < size; i++) {
        sprintf(&text[2 * i], "%02X", ((const uint8_t*)bytes)[i]);
    }
    return size ? text : "nothing";
}

// The bytes of a long UUID come with the last one first.
static void write_uuid(char text[UUID_TEXT], uint8_t type, const void* uuid) {
    const uint8_t* bytes = uuid;
    if(type == UUID_TYPE_16) {
        sprintf(text, "%04X", bytes[0] | bytes[1] << 8);
        return;
    }
    for(size_t i = 16; i-- > 0;) {
        text += sprintf(text, "%02x%s", bytes[i], i == 12 || i == 10 || i == 8 || i == 6 ? "-" : "");
    }
}

static Characteristic* find(uint16_t handle) {
    for(size_t i = 0; i < characteristics_count; i++) {
        if(characteristics[i].handle == handle) return &characteristics[i];
    }
    furi_crash("no such characteristic");
}

static Characteristic* find_uuid(const char* uuid) {
    for(size_t i = 0; i < characteristics_count; i++) {
        if(strcmp(characteristics[i].uuid, uuid) == 0) return &characteristics[i];
    }
    return NULL;
}

const uint8_t* stack_value(const char* uuid, uint8_t* size) {
    const Characteristic* characteristic = find_uuid(uuid);
    if(!characteristic) return NULL;
    *size = characteristic->size;
    return characteristic->bytes;
}

void stack_write(const char* uuid, const void* bytes, uint8_t size) {
    const Characteristic* characteristic = find_uuid(uuid);
    if(!characteristic) refuse("there is no characteristic %s", uuid);

    // More than any of its parts, each of which says less than it has room for.
    uint8_t packet[1024] = {0};
    hci_event_pckt* event = (hci_event_pckt*)((hci_uart_pckt*)packet)->data;
    evt_blecore_aci* vendor = (evt_blecore_aci*)event->data;
    aci_gatt_attribute_modified_event_rp0* modified = (void*)vendor->data;
    event->evt = HCI_VENDOR_SPECIFIC_DEBUG_EVT_CODE;
    vendor->ecode = ACI_GATT_ATTRIBUTE_MODIFIED_VSEVT_CODE;
    // The value has the place after that of its characteristic.
    modified->Attr_Handle = characteristic->handle + 1;
    modified->Attr_Data_Length = size;
    memcpy(modified->Attr_Data, bytes, size);
    ble_event_dispatcher_process_event(packet);
}

// Services.

tBleStatus aci_gatt_init(void) {
    return BLE_STATUS_SUCCESS;
}

tBleStatus aci_gatt_add_service(
    uint8_t type,
    const Service_UUID_t* uuid,
    uint8_t kind,
    uint8_t records,
    uint16_t* handle) {
    furi_check(kind == PRIMARY_SERVICE);
    char text[UUID_TEXT];
    write_uuid(text, type, uuid);
    stack_note("service %s, places %u", text, records);
    *handle = next_handle;
    next_handle += records;
    return BLE_STATUS_SUCCESS;
}

tBleStatus aci_gatt_add_char(
    uint16_t service,
    uint8_t type,
    const Char_UUID_t* uuid,
    uint16_t size,
    uint8_t properties,
    uint8_t permissions,
    uint8_t events,
    uint8_t key_size,
    uint8_t is_variable,
    uint16_t* handle) {
    UNUSED(service);
    furi_check(characteristics_count < VALUES_CAPACITY);
    Characteristic* added = &characteristics[characteristics_count];
    // The stack counts from the start of the service. Nothing here depends on it, but for that no two are the same.
    added->handle = 0x100 + 4 * characteristics_count++;
    write_uuid(added->uuid, type, uuid);
    *handle = added->handle;
    stack_note(
        "characteristic %s, %s %u, properties %02X, permissions %02X, events %02X, key %u",
        added->uuid,
        is_variable ? "up to" : "always",
        size,
        properties,
        permissions,
        events,
        key_size);
    return BLE_STATUS_SUCCESS;
}

tBleStatus aci_gatt_add_char_desc(
    uint16_t service,
    uint16_t characteristic,
    uint8_t type,
    const Char_Desc_Uuid_t* uuid,
    uint8_t max_size,
    uint8_t size,
    const uint8_t* bytes,
    uint8_t permissions,
    uint8_t access,
    uint8_t events,
    uint8_t key_size,
    uint8_t is_variable,
    uint16_t* handle) {
    UNUSED(service);
    UNUSED(max_size);
    UNUSED(events);
    UNUSED(key_size);
    UNUSED(is_variable);
    char text[UUID_TEXT];
    write_uuid(text, type, uuid);
    stack_note(
        "descriptor %s, value %s, permissions %02X, access %02X", text, hex(bytes, size), permissions, access);
    find(characteristic)->report = bytes[0];
    *handle = characteristic + 2;
    return BLE_STATUS_SUCCESS;
}

static void set_value(uint16_t handle, const uint8_t* bytes, uint8_t size) {
    Characteristic* characteristic = find(handle);
    // Momentum gives the address of the four bytes in place of the bytes (hid_service.c, ble_svc_hid_update_info). The
    // address is not the same twice.
    bool is_an_address = strcmp(characteristic->uuid, HID_INFORMATION) == 0;
    if(is_an_address) bytes = *(const uint8_t* const*)bytes;
    memcpy(characteristic->bytes, bytes, size);
    characteristic->size = size;
    if(characteristic->report) {
        computer_receive(characteristic->report, bytes, size);
    } else {
        const char* what = is_an_address ? "an address of " : "";
        const char* rest = "";
        // Momentum gives an enum of one byte as four (serial_service.c, ble_svc_serial_update_rpc_char). What the others are
        // is up to chance.
        if(strcmp(characteristic->uuid, SESSION) == 0) {
            size = 1;
            rest = " and three bytes of the memory after it";
        }
        stack_note("value %s, %s%s%s", characteristic->uuid, what, hex(bytes, size), rest);
    }
}

tBleStatus aci_gatt_update_char_value(
    uint16_t service,
    uint16_t handle,
    uint8_t offset,
    uint8_t size,
    const uint8_t* bytes) {
    UNUSED(service);
    furi_check(offset == 0);
    if(handle < 0x100) {
        // The two that every device has.
        if(handle == 1) {
            stack_note("name %.*s", size, bytes);
        } else {
            stack_note("appearance %s", hex(bytes, size));
        }
    } else {
        set_value(handle, bytes, size);
    }
    return BLE_STATUS_SUCCESS;
}

tBleStatus aci_gatt_update_char_value_ext(
    uint16_t connection,
    uint16_t service,
    uint16_t handle,
    uint8_t type,
    uint16_t total,
    uint16_t offset,
    uint8_t size,
    const uint8_t* bytes) {
    UNUSED(connection);
    UNUSED(service);
    UNUSED(bytes);
    const char* when = type ? ", then an indication" : "";
    stack_note("value %s, %u bytes at %u of %u%s", find(handle)->uuid, size, offset, total, when);
    return BLE_STATUS_SUCCESS;
}

tBleStatus aci_gatt_del_char(uint16_t service, uint16_t handle) {
    UNUSED(service);
    UNUSED(handle);
    return BLE_STATUS_SUCCESS;
}

tBleStatus aci_gatt_del_service(uint16_t handle) {
    UNUSED(handle);
    return BLE_STATUS_SUCCESS;
}

// Who the device is, and how it is seen.

tBleStatus aci_hal_write_config_data(uint8_t offset, uint8_t size, const uint8_t* bytes) {
    static const struct {
        uint8_t offset;
        const char* name;
    } names[] = {
        {CONFIG_DATA_PUBADDR_OFFSET, "public address"},
        {CONFIG_DATA_RANDOM_ADDRESS_OFFSET, "random address"},
        {CONFIG_DATA_IR_OFFSET, "identity key"},
        {CONFIG_DATA_ER_OFFSET, "encryption key"},
    };
    for(size_t i = 0; i < COUNT_OF(names); i++) {
        if(names[i].offset == offset) stack_note("%s %s", names[i].name, hex(bytes, size));
    }
    return BLE_STATUS_SUCCESS;
}

tBleStatus aci_hal_set_tx_power_level(uint8_t high_power, uint8_t level) {
    stack_note("power %02X, high %u", level, high_power);
    return BLE_STATUS_SUCCESS;
}

tBleStatus aci_gap_init(
    uint8_t role,
    uint8_t privacy,
    uint8_t name_size,
    uint16_t* service,
    uint16_t* name,
    uint16_t* appearance) {
    UNUSED(role);
    UNUSED(privacy);
    UNUSED(name_size);
    *service = 0;
    *name = 1;
    *appearance = 2;
    return BLE_STATUS_SUCCESS;
}

tBleStatus hci_le_set_default_phy(uint8_t all, uint8_t send, uint8_t receive) {
    stack_note("speeds: all %u, send %u, receive %u", all, send, receive);
    return BLE_STATUS_SUCCESS;
}

tBleStatus aci_gap_set_io_capability(uint8_t capability) {
    static const char* const names[] = {"display only", "display and yes or no", "keyboard only", "none", "both"};
    furi_check(capability < COUNT_OF(names));
    stack_note("pairing with %s", names[capability]);
    return BLE_STATUS_SUCCESS;
}

tBleStatus aci_gap_set_authentication_requirement(
    uint8_t bonding,
    uint8_t mitm,
    uint8_t secure_connections,
    uint8_t keypress,
    uint8_t min_key_size,
    uint8_t max_key_size,
    uint8_t fixed_pin,
    uint32_t pin,
    uint8_t identity) {
    UNUSED(pin);
    stack_note(
        "authentication: bonding %u, mitm %u, secure connections %u, keypress %u, key %u to %u, fixed pin %s, identity %u",
        bonding,
        mitm,
        secure_connections,
        keypress,
        min_key_size,
        max_key_size,
        fixed_pin == USE_FIXED_PIN_FOR_PAIRING_ALLOWED ? "allowed" : "forbidden",
        identity);
    return BLE_STATUS_SUCCESS;
}

tBleStatus aci_gap_configure_whitelist(void) {
    return BLE_STATUS_SUCCESS;
}

tBleStatus aci_gap_set_discoverable(
    uint8_t type,
    uint16_t least,
    uint16_t most,
    uint8_t address_type,
    uint8_t filter,
    uint8_t name_size,
    const uint8_t* name,
    uint8_t services_size,
    const uint8_t* services,
    uint16_t connection_least,
    uint16_t connection_most) {
    UNUSED(type);
    UNUSED(address_type);
    UNUSED(filter);
    UNUSED(connection_least);
    UNUSED(connection_most);
    furi_check(name[0] == AD_TYPE_COMPLETE_LOCAL_NAME);
    stack_note(
        "seen every %u to %u, services %s, name %.*s",
        least,
        most,
        hex(services, services_size),
        name_size - 1,
        &name[1]);
    return BLE_STATUS_SUCCESS;
}

tBleStatus aci_gap_set_non_discoverable(void) {
    stack_note("not seen");
    return BLE_STATUS_SUCCESS;
}

tBleStatus aci_gap_additional_beacon_start(
    uint16_t least,
    uint16_t most,
    uint8_t channels,
    uint8_t address_type,
    const uint8_t* address,
    uint8_t level) {
    stack_note(
        "beacon every %u to %u, channels %u, address %s of type %u, power %02X",
        least,
        most,
        channels,
        hex(address, 6),
        address_type,
        level);
    return BLE_STATUS_SUCCESS;
}

tBleStatus aci_gap_additional_beacon_stop(void) {
    stack_note("no beacon");
    return BLE_STATUS_SUCCESS;
}

tBleStatus aci_gap_additional_beacon_set_data(uint8_t size, const uint8_t* bytes) {
    stack_note("beacon says %s", hex(bytes, size));
    return BLE_STATUS_SUCCESS;
}

// What furi_hal_bt.c does with it, for the parts of Momentum that go through it.

bool ble_glue_is_radio_stack_ready(void) {
    return true;
}

void furi_hal_bt_start_advertising(void) {
}

void furi_hal_bt_stop_advertising(void) {
}

bool furi_hal_bt_is_active(void) {
    return false;
}

bool furi_hal_bt_clear_white_list(void) {
    return true;
}

// The memory in which the stack keeps the devices that it knows.
void furi_hal_bt_get_key_storage_buff(uint8_t** bytes, uint16_t* size) {
    static uint8_t memory[BLE_NVM_SRAM_SIZE * sizeof(uint32_t)];
    *bytes = memory;
    *size = sizeof(memory);
}

void furi_hal_bt_nvm_sram_sem_acquire(void) {
}

void furi_hal_bt_nvm_sram_sem_release(void) {
}

bool furi_hal_bt_extra_beacon_set_data(const uint8_t* data, uint8_t size) {
    return gap_extra_beacon_set_data(data, size);
}

bool furi_hal_bt_extra_beacon_set_config(const GapExtraBeaconConfig* config) {
    return gap_extra_beacon_set_config(config);
}

bool furi_hal_bt_extra_beacon_start(void) {
    return gap_extra_beacon_start();
}

bool furi_hal_bt_extra_beacon_stop(void) {
    return gap_extra_beacon_stop();
}

bool furi_hal_bt_extra_beacon_is_active(void) {
    return gap_extra_beacon_get_state() == GapExtraBeaconStateStarted;
}

// Nobody ever connects, so Momentum does not get to these.
#define NOT_ASKED(name, ...)                       \
    tBleStatus name(__VA_ARGS__) {                 \
        furi_crash("the oracle has no " #name); \
    }

#pragma GCC diagnostic ignored "-Wunused-parameter"
NOT_ASKED(aci_gap_allow_rebond, uint16_t connection)
NOT_ASKED(aci_gap_numeric_comparison_value_confirm_yesno, uint16_t connection, uint8_t yes)
NOT_ASKED(aci_gap_pass_key_resp, uint16_t connection, uint32_t key)
NOT_ASKED(aci_gap_slave_security_req, uint16_t connection)
NOT_ASKED(aci_gap_terminate, uint16_t connection, uint8_t reason)
NOT_ASKED(
    aci_l2cap_connection_parameter_update_req,
    uint16_t connection,
    uint16_t least,
    uint16_t most,
    uint16_t latency,
    uint16_t timeout)
NOT_ASKED(hci_le_read_phy, uint16_t connection, uint8_t* send, uint8_t* receive)
NOT_ASKED(hci_le_set_scan_response_data, uint8_t size, const uint8_t* bytes)
