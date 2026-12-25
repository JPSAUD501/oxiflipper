// SPDX-License-Identifier: GPL-3.0-only
// Signals that no protocol understands: a recording is kept pulse by pulse in a RAW file, or as the bits of a BinRAW one.
#include <furi.h>
#include <string.h>
#include <subghz/protocols/bin_raw.h>
#include <subghz/protocols/raw.h>
#include <subghz/subghz_file_encoder_worker.h>

#include "subghz.h"

#define PLAYED_PATH "/ext/in.sub"

// Another part of the app reads the file while the radio sends, so time has to pass as fast as the signal does.
void subghz_play(Words* words) {
    Word text = next_word(words);
    card_put(PLAYED_PATH, text.bytes, text.size);
    FlipperFormat* file = flipper_format_string_alloc();
    subghz_protocol_raw_gen_fff_data(file, PLAYED_PATH, "cc1101_int");
    flipper_format_insert_or_update_uint32(file, "Repeat", &(uint32_t){REPEAT_OF_THE_APP}, 1);
    SubGhzTransmitter* transmitter = subghz_transmitter_alloc_init(environment, "RAW");
    SubGhzProtocolStatus status = subghz_transmitter_deserialize(transmitter, file);
    put_number("status", status);
    if(status != SubGhzProtocolStatusOk) return;

    // With nothing to say, the radio is asked again after a millisecond. Momentum's own app waits until the person stops.
    const size_t enough_silence = 200;
    Pulses pulses = {0};
    uint32_t microseconds = 0;
    size_t silence = 0;
    bool ends = false;
    while(!ends && silence < enough_silence) {
        LevelDuration step = subghz_transmitter_yield(transmitter);
        if(level_duration_is_reset(step)) {
            ends = true;
        } else if(level_duration_is_wait(step)) {
            silence++;
            furi_delay_ms(1);
        } else {
            uint32_t duration = level_duration_get_duration(step);
            add_pulse(&pulses, level_duration_get_level(step), duration);
            microseconds += duration;
            if(microseconds >= 1000) furi_delay_ms(microseconds / 1000);
            microseconds %= 1000;
        }
    }
    put_bool("ends", ends);
    put_pulses("pulses", &pulses);
    subghz_transmitter_stop(transmitter);
    subghz_transmitter_free(transmitter);
}

void subghz_capture(Words* words) {
    Pulses pulses = rest_as_pulses(words);
    SubGhzProtocolDecoderBase* decoder = decoder_of("RAW");
    SubGhzProtocolDecoderRAW* recorder = (SubGhzProtocolDecoderRAW*)decoder;
    furi_check(subghz_protocol_raw_save_to_file_init(recorder, "out", preset()));
    for(size_t i = 0; i < pulses.count; i++) {
        Pulse pulse = pulses.items[i];
        decoder->protocol->decoder->feed(decoder, pulse > 0, pulse > 0 ? pulse : -pulse);
    }
    put_number("samples", subghz_protocol_raw_get_sample_write(recorder));
    subghz_protocol_raw_save_to_file_stop(recorder);
    size_t size;
    const uint8_t* bytes = card_get(EXT_PATH("subghz/out.sub"), &size);
    put_bytes_as_text("file", bytes, size);
}

static void on_heard(SubGhzProtocolDecoderBase* decoder, void* context) {
    put_heard(decoder, *(const size_t*)context);
}

// It takes a signal as a whole: from when the radio hears more than noise until it is quiet again.
void subghz_binraw(Words* words) {
    const float noise = -100, signal = -40;
    Pulses pulses = rest_as_pulses(words);
    SubGhzProtocolDecoderBase* decoder = decoder_of("BinRAW");
    SubGhzProtocolDecoderBinRAW* listener = (SubGhzProtocolDecoderBinRAW*)decoder;
    subghz_protocol_decoder_base_set_decoder_callback(decoder, on_heard, &pulses.count);
    for(size_t i = 0; i < 20; i++) {
        subghz_protocol_decoder_bin_raw_data_input_rssi(listener, noise);
    }
    open_list("heard");
    subghz_protocol_decoder_bin_raw_data_input_rssi(listener, signal);
    for(size_t i = 0; i < pulses.count; i++) {
        Pulse pulse = pulses.items[i];
        decoder->protocol->decoder->feed(decoder, pulse > 0, pulse > 0 ? pulse : -pulse);
    }
    subghz_protocol_decoder_bin_raw_data_input_rssi(listener, noise);
    close_list();
}
