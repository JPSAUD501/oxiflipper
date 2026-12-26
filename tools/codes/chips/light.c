// SPDX-License-Identifier: GPL-3.0-only

// The two sensors of Momentum's Lightmeter, what it makes of their light, and its file.
//
// sensor: the light for the two bytes in the name
// camera: for the light, and the places of the aperture and of the speed in their lists, the exposure value, the time,
//         the aperture, and the nearest ones of the lists. Upstream counts the ISO twice in both, so only ISO 100 is
//         right, and only that is here.
// file: the file of some choices, as places in the lists
#include "firmware.h"

#include "BH1750.c"
#undef I2C_BUS
#undef I2C_TIMEOUT
#include "MAX44009.c"

#include "numbers.c"

#include "lightmeter_helper.c"

static uint8_t answer[256];
static uint8_t place;

bool bus_tx(uint8_t address, const uint8_t* data, size_t length) {
    if(length) place = data[0];
    return true;
}

// The BH1750 has no registers, so its answer is under the last command.
bool bus_rx(uint8_t address, uint8_t* data, size_t length) {
    for(size_t at = 0; at < length; at++) data[at] = answer[(uint8_t)(place + at)];
    return true;
}

// The text format of the firmware, as far as this file needs it.
typedef struct FlipperFormat FlipperFormat;
typedef struct {
    int32_t iso, nd, aperture, dome, backlight, measurement_resolution, lux_only, device_addr, sensor_type;
} LightMeterConfig;
typedef struct {
    LightMeterConfig* config;
    void* storage;
    FuriString* cfg_path;
} LightMeterApp;
static FuriString* written;
#define APP_PATH_DIR ""
#define storage_common_mkdir(...)
#define flipper_format_file_alloc(...) NULL
#define flipper_format_free(...)
#define flipper_format_file_open_always(...) (written = furi_string_alloc())
#define flipper_format_write_header_cstr(file, name, version) \
    furi_string_cat_printf(written, "Filetype: %s\nVersion: %d\n", name, version)
#define flipper_format_write_int32(file, key, value, count) \
    furi_string_cat_printf(written, "%s: %ld\n", key, (long)*(value))
#include "cut.c"

static void sensor(const char* name, uint8_t mode, uint16_t raw) {
    float lux = -1;
    if(mode) {
        bh1750_init_with_addr(0x23);
        bh1750_set_mode(mode);
        answer[mode] = raw >> 8, answer[mode + 1] = raw;
        bh1750_read_light(&lux);
    } else {
        max44009_init_with_addr(0x4A);
        answer[3] = raw >> 8, answer[4] = raw;
        max44009_read_light(&lux);
    }
    printf("\n[sensor %s %04x]\nlux: %.9g\n", name, raw, (double)lux);
}

static void camera(float lux, int aperture, int speed) {
    float ev = lux2ev(lux, ISO_100);
    // As draw_top_row has them.
    int iso_val = iso_numbers[ISO_100];
    float speed_val = 100 * pow(aperture_numbers[aperture], 2) / (double)iso_val / pow(2, ev);
    float aperture_val = sqrt(pow(2, ev) * (double)iso_val * (double)speed_numbers[speed] / 100);
    printf("\n[camera %g %d %d]\n", (double)lux, aperture, speed);
    printf("ev: %.9g\ntime: %.9g\nf: %.9g\n", (double)ev, (double)speed_val, (double)aperture_val);
    if(speed_val > speed_numbers[0] && speed_val <= speed_numbers[SPEED_NUM - 1])
        printf("nearest time: %.9g\n", (double)normalizeTime(speed_val));
    if(aperture_val > aperture_numbers[0] && aperture_val <= aperture_numbers[AP_NUM - 1])
        printf("nearest f: %.9g\n", (double)normalizeAperture(aperture_val));
}

int main(void) {
    // The first one is the example of the datasheet of the BH1750.
    static const uint16_t lights[] = {0x8390, 0, 1, 0x0114, 0x7FFF, 0xFFFE};
    for(size_t at = 0; at < COUNT_OF(lights); at++) {
        sensor("BH1750 Low", ONETIME_LOW_RES_MODE, lights[at]);
        sensor("BH1750 High", ONETIME_HIGH_RES_MODE, lights[at]);
        sensor("BH1750 Highest", ONETIME_HIGH_RES_MODE_2, lights[at]);
    }
    static const uint16_t halves[] = {0, 0x0001, 0x0100, 0x5A07, 0x880F, 0xE80F, 0xEF0F, 0x1F0F};
    for(size_t at = 0; at < COUNT_OF(halves); at++) sensor("MAX44009", 0, halves[at]);

    static const float lux[] = {0.5, 3, 40, 320, 1000, 25000, 98000};
    for(size_t at = 0; at < COUNT_OF(lux); at++)
        for(int choice = 0; choice < 3; choice++)
            camera(lux[at], (at * 2 + choice * 5) % AP_NUM, (at * 3 + choice * 7) % SPEED_NUM);

    LightMeterConfig configs[] = {
        {4, 0, 3, 0, 0, 1, 0, 0, 0},
        {14, 12, 14, 1, 1, 2, 1, 1, 1},
        {0, 3, 0, 1, 0, 0, 1, 0, 1},
    };
    for(size_t at = 0; at < COUNT_OF(configs); at++) {
        LightMeterApp app = {0};
        FuriString path = {0};
        app.cfg_path = &path;
        lightmeter_app_set_config(&app, &configs[at]);
        const LightMeterConfig* c = &configs[at];
        printf("\n[file %zu]\nplaces: %d %d %d", at, c->iso, c->nd, c->aperture);
        printf(" %d %d %d", c->dome, c->backlight, c->measurement_resolution);
        printf(" %d %d %d\n", c->lux_only, c->device_addr, c->sensor_type);
        quote("text", written->text);
    }
}
