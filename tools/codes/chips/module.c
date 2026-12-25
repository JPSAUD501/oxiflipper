// SPDX-License-Identifier: GPL-3.0-only

// The motion sensor and the pointer of Momentum's VGM Air Mouse, over the registers of an ICM-42688-P.
//
// setup: the registers of the first bank that are not zero once it measures
// offset: what the sensor says while it is still, on each axis, and the five registers that take it away
// run: how often the computer is told in a second, then what the sensor says for so many samples, a millisecond apart:
//      `hold` has the count, the acceleration and the rotation. After it comes how far the pointer or the wheel went.
//      `wheel` takes the wheel or lets it go.
#include "firmware.h"

#define FuriWaitForever 0
#define FuriFlagWaitAny 0
#define HID_MOUSE_BTN_LEFT 1
#define HID_MOUSE_BTN_RIGHT 2
#define furi_hal_spi_acquire(...)
#define furi_hal_spi_release(...)
#define furi_hal_spi_bus_handle_init(...)
#define furi_hal_spi_bus_handle_deinit(...)
#define furi_hal_gpio_init(...)
#define furi_hal_gpio_add_int_callback(...)
#define furi_hal_gpio_remove_int_callback(...)
#define furi_thread_flags_set(...)
#define furi_thread_get_id(...)
#define furi_thread_alloc_ex(...) NULL
#define furi_thread_start(...)
#define furi_thread_join(...)
#define furi_thread_free(...)
typedef int FuriThread;
static uint32_t furi_thread_flags_wait(uint32_t flags, int options, uint32_t timeout);
#define furi_hal_spi_bus_tx(bus, data, length, timeout) spi_tx(data, length)
#define furi_hal_spi_bus_rx(bus, data, length, timeout) spi_rx(data, length)
static bool spi_tx(const uint8_t* data, size_t length);
static bool spi_rx(uint8_t* data, size_t length);

#include "ICM42688P.c"
#undef TAG
#include "imu_mouse.c"

bool bus_tx(uint8_t address, const uint8_t* data, size_t length) {
    return false;
}
bool bus_rx(uint8_t address, uint8_t* data, size_t length) {
    return false;
}

static uint8_t registers[8][128];
static uint8_t bank, place;
static int waiting;
static ICM42688PFifoPacket packet;

static bool spi_tx(const uint8_t* data, size_t length) {
    place = data[0] & 0x7F;
    if(length < 2) return true;
    if(place == ICM42688_REG_BANK_SEL)
        bank = data[1];
    else if(bank == 0 && place == ICM42688_DEVICE_CONFIG)
        memset(registers, 0, sizeof(registers)), registers[0][ICM42688_WHO_AM_I] = ICM42688_WHOAMI;
    else
        registers[bank][place] = data[1];
    return true;
}

static bool spi_rx(uint8_t* data, size_t length) {
    if(place == ICM42688_FIFO_COUNTH) {
        data[0] = waiting, data[1] = 0;
        waiting = 0;
    } else if(place == ICM42688_FIFO_DATA) {
        memcpy(data, &packet, length);
    } else {
        memcpy(data, registers[bank] + place, length);
    }
    return true;
}

typedef struct {
    int samples;
    int feels[6];
} Hold;
static Hold holds[128];
static int count, now, wheel_on, wheel_off;

static uint32_t furi_thread_flags_wait(uint32_t flags, int options, uint32_t timeout) {
    if(now) printf("\n");
    if(now == count) return ImuMouseStop;
    uint32_t events = ImuMouseNewData;
    if(wheel_on && now == wheel_on) events |= ImuMouseScrollOn, printf("wheel: 1\n");
    if(wheel_off && now == wheel_off) events |= ImuMouseScrollOff, printf("wheel: 0\n");
    const Hold* hold = &holds[now++];
    const int* f = hold->feels;
    waiting = hold->samples;
    packet = (ICM42688PFifoPacket){0x68, f[0], f[1], f[2], f[3], f[4], f[5], 0, 0};
    printf("hold: %d %d %d %d %d %d %d", hold->samples, f[0], f[1], f[2], f[3], f[4], f[5]);
    printf(" moved");
    return events;
}

static bool mouse_move(void* context, int8_t x, int8_t y) {
    printf(" %d %d", x, y);
    return true;
}
static bool mouse_key(void* context, uint8_t button) {
    return true;
}
static bool mouse_scroll(void* context, int8_t value) {
    printf(" %d", value);
    return true;
}

static ImuThread imu;

static void start(int rate, int x, int y, int z) {
    static ImuHidApi hid;
    hid = (ImuHidApi){mouse_move, mouse_key, mouse_key, mouse_scroll, rate};
    imu = (ImuThread){.icm42688p = icm42688p_alloc(NULL, NULL), .hid = &hid};
    icm42688p_init(imu.icm42688p);
    int16_t still[3] = {x, y, z};
    memcpy(registers[0] + ICM42688_GYRO_DATA_X1, still, 6);
}

static void run(const char* name, int rate, int kind, int steps, int on, int off) {
    double up[3] = {0, 0, 2048};
    count = steps, now = 0, wheel_on = on, wheel_off = off;
    for(int step = 0; step < steps; step++) {
        // In rad/s, for 10 ms.
        double w[3] = {0, 0, 0};
        if(step && kind == 0) w[2] = step < 30 ? 1 : step < 45 ? 0 : -3;
        if(step && kind == 1) w[0] = 0.8 * sin(step * 0.2), w[1] = 2 * cos(step * 0.13), w[2] = 1.5 * sin(step * 0.09);
        if(step && kind == 2) w[1] = step < 20 ? -1.5 : step > 60 && step < 90 ? 1.2 : 0;
        double x = up[0] - 0.01 * (w[1] * up[2] - w[2] * up[1]);
        double y = up[1] - 0.01 * (w[2] * up[0] - w[0] * up[2]);
        double z = up[2] - 0.01 * (w[0] * up[1] - w[1] * up[0]);
        up[0] = x, up[1] = y, up[2] = z;
        holds[step].samples = 10;
        for(int at = 0; at < 3; at++) {
            holds[step].feels[at] = lround(up[at]);
            holds[step].feels[3 + at] = lround(w[at] * 180 / M_PI * 32768 / 2000);
        }
    }
    start(rate, 0, 0, 0);
    printf("\n[run %s]\nrate: %d\n", name, rate);
    imu_thread(&imu);
}

int main(void) {
    start(200, 0, 0, 0);
    count = now = 0;
    calibrate_gyro(&imu);
    icm42688_fifo_enable(imu.icm42688p, NULL, NULL);
    printf("\n[setup]\nregisters:");
    for(int at = 0; at < 0x70; at++)
        if(registers[0][at]) printf(" %02x=%02x", at, registers[0][at]);
    printf("\n");

    static const int still[][3] = {{0, 0, 0}, {1, -1, 2}, {33, -47, 12}, {-1000, 1000, 517}, {-20, -300, 7}};
    for(size_t at = 0; at < COUNT_OF(still); at++) {
        start(200, still[at][0], still[at][1], still[at][2]);
        calibrate_gyro(&imu);
        printf("\n[offset %zu]\nstill: %d %d %d\n", at, still[at][0], still[at][1], still[at][2]);
        hex("registers", registers[4] + ICM42688_OFFSET_USER0, 5);
    }

    run("around, on USB", 200, 0, 100, 0, 0);
    run("everywhere, on USB", 200, 1, 120, 0, 0);
    run("everywhere, on Bluetooth", 30, 1, 120, 0, 0);
    run("with the wheel", 200, 2, 120, 10, 100);
}
