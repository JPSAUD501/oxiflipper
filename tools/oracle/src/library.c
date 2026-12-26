// SPDX-License-Identifier: GPL-3.0-only
// The small helpers that Momentum gives to its apps, for what no protocol here asks about.
#include "oracle.h"

#include <cli/cli_ansi.h>
#include <furi.h>
#include <stdlib.h>
#include <string.h>
#include <subghz/blocks/encoder.h>
#include <subghz/blocks/math.h>
#include <subghz/subghz_worker.h>
#include <toolbox/manchester_encoder.h>
#include <toolbox/pulse_joiner.h>

#include "../shim/worker.h"

#define BYTES_CAPACITY  256
#define PULSES_CAPACITY 2048

static void put_pulse(void* context, bool level, uint32_t duration) {
    UNUSED(context);
    put_number(NULL, level ? (int64_t)duration : -(int64_t)duration);
}

static void digest(Words* words) {
    const char* kind = next_name(words);
    uint16_t generator = next_number_between(words, 0, UINT16_MAX);
    uint16_t key = next_number_between(words, 0, UINT16_MAX);
    uint8_t bytes[BYTES_CAPACITY];
    size_t size = next_hex(words, bytes, sizeof(bytes));
    if(strcmp(kind, "8") == 0) {
        put_number("sum", subghz_protocol_blocks_lfsr_digest8(bytes, size, generator, key));
    } else if(strcmp(kind, "8-reflected") == 0) {
        put_number("sum", subghz_protocol_blocks_lfsr_digest8_reflect(bytes, size, generator, key));
    } else if(strcmp(kind, "16") == 0) {
        put_number("sum", subghz_protocol_blocks_lfsr_digest16(bytes, size, generator, key));
    } else {
        refuse("there is no digest %s", kind);
    }
}

static void spread(Words* words) {
    bool is_right = strcmp(next_name(words), "right") == 0;
    size_t count = next_number_between(words, 1, BYTES_CAPACITY * 8);
    uint32_t length = next_number_between(words, 1, 100000);
    uint8_t bytes[BYTES_CAPACITY];
    if(next_hex(words, bytes, sizeof(bytes)) * 8 < count) refuse("there are not so many bits");
    static LevelDuration upload[PULSES_CAPACITY];
    size_t size = subghz_protocol_blocks_get_upload_from_bit_array(
        bytes,
        count,
        upload,
        PULSES_CAPACITY,
        length,
        is_right ? SubGhzProtocolBlockAlignBitRight : SubGhzProtocolBlockAlignBitLeft);
    open_list("pulses");
    for(size_t i = 0; i < size; i++) {
        put_pulse(NULL, level_duration_get_level(upload[i]), level_duration_get_duration(upload[i]));
    }
    close_list();
}

// As a timer gives them: how long the first of two lasts, and how long both do.
static void join(Words* words) {
    Pulses pulses = rest_as_pulses(words);
    PulseJoiner* joiner = pulse_joiner_alloc();
    open_list("pulses");
    for(size_t i = 0; i + 1 < pulses.count; i += 2) {
        size_t first = labs(pulses.items[i]);
        size_t both = first + labs(pulses.items[i + 1]);
        if(pulse_joiner_push_pulse(joiner, pulses.items[i] > 0, both, first)) {
            size_t period, high;
            pulse_joiner_pop_pulse(joiner, &period, &high);
            put_pulse(NULL, true, high);
            put_pulse(NULL, false, period - high);
        }
    }
    close_list();
}

static void stop_worker(void* context, uint32_t value) {
    UNUSED(value);
    subghz_worker_stop(context);
}

static void filter(Words* words) {
    uint16_t shortest = next_number_between(words, 0, UINT16_MAX);
    Pulses pulses = rest_as_pulses(words);
    SubGhzWorker* worker = subghz_worker_alloc();
    subghz_worker_set_filter(worker, shortest);
    subghz_worker_set_pair_callback(worker, put_pulse);
    subghz_worker_start(worker);
    for(size_t i = 0; i < pulses.count; i++) {
        subghz_worker_rx_callback(pulses.items[i] > 0, labs(pulses.items[i]), worker);
    }
    // It looks again every 10 milliseconds when nothing is left.
    worker_plan(100, stop_worker, worker, 0);
    open_list("pulses");
    worker_run(0);
    close_list();
}

static void put_step(ManchesterEncoderResult result, uint32_t half) {
    bool is_high = result == ManchesterEncoderResultShortHigh || result == ManchesterEncoderResultLongHigh;
    bool is_long = result == ManchesterEncoderResultLongLow || result == ManchesterEncoderResultLongHigh;
    put_pulse(NULL, is_high, is_long ? 2 * half : half);
}

static void manchester(Words* words) {
    uint32_t half = next_number_between(words, 1, 100000);
    ManchesterEncoderState state;
    manchester_encoder_reset(&state);
    ManchesterEncoderResult result;
    open_list("pulses");
    for(const char* bit = next_name(words); *bit; bit++) {
        while(!manchester_encoder_advance(&state, *bit == '1', &result)) {
            put_step(result, half);
        }
        put_step(result, half);
    }
    put_step(manchester_encoder_finish(&state), half);
    close_list();
}

static void put_key(CliAnsiParserResult heard) {
    if(!heard.is_done) return;
    open_list(NULL);
    put_number(NULL, heard.result.modifiers);
    put_number(NULL, heard.result.key);
    close_list();
}

// What is in one word comes at once, and after each of them nothing comes for a moment.
static void keys(Words* words) {
    CliAnsiParser* parser = cli_ansi_parser_alloc();
    open_list("keys");
    while(more_words(words)) {
        uint8_t bytes[BYTES_CAPACITY];
        size_t size = next_hex(words, bytes, sizeof(bytes));
        for(size_t i = 0; i < size; i++) {
            put_key(cli_ansi_parser_feed(parser, bytes[i]));
        }
        put_key(cli_ansi_parser_feed_timeout(parser));
    }
    close_list();
}

void answer_library(Words* words) {
    static const struct {
        const char* name;
        void (*answer)(Words* words);
    } questions[] = {
        {"digest", digest},
        {"filter", filter},
        {"join", join},
        {"keys", keys},
        {"manchester", manchester},
        {"spread", spread},
    };
    const char* question = next_name(words);
    for(size_t i = 0; i < COUNT_OF(questions); i++) {
        if(strcmp(questions[i].name, question) == 0) {
            questions[i].answer(words);
            return;
        }
    }
    refuse("library cannot %s", question);
}
