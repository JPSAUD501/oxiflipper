// SPDX-License-Identifier: GPL-3.0-only
#include "computer.h"

#include <bt/bt_service/bt_i.h>
#include <dolphin/dolphin.h>
#include <furi.h>
#include <furi_ble/event_dispatcher.h>
#include <toolbox/version.h>

#include "../src/oracle.h"
#include "stack.h"
#include "worker.h"

static Computer state;
static Received* received;

static void receive(const void* bytes, size_t size, uint8_t number) {
    // The room doubles each time the count reaches a power of two.
    if((state.count & (state.count - 1)) == 0) {
        size_t room = state.count ? state.count * 2 : 1;
        received = realloc(received, room * sizeof(Received));
        state.items = received;
    }
    Received* report = &received[state.count++];
    *report = (Received){.at = worker_now()};
    if(number) report->bytes[report->size++] = number;
    furi_check(report->size + size <= sizeof(report->bytes));
    memcpy(&report->bytes[report->size], bytes, size);
    report->size += size;
}

const Computer* computer(void) {
    return &state;
}

// The cable. The device answers by callbacks that it registers in `device`, as in libusb_stm32.

static usbd_device device;
static uint8_t sent[64];
static size_t sent_size;

static uint8_t usb_connect(bool connect) {
    UNUSED(connect);
    return usbd_lane_sdp;
}

static bool usb_ep_config(uint8_t endpoint, uint8_t type, uint16_t size) {
    UNUSED(endpoint);
    UNUSED(type);
    UNUSED(size);
    return true;
}

// This computer takes every report at once. An empty one says nothing, but for a card reader it ends a message.
static int32_t usb_ep_write(uint8_t endpoint, const void* bytes, uint16_t size) {
    if(!size && state.usb != &usb_ccid) return 0;
    receive(bytes, size, 0);
    device.endpoint[endpoint & 7](&device, usbd_evt_eptx, endpoint);
    return size;
}

static int32_t usb_ep_read(uint8_t endpoint, void* bytes, uint16_t size) {
    UNUSED(endpoint);
    size_t count = MIN(size, sent_size);
    memcpy(bytes, sent, count);
    return count;
}

static const struct usbd_driver driver = {
    .connect = usb_connect,
    .ep_config = usb_ep_config,
    .ep_read = usb_ep_read,
    .ep_write = usb_ep_write,
};

FuriHalUsbInterface* furi_hal_usb_get_config(void) {
    return NULL;
}

void furi_hal_usb_unlock(void) {
}

bool furi_hal_usb_set_config(FuriHalUsbInterface* interface, void* context) {
    // After the script it puts back the mode of before, which is none.
    if(!interface) return true;
    device.driver = &driver;
    state.usb = interface;
    interface->init(&device, interface, context);
    return true;
}

size_t computer_ask_descriptor(uint8_t kind, const void** bytes) {
    usbd_ctlreq request = {
        .bmRequestType = USB_REQ_DEVTOHOST | USB_REQ_STANDARD | USB_REQ_INTERFACE,
        .bRequest = USB_STD_GET_DESCRIPTOR,
        .wValue = kind << 8,
    };
    usbd_rqc_callback callback = NULL;
    furi_check(device.control_callback(&device, &request, &callback) == usbd_ack);
    *bytes = device.status.data_ptr;
    return device.status.data_count;
}

bool computer_ask_class(uint8_t request, const void** bytes, size_t* size) {
    usbd_ctlreq asked = {
        .bmRequestType = USB_REQ_DEVTOHOST | USB_REQ_CLASS | USB_REQ_INTERFACE,
        .bRequest = request,
    };
    usbd_rqc_callback callback = NULL;
    if(device.control_callback(&device, &asked, &callback) != usbd_ack) return false;
    *bytes = device.status.data_ptr;
    *size = device.status.data_count;
    return true;
}

void computer_put_string(const char* key, const struct usb_string_descriptor* string) {
    char text[HID_MANUF_PRODUCT_NAME_LEN] = {0};
    for(size_t i = 0; string && i < (string->bLength - 2u) / 2; i++) {
        text[i] = string->wString[i];
    }
    put_text(key, text);
}

void computer_send(const void* bytes, size_t size) {
    furi_check(size <= sizeof(sent));
    memcpy(sent, bytes, size);
    sent_size = size;
    device.endpoint[1](&device, usbd_evt_eprx, 1);
}

