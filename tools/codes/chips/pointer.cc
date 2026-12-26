// SPDX-License-Identifier: GPL-3.0-only

// The calibration and the pointer of Momentum's Air Mouse, over a sensor that is moved here.
//
// calibration: 200 rotations around the three axes in thousandths of a rad/s, and what is saved from them
// run: what a sensor feels every 10 ms, in thousandths of a m/s2 and of a rad/s, and then how far the pointer goes to
//      the right and down. Upstream takes a slow and even turn for an error of the sensor, so each run turns fast, or
//      not at all.
#include "firmware.h"

static uint8_t saved[24];
static bool has_saved;
#define EXT_PATH(path) path
#define saved_struct_save(path, data, size, kind, version) (memcpy(saved, data, size), true)
#define saved_struct_load(path, data, size, kind, version) (has_saved && memcpy(data, saved, size))

static struct {
    uint32_t CYCCNT;
} cycles, *DWT = &cycles;
#define furi_hal_cortex_instructions_per_microsecond() 64

#include "main_loop.cc"

bool bus_tx(uint8_t address, const uint8_t* data, size_t length) {
    return false;
}
bool bus_rx(uint8_t address, uint8_t* data, size_t length) {
    return false;
}

static int feels[6];

int imu_read(double* vec) {
    for(int at = 0; at < 6; at++) vec[at] = (float)feels[at] / 1000.0f;
    return ACC_DATA_READY | GYR_DATA_READY;
}

static bool move(int8_t x, int8_t y, void* context) {
    printf(" %d %d", x, y);
    return true;
}

static uint32_t seed = 1;
static int noise(int most) {
    seed = seed * 1103515245 + 12345;
    return (int)((seed >> 16) % (2 * most + 1)) - most;
}

typedef void Turn(int step, double* turn);

static void around(int step, double* turn) {
    turn[2] = step >= 40 && step < 140 ? 0.6 : step >= 170 && step < 230 ? -1.1 : 0;
}
static void wave(int step, double* turn) {
    turn[0] = 1.5 * sin(step * 0.07);
    turn[2] = 2.5 * cos(step * 0.05);
}
static void shake(int step, double* turn) {
    turn[0] = 0.35 * sin(step * 0.9);
    turn[1] = 0.4 * sin(step * 1.1);
    turn[2] = 0.35 * cos(step * 0.8);
}
static void wrong(int step, double* turn) {
    turn[0] = 0.02, turn[1] = -0.015, turn[2] = 0.03;
}

static void run(const char* name, Turn* turn, int steps, double tilt) {
    // Where up is, for the sensor.
    double up[3] = {0, sin(tilt) * 9.81, cos(tilt) * 9.81};
    TrackingState tracking;
    tracking.beginTracking();
    printf("\n[run %s]\n", name);
    for(int step = 0; step < steps; step++) {
        double w[3] = {0, 0, 0};
        turn(step, w);
        if(turn != wrong) {
            double x = up[0] - 0.01 * (w[1] * up[2] - w[2] * up[1]);
            double y = up[1] - 0.01 * (w[2] * up[0] - w[0] * up[2]);
            double z = up[2] - 0.01 * (w[0] * up[1] - w[1] * up[0]);
            double length = sqrt(x * x + y * y + z * z) / 9.81;
            up[0] = x / length, up[1] = y / length, up[2] = z / length;
        }
        printf("step:");
        for(int at = 0; at < 6; at++) {
            feels[at] = at < 3 ? lround(up[at] * 1000) + noise(30) : lround(w[at - 3] * 1000) + noise(2);
            printf(" %d", feels[at]);
        }
        cycles.CYCCNT = (step + 1) * 10000 * 64;
        tracking.stepTracking(move, NULL);
        printf("\n");
    }
}

int main() {
    TrackingState learning;
    learning.beginCalibration();
    printf("\n[calibration]\nrotations:");
    bool is_done = false;
    while(!is_done) {
        feels[3] = 21 + noise(9), feels[4] = -7 + noise(40), feels[5] = noise(3);
        printf(" %d %d %d", feels[3], feels[4], feels[5]);
        is_done = learning.stepCalibration();
    }
    learning.saveCalibration();
    printf("\n");
    hex("saved", saved, 24);

    run("around", around, 260, 0);
    run("wave", wave, 260, 0.4);
    run("shake", shake, 200, -0.2);
    run("wrong", wrong, 260, 0);
}
