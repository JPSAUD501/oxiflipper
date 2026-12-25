// SPDX-License-Identifier: GPL-3.0-only
//
// Taps with these gaps between them, in milliseconds, and what BPM Tapper shows after each: how many taps, how many gaps
// it has, the last one, the beats per minute, twice as many, and half of them.

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#define FURI_LOG_D(...)
typedef void FuriMutex;

#include "queue.inc"
#include "state.inc"

static uint32_t now = 1000;

static uint32_t furi_get_tick(void) {
    return now;
}

static void tap(BPMTapper* bpm_state) {
    switch(0) {
    case 0:
#include "tap.inc"
    }
}

int main(int count, char** words) {
    queue gaps;
    init_queue(&gaps);
    BPMTapper state = {.bpm = 120.0, .tap_queue = &gaps};
    tap(&state);
    for(int at = 1; at < count; at++) {
        now += atoi(words[at]);
        tap(&state);
        printf("tap: %d %d %u ", state.taps, gaps.size, state.interval);
        printf("%.2f %.2f %.2f\n", state.bpm, state.bpm * 2, state.bpm / 2);
    }
    return 0;
}
