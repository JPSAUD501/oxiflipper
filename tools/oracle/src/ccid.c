// SPDX-License-Identifier: GPL-3.0-only
#include "oracle.h"

#include <applications/debug/ccid_test/ccid_test_app_commands.h>
#include <applications/debug/ccid_test/iso7816/iso7816_handler.h>
#include <furi_hal_usb_ccid.h>
#include <string.h>
#include <usb_ccid.h>

#include "../shim/computer.h"
#include "../shim/worker.h"

// WorkerEvtStop in furi_hal_usb_ccid.c, which keeps its events to itself.
#define END_OF_THE_WORKER (1 << 0)
#define PACKET            64

typedef struct {
    size_t size;
    uint8_t bytes[PACKET];
} Packet;

static void connect(void* context, uint32_t value) {
    UNUSED(context);
    UNUSED(value);
    computer_connect();
}

static void move_card(void* context, uint32_t is_in) {
    UNUSED(context);
    if(is_in) {
        furi_hal_usb_ccid_insert_smartcard();
    } else {
        furi_hal_usb_ccid_remove_smartcard();
    }
}

static void send(void* context, uint32_t value) {
    UNUSED(value);
    const Packet* packet = context;
    computer_send(packet->bytes, packet->size);
}

// An event is written as `3:insert`, `3:remove` or `3:62000000...`, which is a packet.
static void plan(char* text) {
    char* rest;
    uint32_t at = strtoul(text, &rest, 10);
    if(*rest != ':') refuse("%s is not an event", text);
    rest++;
    if(strcmp(rest, "insert") == 0 || strcmp(rest, "remove") == 0) {
        worker_plan(at, move_card, NULL, *rest == 'i');
    } else {
        Packet* packet = calloc(1, sizeof(Packet));
        packet->size = next_hex(&(Words){rest}, packet->bytes, PACKET);
        worker_plan(at, send, packet, 0);
    }
}

// With the card of Momentum's test app.
static void talk(Words* words) {
    Iso7816Handler* card = iso7816_handler_alloc();
    card->iso7816_answer_to_reset = iso7816_answer_to_reset;
    card->iso7816_process_command = iso7816_process_command;
    furi_hal_usb_set_config(&usb_ccid, NULL);
    iso7816_handler_set_usb_ccid_callbacks();
    worker_plan(0, connect, NULL, 0);
    while(more_words(words)) {
        plan(next_word(words).bytes);
    }
    worker_run(END_OF_THE_WORKER);

    const Computer* seen = computer();
    open_list("packets");
    for(size_t i = 0; i < seen->count; i++) {
        open_list(NULL);
        put_number(NULL, seen->items[i].at);
        put_hex(NULL, seen->items[i].bytes, seen->items[i].size);
        close_list();
    }
    close_list();
}

// What the device tells a computer about itself.
static void describe(void) {
    furi_hal_usb_set_config(&usb_ccid, NULL);
    const FuriHalUsbInterface* usb = computer()->usb;
    const struct usb_config_descriptor* configuration = usb->cfg_descr;
    put_hex("device", usb->dev_descr, sizeof(struct usb_device_descriptor));
    put_hex("configuration", configuration, configuration->wTotalLength);
    static const struct {
        const char* key;
        uint8_t request;
    } requests[] = {
        {"abort", CCID_ABORT},
        {"clocks", CCID_GET_CLOCK_FREQUENCIES},
        {"data_rates", CCID_GET_DATA_RATES},
    };
    for(size_t i = 0; i < COUNT_OF(requests); i++) {
        const void* bytes;
        size_t size;
        // One that is refused is not in the answer.
        if(computer_ask_class(requests[i].request, &bytes, &size)) put_hex(requests[i].key, bytes, size);
    }
}

void answer_ccid(Words* words) {
    const char* question = next_name(words);
    if(strcmp(question, "talk") == 0) {
        talk(words);
    } else if(strcmp(question, "describe") == 0) {
        describe();
    } else {
        refuse("ccid cannot %s", question);
    }
}
