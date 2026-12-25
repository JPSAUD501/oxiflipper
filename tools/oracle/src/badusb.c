// SPDX-License-Identifier: GPL-3.0-only
#include "oracle.h"

#include <applications/main/bad_usb/helpers/ducky_script.h>
#include <string.h>
#include <usb_hid.h>

#include "../shim/computer.h"
#include "../shim/worker.h"

#define SCRIPT_PATH "/ext/badusb/script.txt"
#define LAYOUT_PATH "/ext/badusb/assets/layouts/layout.kl"

// WorkerEvtEnd in ducky_script.c, which keeps its events to itself.
#define END_OF_THE_WORKER (1 << 2)

static const char* const states[] = {
    [BadUsbStateInit] = "init",
    [BadUsbStateNotConnected] = "not connected",
    [BadUsbStateIdle] = "idle",
    [BadUsbStateWillRun] = "will run",
    [BadUsbStateRunning] = "running",
    [BadUsbStateDelay] = "delay",
    [BadUsbStateStringDelay] = "string delay",
    [BadUsbStateWaitForBtn] = "wait for button",
    [BadUsbStatePaused] = "paused",
    [BadUsbStateDone] = "done",
    [BadUsbStateScriptError] = "script error",
    [BadUsbStateFileError] = "file error",
};

static void press_ok(void* script, uint32_t value) {
    UNUSED(value);
    bad_usb_script_start_stop(script);
}

static void press_right(void* script, uint32_t value) {
    UNUSED(value);
    bad_usb_script_pause_resume(script);
}

static void connect(void* script, uint32_t value) {
    UNUSED(script);
    UNUSED(value);
    computer_connect();
}

static void disconnect(void* script, uint32_t value) {
    UNUSED(script);
    UNUSED(value);
    computer_disconnect();
}

static void set_lamps(void* script, uint32_t value) {
    UNUSED(script);
    computer_set_lamps(value);
}

// An event is written as `500:ok` or `0:lamps=1`.
static void plan(BadUsbScript* script, const char* text) {
    static const struct {
        const char* name;
        Event event;
    } events[] = {
        {"ok", press_ok},
        {"pause", press_right},
        {"connect", connect},
        {"disconnect", disconnect},
        {"lamps=", set_lamps},
    };
    char* rest;
    uint32_t at = strtoul(text, &rest, 10);
    for(size_t i = 0; *rest == ':' && i < COUNT_OF(events); i++) {
        size_t size = strlen(events[i].name);
        if(strncmp(rest + 1, events[i].name, size) != 0) continue;
        worker_plan(at, events[i].event, script, strtoul(rest + 1 + size, NULL, 0));
        return;
    }
    refuse("%s is not an event", text);
}

static void put_string(const char* key, const struct usb_string_descriptor* string) {
    char text[HID_MANUF_PRODUCT_NAME_LEN] = {0};
    for(size_t i = 0; string && i < (string->bLength - 2u) / 2; i++) {
        text[i] = string->wString[i];
    }
    put_text(key, text);
}

static void put_identity(const Computer* seen) {
    open_object("identity");
    if(seen->is_bluetooth) {
        const GapConfig* config = &seen->bluetooth;
        put_hex("address", config->mac_address, sizeof(config->mac_address));
        // The first byte is not a letter: it says what kind of name it is.
        put_text("name", config->adv_name + 1);
    } else {
        put_number("vendor", seen->usb->dev_descr->idVendor);
        put_number("product", seen->usb->dev_descr->idProduct);
        put_string("manufacturer", seen->usb->str_manuf_descr);
        put_string("product_name", seen->usb->str_prod_descr);
    }
    close_object();
}

static BadUsbHidInterface next_interface(Words* words) {
    const char* name = next_name(words);
    if(strcmp(name, "usb") == 0) return BadUsbHidInterfaceUsb;
    if(strcmp(name, "bluetooth") == 0) return BadUsbHidInterfaceBle;
    refuse("%s is not usb or bluetooth", name);
}

static void put_reports(const Computer* seen) {
    open_list("reports");
    for(size_t i = 0; i < seen->count; i++) {
        open_list(NULL);
        put_number(NULL, seen->items[i].at);
        put_hex(NULL, seen->items[i].bytes, seen->items[i].size);
        close_list();
    }
    close_list();
}

