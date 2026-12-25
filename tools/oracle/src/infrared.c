// SPDX-License-Identifier: GPL-3.0-only
#include "oracle.h"

#include <flipper_format/flipper_format.h>
#include <infrared.h>
#include <infrared/signal/infrared_signal.h>
#include <string.h>

#define INPUT_PATH "/ext/in.ir"
#define SAVED_PATH "/ext/out.ir"

static void put_message(const char* key, const InfraredMessage* message) {
    open_object(key);
    put_text("protocol", infrared_get_protocol_name(message->protocol));
    put_number("address", message->address);
    put_number("command", message->command);
    put_bool("repeat", message->repeat);
    close_object();
}

// As the firmware listens: a signal that stops for 150 ms is over, and is asked what it was.
static void decode(Words* words) {
    Pulses pulses = rest_as_pulses(words);
    InfraredDecoderHandler* decoder = infrared_alloc_decoder();

    open_list("messages");
    for(size_t i = 0; i < pulses.count; i++) {
        Pulse pulse = pulses.items[i];
        uint32_t duration = pulse > 0 ? pulse : -pulse;
        const InfraredMessage* message;
        if(duration > INFRARED_RAW_RX_TIMING_DELAY_US) {
            message = infrared_check_decoder_ready(decoder);
            if(message) put_message(NULL, message);
        }
        message = infrared_decode(decoder, pulse > 0, duration);
        if(message) put_message(NULL, message);
    }
    const InfraredMessage* message = infrared_check_decoder_ready(decoder);
    if(message) put_message(NULL, message);
    close_list();
}

static uint32_t next_number_of_bits(Words* words, uint8_t bits) {
    return next_number_between(words, 0, (INT64_C(1) << bits) - 1);
}

// Gives the frame, and then what the encoder sends while the key is still held.
static void encode(Words* words) {
    const char* name = next_name(words);
    InfraredMessage message = {.protocol = infrared_get_protocol_by_name(name)};
    if(message.protocol == InfraredProtocolUnknown) refuse("there is no protocol %s", name);
    message.address = next_number_of_bits(words, infrared_get_protocol_address_length(message.protocol));
    message.command = next_number_of_bits(words, infrared_get_protocol_command_length(message.protocol));
    int64_t frames = more_words(words) ? next_number(words) : 1;
    int64_t presses = more_words(words) ? next_number(words) : 1;

    InfraredEncoderHandler* encoder = infrared_alloc_encoder();
    for(int64_t press = 0; press < presses; press++) {
        infrared_reset_encoder(encoder, &message);
    }

    open_list("frames");
    for(int64_t i = 0; i < frames; i++) {
        Pulses frame = {0};
        InfraredStatus status;
        do {
            uint32_t duration = 0;
            bool level = false;
            status = infrared_encode(encoder, &duration, &level);
            add_pulse(&frame, level, duration);
        } while(status == InfraredStatusOk);
        put_pulses(NULL, &frame);
    }
    close_list();
}

static void protocols(void) {
    open_list("protocols");
    for(InfraredProtocol protocol = 0; protocol < InfraredProtocolMAX; protocol++) {
        open_object(NULL);
        put_text("protocol", infrared_get_protocol_name(protocol));
        put_number("address_bits", infrared_get_protocol_address_length(protocol));
        put_number("command_bits", infrared_get_protocol_command_length(protocol));
        put_number("frequency", infrared_get_protocol_frequency(protocol));
        put_double("duty_cycle", infrared_get_protocol_duty_cycle(protocol));
        put_number("frames", infrared_get_protocol_min_repeat_count(protocol));
        close_object();
    }
    close_list();
}

static void put_signal(const char* name, const InfraredSignal* signal) {
    open_object(NULL);
    put_text("name", name);
    put_bool("valid", infrared_signal_is_valid(signal));
    if(infrared_signal_is_raw(signal)) {
        const InfraredRawSignal* raw = infrared_signal_get_raw_signal(signal);
        put_number("frequency", raw->frequency);
        put_double("duty_cycle", raw->duty_cycle);
        Pulses pulses = {0};
        for(size_t i = 0; i < raw->timings_size; i++) {
            add_pulse(&pulses, i % 2 == 0, raw->timings[i]);
        }
        put_pulses("pulses", &pulses);
    } else {
        put_message("message", infrared_signal_get_message(signal));
    }
    close_object();
}

// Reads a remote until it ends or something in it is wrong, and writes back what was read.
static void file(Words* words) {
    Word text = next_word(words);
    card_put(INPUT_PATH, text.bytes, text.size);

    Storage* storage = furi_record_open(RECORD_STORAGE);
    FlipperFormat* input = flipper_format_buffered_file_alloc(storage);
    FlipperFormat* saved = flipper_format_file_alloc(storage);
    furi_check(flipper_format_buffered_file_open_existing(input, INPUT_PATH));
    furi_check(flipper_format_file_open_always(saved, SAVED_PATH));

    FuriString* name = furi_string_alloc();
    uint32_t version = 0;
    if(!flipper_format_read_header(input, name, &version)) {
        put_bool("header", false);
        return;
    }
    put_text("filetype", furi_string_get_cstr(name));
    put_number("version", version);
    flipper_format_write_header(saved, name, version);

    InfraredSignal* signal = infrared_signal_alloc();
    InfraredErrorCode error;
    open_list("signals");
    while(true) {
        error = infrared_signal_read(signal, input, name);
        if(error != InfraredErrorCodeNone) break;
        put_signal(furi_string_get_cstr(name), signal);
        error = infrared_signal_save(signal, saved, furi_string_get_cstr(name));
        if(error != InfraredErrorCodeNone) break;
    }
    close_list();
    // No more names is how a good file ends.
    if(error != InfraredErrorCodeSignalNameNotFound) put_number("error", (uint32_t)error);

    flipper_format_free(saved);
    size_t size;
    const uint8_t* bytes = card_get(SAVED_PATH, &size);
    put_bytes_as_text("saved", bytes, size);
}

void answer_infrared(Words* words) {
    const char* question = next_name(words);
    if(strcmp(question, "decode") == 0) {
        decode(words);
    } else if(strcmp(question, "encode") == 0) {
        encode(words);
    } else if(strcmp(question, "protocols") == 0) {
        protocols();
    } else if(strcmp(question, "file") == 0) {
        file(words);
    } else {
        refuse("infrared cannot %s", question);
    }
}
