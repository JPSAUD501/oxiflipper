// SPDX-License-Identifier: GPL-3.0-only
// A reader that is not Momentum's, at the key of ibutton_key.h. It does what it is told, slot after slot.
#include <furi.h>
#include <furi_hal.h>
#include <furi_hal_resources.h>
#include <stdio.h>
#include <string.h>

#include "ibutton_key.h"

#define SLOTS_CAPACITY 400000
/** A key that is left alone does nothing more after so many microseconds. */
#define LONGEST_REST   1000

typedef struct {
    uint32_t low, look, rest;
    bool looks;
} Slot;

static Slot next_slot(const char* word) {
    Slot slot = {.looks = true};
    char end;
    if(sscanf(word, "%u/%u/%u%c", &slot.low, &slot.look, &slot.rest, &end) == 3) return slot;
    slot = (Slot){0};
    if(sscanf(word, "%u/-/%u%c", &slot.low, &slot.rest, &end) == 2) return slot;
    refuse("%s is not LOW/LOOK/REST or LOW/-/REST", word);
}

// `SLOTS... key KIND ROM [MEMORY]`
void put_slots(Words* words) {
    static Slot slots[SLOTS_CAPACITY];
    static char saw[SLOTS_CAPACITY + 1];
    size_t count = 0;
    for(const char* word = next_name(words); strcmp(word, "key") != 0; word = next_name(words)) {
        if(count == SLOTS_CAPACITY) refuse("that is too much for one reader");
        slots[count++] = next_slot(word);
    }
    next_key(words);

    furi_delay_us(LONGEST_REST);
    for(size_t i = 0; i < count; i++) {
        if(slots[i].low) {
            furi_hal_ibutton_pin_write(false);
            furi_delay_us(slots[i].low);
            furi_hal_ibutton_pin_write(true);
        }
        furi_delay_us(slots[i].look);
        saw[i] = !slots[i].looks || furi_hal_gpio_read(&gpio_ibutton) ? '1' : '0';
        furi_delay_us(MIN(slots[i].rest, (uint32_t)LONGEST_REST));
    }
    furi_delay_us(LONGEST_REST);
    put_text("saw", saw);
    put_key("key");
}