static void run(Words* words) {
    BadUsbHidInterface interface = next_interface(words);
    Word layout = next_word(words);
    Word text = next_word(words);
    card_put(LAYOUT_PATH, layout.bytes, layout.size);
    card_put(SCRIPT_PATH, text.bytes, text.size);

    BadUsbHidConfig config = {.ble = {.bonding = true, .pairing = GapPairingPinCodeVerifyYesNo}};
    FuriString* path = furi_string_alloc_set(SCRIPT_PATH);
    BadUsbScript* script = bad_usb_script_open(path, &interface, &config, true);
    // An empty layout stands for the one that is built in.
    if(layout.size) {
        furi_string_set(path, LAYOUT_PATH);
        bad_usb_script_set_keyboard_layout(script, path);
    }
    while(more_words(words)) {
        plan(script, next_name(words));
    }
    worker_run(END_OF_THE_WORKER);

    const Computer* seen = computer();
    put_text("interface", seen->is_bluetooth ? "bluetooth" : "usb");
    put_identity(seen);
    put_reports(seen);

    const BadUsbState* state = bad_usb_script_get_state(script);
    put_text("state", states[state->state]);
    put_number("line", state->line_cur);
    put_number("lines", state->line_nb);
    put_number("elapsed", state->elapsed);
    if(state->state == BadUsbStateScriptError) {
        put_number("error_line", state->error_line);
        put_text("error", state->error);
    }
}

static void put_descriptor(const char* key, uint8_t kind) {
    const void* bytes;
    size_t size = computer_ask_descriptor(kind, &bytes);
    put_hex(key, bytes, size);
}

// What the device tells a computer about itself before any key.
static void describe(Words* words) {
    BadUsbHidInterface interface = next_interface(words);
    BadUsbHidConfig config = {.ble = {.bonding = true, .pairing = GapPairingPinCodeVerifyYesNo}};
    bad_usb_hid_get_interface(interface)->init(&config);

    const Computer* seen = computer();
    if(seen->is_bluetooth) {
        const GapConfig* gap = &seen->bluetooth;
        put_hex("report_map", seen->report_map, seen->report_map_size);
        put_hex("information", seen->information, sizeof(seen->information));
        put_number("appearance", gap->appearance_char);
        put_number("interval_from", gap->conn_param.conn_int_min);
        put_number("interval_to", gap->conn_param.conn_int_max);
    } else {
        const struct usb_config_descriptor* configuration = seen->usb->cfg_descr;
        put_hex("device", seen->usb->dev_descr, sizeof(struct usb_device_descriptor));
        put_hex("configuration", configuration, configuration->wTotalLength);
        put_descriptor("report_map", USB_DTYPE_HID_REPORT);
    }
    put_identity(seen);
}

// The functions that every app with a keyboard calls, without a script between them and us.
static void press(Words* words) {
    BadUsbHidInterface interface = next_interface(words);
    const BadUsbHidApi* api = bad_usb_hid_get_interface(interface);
    BadUsbHidConfig config = {.ble = {.bonding = true, .pairing = GapPairingPinCodeVerifyYesNo}};
    void* keyboard = api->init(&config);
    computer_connect();

    while(more_words(words)) {
        const char* step = next_name(words);
        if(strcmp(step, "press") == 0) {
            api->kb_press(keyboard, next_number_between(words, 0, UINT16_MAX));
        } else if(strcmp(step, "release") == 0) {
            api->kb_release(keyboard, next_number_between(words, 0, UINT16_MAX));
        } else if(strcmp(step, "press_media") == 0) {
            api->consumer_press(keyboard, next_number_between(words, 0, UINT16_MAX));
        } else if(strcmp(step, "release_media") == 0) {
            api->consumer_release(keyboard, next_number_between(words, 0, UINT16_MAX));
        } else if(strcmp(step, "press_mouse") == 0) {
            api->mouse_press(keyboard, next_number_between(words, 0, UINT8_MAX));
        } else if(strcmp(step, "release_mouse") == 0) {
            api->mouse_release(keyboard, next_number_between(words, 0, UINT8_MAX));
        } else if(strcmp(step, "move") == 0) {
            int8_t x = next_number_between(words, INT8_MIN, INT8_MAX);
            api->mouse_move(keyboard, x, next_number_between(words, INT8_MIN, INT8_MAX));
        } else if(strcmp(step, "scroll") == 0) {
            api->mouse_scroll(keyboard, next_number_between(words, INT8_MIN, INT8_MAX));
        } else {
            refuse("a keyboard has no %s", step);
        }
    }
    put_reports(computer());
}

void answer_badusb(Words* words) {
    const char* question = next_name(words);
    if(strcmp(question, "run") == 0) {
        run(words);
    } else if(strcmp(question, "describe") == 0) {
        describe(words);
    } else if(strcmp(question, "press") == 0) {
        press(words);
    } else {
        refuse("badusb cannot %s", question);
    }
}
