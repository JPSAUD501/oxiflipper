// SPDX-License-Identifier: GPL-3.0-only
// How a blank 125 kHz card is written, and the recordings of a signal.
#include "oracle.h"

#include <furi.h>
#include <furi_hal_rfid.h>
#include <lfrfid/lfrfid_raw_file.h>
#include <lfrfid/tools/em4305.h>
#include <lfrfid/tools/t5577.h>
#include <lfrfid/tools/varint_pair.h>
#include <string.h>

#define RAW_PATH "/ext/in.raw"
// As lfrfid_raw_worker.c has it.
#define RAW_BUFFER_SIZE 2048

// The field while a card is written. Nothing changes it but these calls, and nothing takes time but the delays.
static Pulses field;
static bool is_on;

void furi_hal_rfid_tim_read_start(float frequency, float duty_cycle) {
    if(frequency != 125000 || duty_cycle != 0.5f) refuse("a card is written with another field");
    is_on = true;
}

void furi_hal_rfid_tim_read_pause(void) {
    is_on = false;
}

void furi_hal_rfid_tim_read_continue(void) {
    is_on = true;
}

void furi_hal_rfid_tim_read_stop(void) {
    is_on = false;
}

void furi_hal_rfid_pin_pull_release(void) {
}

void furi_hal_rfid_pins_reset(void) {
}

void furi_delay_us(uint32_t microseconds) {
    add_pulse(&field, is_on, microseconds);
}

// There is nobody who could interrupt.
__FuriCriticalInfo __furi_critical_enter(void) {
    return (__FuriCriticalInfo){0};
}

void __furi_critical_exit(__FuriCriticalInfo info) {
    UNUSED(info);
}

static void t5577(Words* words) {
    LFRFIDT5577 image = {.mask = next_number_between(words, 0, UINT8_MAX)};
    uint8_t password[4];
    size_t password_size = next_hex(words, password, sizeof(password));
    for(size_t i = 0; more_words(words) && i < LFRFID_T5577_BLOCK_COUNT; i++) {
        image.block[i] = next_number_between(words, 0, UINT32_MAX);
    }
    uint32_t number = password[0] << 24 | password[1] << 16 | password[2] << 8 | password[3];
    t5577_write_with_mask(&image, 0, password_size, password_size ? number : 0);
    put_pulses("field", &field);
}

static void em4305(Words* words) {
    LFRFIDEM4305 image = {.mask = next_number_between(words, 0, UINT16_MAX)};
    for(size_t i = 0; more_words(words) && i < EM4x05_WORD_COUNT; i++) {
        image.word[i] = next_number_between(words, 0, UINT32_MAX);
    }
    em4305_write(&image);
    put_pulses("field", &field);
}

static void open_raw(Words* words) {
    Word text = next_word(words);
    card_put(RAW_PATH, text.bytes, text.size);
    LFRFIDRawFile* file = lfrfid_raw_file_alloc(furi_record_open(RECORD_STORAGE));
    furi_check(lfrfid_raw_file_open_read(file, RAW_PATH));

    float frequency, duty_cycle;
    bool is_raw = lfrfid_raw_file_read_header(file, &frequency, &duty_cycle);
    put_bool("is_raw", is_raw);
    if(!is_raw) return;
    put_double("frequency", frequency);
    put_double("duty_cycle", duty_cycle);

    // Until it starts again, or cannot go on.
    bool is_whole = true;
    open_list("waves");
    for(bool pass_end = false;;) {
        uint32_t duration, pulse;
        is_whole = lfrfid_raw_file_read_pair(file, &duration, &pulse, &pass_end);
        if(!is_whole || pass_end) break;
        put_number(NULL, pulse);
        put_number(NULL, duration);
    }
    close_list();
    put_bool("is_whole", is_whole);
}

// As the worker records: one buffer after the other, each as full as it gets. It drops the last one, and here it is there.
static void save_raw(Words* words) {
    LFRFIDRawFile* file = lfrfid_raw_file_alloc(furi_record_open(RECORD_STORAGE));
    furi_check(lfrfid_raw_file_open_write(file, RAW_PATH));
    float frequency = next_number_between(words, 0, 1000000);
    furi_check(lfrfid_raw_file_write_header(file, frequency, 0.5f, RAW_BUFFER_SIZE));

    uint8_t buffer[RAW_BUFFER_SIZE];
    size_t size = 0;
    VarintPair* pair = varint_pair_alloc();
    while(more_words(words)) {
        varint_pair_reset(pair);
        varint_pair_pack(pair, true, next_number_between(words, 0, UINT32_MAX));
        varint_pair_pack(pair, false, next_number_between(words, 0, UINT32_MAX));
        size_t pair_size = varint_pair_get_size(pair);
        if(size + pair_size > sizeof(buffer)) {
            furi_check(lfrfid_raw_file_write_buffer(file, buffer, size));
            size = 0;
        }
        memcpy(buffer + size, varint_pair_get_data(pair), pair_size);
        size += pair_size;
    }
    if(size) furi_check(lfrfid_raw_file_write_buffer(file, buffer, size));
    lfrfid_raw_file_free(file);

    const uint8_t* bytes = card_get(RAW_PATH, &size);
    put_hex("file", bytes, size);
}

void answer_lfrfid_tools(Words* words) {
    const char* question = next_name(words);
    if(strcmp(question, "t5577") == 0) {
        t5577(words);
    } else if(strcmp(question, "em4305") == 0) {
        em4305(words);
    } else if(strcmp(question, "open_raw") == 0) {
        open_raw(words);
    } else if(strcmp(question, "save_raw") == 0) {
        save_raw(words);
    } else {
        refuse("lfrfid_tools cannot %s", question);
    }
}
