// SPDX-License-Identifier: GPL-3.0-only
#include "oracle.h"

#include <expansion/expansion_settings.h>
#include <expansion/expansion_settings_filename.h>
#include <expansion/expansion_worker.h>
#include <storage/storage.h>
#include <string.h>

#include "../shim/header.h"
#include "../shim/worker.h"

static void changed(void* context, ExpansionWorkerCallbackReason reason) {
    UNUSED(context);
    header_did(reason == ExpansionWorkerCallbackReasonConnected ? "connected" : "end");
}

// An event is written as `500:noise`, `500:in:0101` for bytes of the module, or `500:say:0A..` for a message of the session.
static void plan(char* text) {
    char* rest;
    uint32_t at = strtoul(text, &rest, 10);
    if(strcmp(rest, ":noise") == 0) {
        worker_plan(at, header_noise, NULL, 0);
        return;
    }
    char* hex = strncmp(rest, ":in:", 4) == 0 ? rest + 4 : strncmp(rest, ":say:", 5) == 0 ? rest + 5 : NULL;
    if(!hex) refuse("%s is not an event", text);
    size_t room = strlen(hex) / 2;
    Message* message = calloc(1, sizeof(Message) + room + 1);
    if(room) message->size = next_hex(&(Words){hex}, message->bytes, room);
    if(rest[1] == 's') {
        worker_plan(at, header_say, message, 0);
    } else {
        for(size_t i = 0; i < message->size; i++) {
            worker_plan(at, header_hear, NULL, message->bytes[i]);
        }
    }
}

// Each time is counted from the moment in which the worker has the port, just after a module called.
static void talk(Words* words) {
    session_manners.refuses = strcmp(next_name(words), "refuses") == 0;
    int64_t takes = next_number(words);
    if(takes >= 0) session_manners.takes = takes;
    ExpansionWorker* worker = expansion_worker_alloc(FuriHalSerialIdUsart);
    expansion_worker_set_callback(worker, changed, NULL);
    while(more_words(words)) {
        plan(next_word(words).bytes);
    }
    open_list("did");
    expansion_worker_start(worker);
    worker_run(0);
    close_list();
}

static void settings(Words* words) {
    Word file = next_word(words);
    if(file.size) card_put(EXPANSION_SETTINGS_PATH, file.bytes, file.size);
    ExpansionSettings settings;
    expansion_settings_load(&settings);
    put_number("port", settings.uart_index);
}

void answer_expansion(Words* words) {
    const char* question = next_name(words);
    if(strcmp(question, "talk") == 0) {
        talk(words);
    } else if(strcmp(question, "settings") == 0) {
        settings(words);
    } else {
        refuse("expansion cannot %s", question);
    }
}
