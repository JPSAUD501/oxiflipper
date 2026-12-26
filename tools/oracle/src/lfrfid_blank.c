// SPDX-License-Identifier: GPL-3.0-only
#include "lfrfid_blank.h"

#include <string.h>
#include <wire.h>

#define MICROSECONDS_IN_A_CYCLE 8
#define WORDS_CAPACITY          16
#define BITS_CAPACITY           80

// The bits of a frame, the first one first.
static struct {
    bool bits[BITS_CAPACITY];
    size_t count;
    bool is_open;
    // Until the next start of a frame.
    bool is_bad;
} frame;

static uint32_t blank[WORDS_CAPACITY];
static size_t blank_size;
static Pulses field;

static void add_bit(bool bit) {
    if(frame.count == BITS_CAPACITY) {
        frame.is_bad = true;
    } else {
        frame.bits[frame.count++] = bit;
    }
}

static uint32_t bits_at(size_t from, size_t count) {
    uint32_t value = 0;
    for(size_t i = from; i < from + count; i++) {
        value = value << 1 | frame.bits[i];
    }
    return value;
}

static bool is_between(int32_t value, int32_t low, int32_t high) {
    return value >= low && value <= high;
}

// The T5577 counts the cycles between two gaps: about 24 are a zero, and about 56 a one. The limits are of its datasheet,
// for the fixed bit length that it has when it is new.
static void end_t5577_frame(void) {
    const uint32_t password_is_needed = 1 << 4;
    bool has_password = frame.count == 70;
    // Two bits are a reset, or go back to reading. Nothing else has a meaning.
    if(!has_password && frame.count != 38) return;
    if(!frame.bits[0] || frame.bits[1]) return;
    size_t place = 2;
    if(blank[0] & password_is_needed) {
        if(!has_password || bits_at(place, 32) != blank[7]) return;
    }
    if(has_password) place += 32;
    bool lock = frame.bits[place];
    if(lock) refuse("Momentum locks a block, and this card cannot do that");
    blank[bits_at(place + 33, 3)] = bits_at(place + 1, 32);
}

static void t5577(int32_t cycles) {
    if(cycles < 0) {
        bool is_a_gap = is_between(-cycles, 8, frame.is_open ? 30 : 50);
        if(!frame.is_open) {
            frame.is_open = true;
            frame.count = 0;
            frame.is_bad = false;
        }
        if(!is_a_gap) frame.is_bad = true;
    } else if(frame.is_open) {
        if(is_between(cycles, 16, 31)) {
            add_bit(false);
        } else if(is_between(cycles, 48, 63)) {
            add_bit(true);
        } else if(cycles >= 64) {
            if(!frame.is_bad) end_t5577_frame();
            frame.is_open = false;
        } else {
            frame.is_bad = true;
        }
    }
}

static bool parity_at(size_t from, size_t count) {
    bool parity = false;
    for(size_t i = from; i < from + count; i++) {
        parity ^= frame.bits[i];
    }
    return parity;
}

// A zero, the command, the address and the data. Every part has its parities, and the lowest bit goes first.
#define EM4305_FRAME 57

static void end_em4305_frame(void) {
    static const bool write[4] = {0, 1, 0, 1};
    const uint32_t login_is_needed = 1 << 20;
    if(frame.bits[0] || memcmp(&frame.bits[1], write, sizeof(write)) != 0) return;
    if(frame.bits[9] || frame.bits[10] || parity_at(5, 7)) return;

    const size_t data = 12;
    uint32_t value = 0;
    for(size_t byte = 0; byte < 4; byte++) {
        if(parity_at(data + byte * 9, 9)) return;
        for(size_t bit = 0; bit < 8; bit++) {
            value |= (uint32_t)frame.bits[data + byte * 9 + bit] << (byte * 8 + bit);
        }
    }
    for(size_t bit = 0; bit < 8; bit++) {
        bool parity = frame.bits[data + 36 + bit];
        for(size_t byte = 0; byte < 4; byte++) {
            parity ^= frame.bits[data + byte * 9 + bit];
        }
        if(parity) return;
    }
    if(frame.bits[data + 44]) return;

    size_t address = 0;
    for(size_t bit = 0; bit < 4; bit++) {
        address |= frame.bits[5 + bit] << bit;
    }
    // The number of the card.
    if(address == 1) return;
    if(blank[4] & login_is_needed) return;
    blank[address] = value;
}

// The EM4305 looks every 32 cycles: a one leaves the field on, and a zero turns it off for a while.
static void em4305(int32_t cycles) {
    if(cycles < 0) {
        if(-cycles >= 40) {
            frame.is_open = true;
            frame.count = 0;
            frame.is_bad = false;
        } else if(frame.is_open) {
            add_bit(false);
        }
    } else if(frame.is_open) {
        // What is on after a gap ends the zero, and what is more than that are ones.
        const int32_t rest = 18;
        for(int32_t left = cycles - rest; left >= 16 && frame.count < EM4305_FRAME; left -= 32) {
            add_bit(true);
        }
    }
    if(frame.is_open && !frame.is_bad && frame.count == EM4305_FRAME) {
        end_em4305_frame();
        frame.is_open = false;
    }
}

static void on_field(void* context, int32_t microseconds) {
    void (*card)(int32_t cycles) = context;
    int32_t cycles = microseconds / MICROSECONDS_IN_A_CYCLE;
    add_pulse(&field, cycles > 0, cycles > 0 ? cycles : -cycles);
    card(cycles);
}

size_t next_blank(Words* words) {
    const char* name = next_name(words);
    if(strcmp(name, "t5577") == 0) {
        blank_size = 8;
        field_connect(on_field, t5577);
    } else if(strcmp(name, "em4305") == 0) {
        blank_size = 16;
        field_connect(on_field, em4305);
    } else {
        refuse("there is no blank card %s", name);
    }
    return blank_size;
}

void fill_blank(size_t word, uint32_t value) {
    blank[word] = value;
}

void put_blank(void) {
    put_words("card", blank, blank_size);
    put_pulses("field", &field);
}
