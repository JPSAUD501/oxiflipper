// SPDX-License-Identifier: GPL-3.0-only
#include "oracle.h"

#include <applications/main/u2f/u2f.h>
#include <applications/main/u2f/u2f_hid.h>
#include <storage/storage.h>
#include <string.h>
#include <usb_hid.h>

// It takes EXT_PATH from the storage without including it.
#include <applications/main/u2f/u2f_data.h>

#include "../shim/computer.h"
#include "../shim/worker.h"

// WorkerEvtStop in u2f_hid.c, which keeps its events to itself.
#define END_OF_THE_WORKER (1 << 1)
#define EVENTS_CAPACITY   64

static const struct {
    const char* key;
    const char* path;
} files[] = {
    {"certificate", U2F_CERT_FILE},
    {"certificate_key", U2F_CERT_KEY_FILE},
    {"key", U2F_KEY_FILE},
    {"counter", U2F_CNT_FILE},
};

static const char* const names[] = {
    [U2fNotifyRegister] = "register",
    [U2fNotifyAuth] = "sign in",
    [U2fNotifyAuthSuccess] = "signed",
    [U2fNotifyWink] = "wink",
    [U2fNotifyConnect] = "connected",
    [U2fNotifyDisconnect] = "disconnected",
    [U2fNotifyError] = "error",
};

static struct {
    uint32_t at;
    U2fNotifyEvent event;
} shown[EVENTS_CAPACITY];
static size_t shown_count;

static void show(U2fNotifyEvent event, void* context) {
    UNUSED(context);
    if(shown_count == EVENTS_CAPACITY) refuse("more than %d events are shown", EVENTS_CAPACITY);
    shown[shown_count].at = worker_now();
    shown[shown_count++].event = event;
}

static void connect(void* context, uint32_t value) {
    UNUSED(context);
    UNUSED(value);
    computer_connect();
}

static void press_ok(void* u2f, uint32_t value) {
    UNUSED(value);
    u2f_confirm_user_present(u2f);
}

static void send(void* packet, uint32_t value) {
    UNUSED(value);
    computer_send(packet, HID_U2F_PACKET_LEN);
}

// An event is written as `500:ok` or `500:FFFFFFFF86...`, which is a packet. The zeros at its end can be left out.
static void plan(U2fData* u2f, char* text) {
    char* rest;
    uint32_t at = strtoul(text, &rest, 10);
    if(*rest != ':') refuse("%s is not an event", text);
    rest++;
    if(strcmp(rest, "ok") == 0) {
        worker_plan(at, press_ok, u2f, 0);
    } else {
        uint8_t* packet = calloc(1, HID_U2F_PACKET_LEN);
        next_hex(&(Words){rest}, packet, HID_U2F_PACKET_LEN);
        worker_plan(at, send, packet, 0);
    }
}

static void talk(Words* words) {
    for(size_t i = 0; i < COUNT_OF(files); i++) {
        Word file = next_word(words);
        // An empty word stands for a file that is not there.
        if(file.size) card_put(files[i].path, file.bytes, file.size);
    }

    U2fData* u2f = u2f_alloc();
    bool is_ready = u2f_init(u2f);
    put_bool("ready", is_ready);
    if(is_ready) {
        u2f_set_event_callback(u2f, show, NULL);
        u2f_hid_start(u2f);
        worker_plan(0, connect, NULL, 0);
        while(more_words(words)) {
            plan(u2f, next_word(words).bytes);
        }
        worker_run(END_OF_THE_WORKER);
    }

    const Computer* seen = computer();
    open_list("packets");
    for(size_t i = 0; i < seen->count; i++) {
        open_list(NULL);
        put_number(NULL, seen->items[i].at);
        put_hex(NULL, seen->items[i].bytes, seen->items[i].size);
        close_list();
    }
    close_list();
    open_list("events");
    for(size_t i = 0; i < shown_count; i++) {
        open_list(NULL);
        put_number(NULL, shown[i].at);
        put_text(NULL, names[shown[i].event]);
        close_list();
    }
    close_list();
    for(size_t i = 1; i < COUNT_OF(files); i++) {
        size_t size;
        const uint8_t* bytes = card_get(files[i].path, &size);
        if(bytes) put_bytes_as_text(files[i].key, bytes, size);
    }
}

// What the device tells a computer about itself.
static void describe(void) {
    furi_hal_usb_set_config(&usb_hid_u2f, NULL);
    const FuriHalUsbInterface* usb = computer()->usb;
    const struct usb_config_descriptor* configuration = usb->cfg_descr;
    put_hex("device", usb->dev_descr, sizeof(struct usb_device_descriptor));
    put_hex("configuration", configuration, configuration->wTotalLength);
    const void* bytes;
    size_t size = computer_ask_descriptor(USB_DTYPE_HID_REPORT, &bytes);
    put_hex("report_map", bytes, size);
    computer_put_string("manufacturer", usb->str_manuf_descr);
    computer_put_string("product_name", usb->str_prod_descr);
}

void answer_u2f(Words* words) {
    const char* question = next_name(words);
    if(strcmp(question, "talk") == 0) {
        talk(words);
    } else if(strcmp(question, "describe") == 0) {
        describe();
    } else {
        refuse("u2f cannot %s", question);
    }
}
