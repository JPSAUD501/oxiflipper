// SPDX-License-Identifier: GPL-3.0-only

// The regions of Momentum's FM Transmitter, in kHz: the lowest, the highest and the step.
//
// What it writes to the chip is not here: it is the frequency itself where the chip has registers of another shape, so
// the transmitter is compared with the datasheet of the KT0803 alone.
#include "firmware.h"

bool bus_tx(uint8_t address, const uint8_t* data, size_t length) {
    return false;
}
bool bus_rx(uint8_t address, uint8_t* data, size_t length) {
    return false;
}

#include "cut.c"

static int khz(float mhz) {
    return lround((double)mhz * 1000);
}

int main(void) {
    for(size_t at = 0; at < REGION_COUNT; at++) {
        const RegionConfig* region = &regions[at];
        printf("\n[region %s]\n", region->name);
        printf("khz: %d %d %d\n", khz(region->min_freq), khz(region->max_freq), khz(region->step));
    }
}
