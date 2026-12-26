// SPDX-License-Identifier: GPL-3.0-only
// The computer that Momentum types on, by cable or by Bluetooth. It writes down all that comes.
#pragma once

#include <furi_hal.h>
#include <gap.h>

/** A report with its number first, whatever the way it came. */
typedef struct {
    uint32_t at;
    uint8_t bytes[64];
    uint8_t size;
} Received;

typedef struct {
    const Received* items;
    size_t count;
    bool is_bluetooth;
    /** What the device said of itself: the first by cable, the others by Bluetooth. */
    FuriHalUsbInterface* usb;
    GapConfig bluetooth;
    const uint8_t* report_map;
    size_t report_map_size;
    uint8_t information[4];
} Computer;

/** The Flipper: the color of its case, and the branch that its firmware is from. */
extern FuriHalVersionColor case_color;
extern const char* branch;

const Computer* computer(void);
/** A report came by Bluetooth. */
void computer_receive(uint8_t report, const void* bytes, size_t size);
void computer_connect(void);
void computer_disconnect(void);
/** Sends a report to the device by cable. */
void computer_send(const void* bytes, size_t size);
/** Turns the lamps of the keyboard on and off. The bits are those of HidKeyboardLeds. */
void computer_set_lamps(uint8_t lamps);
/** Asks for a descriptor of the interface, as a computer does after the cable is plugged in. */
size_t computer_ask_descriptor(uint8_t kind, const void** bytes);
/** Asks the first interface something that only its class knows. False is when it refuses. */
bool computer_ask_class(uint8_t request, const void** bytes, size_t* size);
/** Puts a name that the device gives by cable into the answer. */
void computer_put_string(const char* key, const struct usb_string_descriptor* string);
