// SPDX-License-Identifier: GPL-3.0-only
// What every part of the oracle shares: reading a request, writing an answer, and the files that Momentum sees.
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/** Ends the request with an answer that says what was wrong with it. */
_Noreturn void refuse(const char* format, ...) __attribute__((format(printf, 1, 2)));

/** The words of a request that were not read yet. */
typedef struct {
    char* rest;
} Words;

/** The bytes of one word. They always have a zero after them, which does not count. */
typedef struct {
    char* bytes;
    size_t size;
} Word;

bool more_words(Words* words);
/** Reads a bare word, a "quoted" one with the escapes \n \r \t \" \\ \xNN, or @path for the bytes of a file. */
Word next_word(Words* words);
const char* next_name(Words* words);
int64_t next_number(Words* words);
/** Refuses any other, so that none is cut to fit without a word. */
int64_t next_number_between(Words* words, int64_t least, int64_t most);
/** Bytes written as hex, without spaces. Returns how many there were. */
size_t next_hex(Words* words, uint8_t* bytes, size_t capacity);

/** A pulse: how long the signal was high (positive) or low (negative), in microseconds. */
typedef int32_t Pulse;

typedef struct {
    Pulse* items;
    size_t count;
} Pulses;

/** All the words that are left. */
Pulses rest_as_pulses(Words* words);
/** Two of the same level in a row become one, as they would in the air. */
void add_pulse(Pulses* pulses, bool level, uint32_t duration);

// The answer. Commas take care of themselves. A key of NULL is for an item of a list.
void open_object(const char* key);
void close_object(void);
void open_list(const char* key);
void close_list(void);
void put_number(const char* key, int64_t value);
/** NaN and the infinities become null. */
void put_double(const char* key, double value);
void put_bool(const char* key, bool value);
void put_text(const char* key, const char* value);
void put_bytes_as_text(const char* key, const void* bytes, size_t size);
void put_hex(const char* key, const void* bytes, size_t size);
void put_words(const char* key, const uint32_t* items, size_t count);
void put_pulses(const char* key, const Pulses* pulses);

// The card. It lives in memory, and only as long as the request.
void card_put(const char* path, const void* bytes, size_t size);
/** NULL when there is no such file. */
const uint8_t* card_get(const char* path, size_t* size);

/** What the storage says of the card: an FS_Error. The files are there all the same. */
extern int card_state;

/** What furi_hal_random_get gives each time from now on, instead of the next bytes. */
extern bool is_chance_set;
extern uint32_t chance;
/** Which units the person chose in the settings of the Flipper. */
extern bool imperial_units;
/** How far the counter of a rolling code goes with each press: "Counter Incr." in the radio settings. */
extern int32_t counter_step;
/** What `rand` gives, each time. */
extern int32_t rand_gives;

/** The device as the phone apps see it, for what needs Bluetooth to be on. */
void bluetooth_start(void);

void answer_badusb(Words* words);
void answer_expansion(Words* words);
void answer_gps(Words* words);
void answer_bluetooth(Words* words);
void answer_ccid(Words* words);
void answer_console(Words* words);
void answer_findmy(Words* words);
void answer_infrared(Words* words);
void answer_library(Words* words);
void answer_format(Words* words);
void answer_lfrfid(Words* words);
void answer_lfrfid_tools(Words* words);
void answer_subghz(Words* words);
void answer_subghz_engine(Words* words);
void answer_nfc(Words* words);
void nfc_describe(Words* words);
void answer_ibutton(Words* words);
void answer_nfc_base(Words* words);
void answer_nfc_ultralight(Words* words);
void answer_nfc_felica(Words* words);
void answer_nfc_cards(Words* words);
void answer_nfc_chip(Words* words);
void answer_nfc_desfire(Words* words);
void answer_cc1101(Words* words);
void answer_u2f(Words* words);
void answer_packs(Words* words);
void answer_old_settings(Words* words);
void answer_toolbox(Words* words);
