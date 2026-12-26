// SPDX-License-Identifier: GPL-3.0-only

#include <stdio.h>

#include "instruments.h"

int main(void) {
    for(int i = 0; i < INSTRUMENTS_COUNT; i++) {
        const INSTRUMENT* instrument = &Instruments[i];
        for(int v = 0; v < instrument->variations_count; v++) {
            const VARIATION* variation = &instrument->variations[v];
            for(int t = 0; t < variation->tunings_count; t++) {
                const TUNING* tuning = &variation->tunings[t];
                printf("\n[%s %s %.20s]\n", instrument->label, variation->label, tuning->label);
                for(int n = 0; n < tuning->notes_count; n++) printf("note: %.3f\n", tuning->notes[n].frequency);
            }
        }
    }
}
