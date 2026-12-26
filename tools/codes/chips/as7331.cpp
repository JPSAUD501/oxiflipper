// SPDX-License-Identifier: GPL-3.0-only

// The driver of Momentum's UV Meter, over a chip that has the registers of its two modes.
//
// reading: with the gain and the time in milliseconds of the name, the registers that hold them, what the chip counted
//          for each band and for its temperature, and the irradiance of each in microwatts and the degrees that come out.
//          Then, with the eyes free and with the eyes protected, the harm of each band and the seconds that a person can
//          stay.
#include "firmware.h"

#include "AS7331.cpp"

typedef struct {
    double uv_a_eff, uv_b_eff, uv_c_eff, uv_total_eff, t_max;
} UVMeterEffectiveResults;
#include "cut.c"

static uint8_t settings[16];
static uint16_t results[8];
static uint8_t place;

static bool measures() {
    return (settings[0] & 7) == DEVICE_MODE_MEASURE;
}

bool bus_tx(uint8_t address, const uint8_t* data, size_t length) {
    if(address != 0x74 << 1) return false;
    if(length) place = data[0];
    if(length == 2 && (place == 0 || !measures())) settings[place] = data[1];
    return true;
}

bool bus_rx(uint8_t address, uint8_t* data, size_t length) {
    for(size_t at = 0; at < length; at++) {
        if(measures())
            data[at] = place == 0 ? settings[0] : results[place + at / 2] >> 8 * (at % 2);
        else
            data[at] = settings[place + at];
    }
    return true;
}

static void show(const char* key, const AS7331::Results& light, bool eyes) {
    UVMeterEffectiveResults harm = uv_meter_data_calculate_effective_results(&light, eyes);
    printf("%s: %.9g %.9g %.9g", key, harm.uv_a_eff, harm.uv_b_eff, harm.uv_c_eff);
    printf(" %.9g\n", harm.t_max);
}

int main() {
    uint32_t seed = 1;
    for(int at = 0; at < 24; at++) {
        int gain = at % 12, time = at * 4 % 15;
        settings[0] = 0x42, settings[2] = 0x21;
        AS7331 chip(0x74);
        if(!chip.init(0x74)) return 1;
        chip.setGain((as7331_gain_t)gain);
        chip.setIntegrationTime((as7331_integration_time_t)time);
        printf("\n[reading %d %d]\n", 2048 >> gain, 1 << time);
        hex("registers", settings + 6, 3);
        chip.startMeasurement();
        for(int which = 1; which < 5; which++) {
            seed = seed * 1103515245 + 12345;
            results[which] = seed >> 16;
        }
        results[1] &= 0xFFF;
        AS7331::Results light;
        AS7331::RawResults raw;
        double degrees;
        chip.getResults(light, raw);
        chip.getTemperature(degrees);
        printf("raw: %d %d %d %d\n", results[1], raw.uv_a, raw.uv_b, raw.uv_c);
        printf("degrees: %.9g\nlight: %.9g %.9g %.9g\n", degrees, light.uv_a, light.uv_b, light.uv_c);
        show("eyes free", light, false);
        show("eyes protected", light, true);
    }
}