// Bluetooth.

static Bt bluetooth_service;
static BtStatusChangedCallback status_changed;
static void* status_context;
static BtStatus status = BtStatusAdvertising;

void* oracle_bluetooth(void);
void* oracle_bluetooth(void) {
    return &bluetooth_service;
}

FuriHalBleProfileBase* bt_profile_start(
    Bt* bt,
    const FuriHalBleProfileTemplate* profile,
    FuriHalBleProfileParams params) {
    UNUSED(bt);
    state.is_bluetooth = true;
    profile->get_gap_config(&state.bluetooth, params);
    ble_event_dispatcher_init();
    FuriHalBleProfileBase* started = profile->start(params);
    uint8_t size;
    state.report_map = stack_value("2A4B", &size);
    state.report_map_size = size;
    const uint8_t* information = stack_value("2A4A", &size);
    memcpy(state.information, information, sizeof(state.information));
    return started;
}

void computer_receive(uint8_t report, const void* bytes, size_t size) {
    receive(bytes, size, report);
}

bool bt_profile_restore_default(Bt* bt) {
    UNUSED(bt);
    return true;
}

void bt_disconnect(Bt* bt) {
    UNUSED(bt);
}

void bt_forget_bonded_devices(Bt* bt) {
    UNUSED(bt);
}

void bt_keys_storage_set_storage_path(Bt* bt, const char* path) {
    UNUSED(bt);
    UNUSED(path);
}

void bt_keys_storage_set_default_path(Bt* bt) {
    UNUSED(bt);
}

static void set_status(BtStatus next) {
    status = next;
    if(status_changed) status_changed(status, status_context);
}

// Momentum listens some time after it starts. Who connected before that is heard then.
void bt_set_status_changed_callback(Bt* bt, BtStatusChangedCallback callback, void* context) {
    UNUSED(bt);
    status_changed = callback;
    status_context = context;
    if(status == BtStatusConnected) set_status(status);
}

// Both ways.

void computer_connect(void) {
    // Bluetooth takes 200 milliseconds to start.
    if(!state.usb && !state.is_bluetooth) refuse("there is no keyboard yet to connect to");
    if(state.is_bluetooth) {
        set_status(BtStatusConnected);
    } else {
        furi_check(device.config_callback(&device, 1) == usbd_ack);
        state.usb->wakeup(&device);
    }
}

void computer_disconnect(void) {
    if(state.is_bluetooth) {
        set_status(BtStatusAdvertising);
    } else {
        state.usb->suspend(&device);
    }
}

// On a device they never get here: the interface has no way in, and refuses the request that would bring them.
void computer_set_lamps(uint8_t lamps) {
    if(state.is_bluetooth) refuse("Momentum does not hear of the lamps by Bluetooth");
    uint8_t report[] = {1, lamps};
    computer_send(report, sizeof(report));
}

// The Flipper that types.

const char* furi_hal_version_get_name_ptr(void) {
    return "Oracle";
}

const char* furi_hal_version_get_ble_local_device_name_ptr(void) {
    // The first byte is the kind of the name in an advertisement.
    return "\x09"
           "Oracle";
}

const uint8_t* furi_hal_version_get_ble_mac(void) {
    static const uint8_t address[GAP_MAC_ADDR_SIZE] = {0x56, 0x34, 0x12, 0x26, 0xE1, 0x80};
    return address;
}

FuriHalVersionColor case_color;

FuriHalVersionColor furi_hal_version_get_hw_color(void) {
    return case_color;
}

uint32_t LL_FLASH_GetUDN(void) {
    return 0x123456;
}

// What Bluetooth tells of the firmware.

const char* branch = "dev";

const Version* version_get(void) {
    return NULL;
}

uint8_t version_get_target(const Version* version) {
    UNUSED(version);
    return 7;
}

const char* version_get_githash(const Version* version) {
    UNUSED(version);
    return "e1784e7a";
}

const char* version_get_gitbranch(const Version* version) {
    UNUSED(version);
    return branch;
}

const char* version_get_gitbranchnum(const Version* version) {
    UNUSED(version);
    return "6912";
}

const char* version_get_builddate(const Version* version) {
    UNUSED(version);
    return "25-12-2026";
}

void dolphin_deed(DolphinDeed deed) {
    UNUSED(deed);
}
