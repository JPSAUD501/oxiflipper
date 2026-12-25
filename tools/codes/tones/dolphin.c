// SPDX-License-Identifier: GPL-3.0-only

// Each key: its two tones in hertz, where 0 is none, how many pulses it has, where 0 is as long as the key is down, how
// long a pulse and the gap after it are in milliseconds, and its name.

#include <stdint.h>
#include <stdio.h>

#include "dtmf_dolphin_data.c"

int main(void) {
    for(int section = 0; section <= DTMF_DOLPHIN_TONE_BLOCK_MISC; section++) {
        dtmf_dolphin_data_set_current_section(section);
        printf("\n[%s]\n", current_scene_data->name);
        for(int at = 0; at < current_scene_data->tone_count; at++) {
            DTMFDolphinTones* key = &current_scene_data->tones[at];
            printf("key: %.0f %.0f %d %d", key->frequency_1, key->frequency_2, key->pulses, key->pulse_ms);
            printf(" %d %s\n", key->gap_duration, key->name);
        }
    }
}
