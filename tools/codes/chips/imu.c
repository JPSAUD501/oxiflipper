// SPDX-License-Identifier: GPL-3.0-only

// The three motion sensors of Momentum's Air Mouse, with the drivers that their makers publish.
//
// setup: the registers that are not zero once a sensor was started, and what was written to its register of commands
// sample: twelve bytes as the sensor has them, first the rotation and then the acceleration, and what they are, as a
//         person holds the board. Upstream gives the acceleration of the two from ST in g and with the scale of 2 g,
//         where the sensor measures up to 4 g, so what is here is half of it.
#include "firmware.h"

#include "imu/bmi160.c"
#include "lib/bmi160-api/bmi160.c"

#include "imu/lsm6ds3trc.c"
#include "lib/lsm6ds3tr-api/lsm6ds3tr-c_reg.c"

#include "imu/lsm6dso.c"
#include "lib/lsm6dso-api/lsm6dso_reg.c"

static uint8_t registers[128];
static uint8_t here, place;
static uint8_t commands[16];
static int sent;

static void start(uint8_t address) {
    here = address;
    memset(registers, 0, sizeof(registers));
    if(address == BMI160_DEV_ADDR) {
        // What it has after a reset, by its datasheet.
        registers[0] = 0xD1, registers[0x40] = 0x28, registers[0x41] = 0x03, registers[0x42] = 0x28;
    } else {
        registers[0x0F] = address == LSM6DS3_DEV_ADDRESS ? LSM6DS3TR_C_ID : LSM6DSO_ID;
        registers[0x12] = 4;
    }
}

bool bus_tx(uint8_t address, const uint8_t* data, size_t length) {
    if(address != here) return false;
    if(length) place = data[0];
    for(size_t at = 1; at < length; at++) {
        uint8_t reg = place + at - 1;
        if(address == BMI160_DEV_ADDR && reg == 0x7E) {
            commands[sent++] = data[at];
            if(data[at] == 0xB6) start(address);
        } else if(address != BMI160_DEV_ADDR && reg == 0x12 && data[at] & 1) {
            start(address);
        } else {
            registers[reg] = data[at];
        }
    }
    return true;
}

bool bus_rx(uint8_t address, uint8_t* data, size_t length) {
    memcpy(data, registers + place, length);
    return true;
}

int main(void) {
    struct imu_t* sensors[] = {&imu_bmi160, &imu_lsm6ds3trc, &imu_lsm6dso};
    static const char* names[] = {"BMI160", "LSM6DS3TR-C", "LSM6DSO"};
    static const uint8_t first[] = {0x0C, 0x22, 0x22};
    uint32_t seed = 1;
    for(int which = 0; which < 3; which++) {
        sent = 0;
        start(sensors[which]->address);
        if(!sensors[which]->begin()) return 1;
        printf("\n[setup %s]\nregisters:", names[which]);
        for(int at = 1; at < 128; at++)
            if(registers[at] && at != 0x0F) printf(" %02x=%02x", at, registers[at]);
        printf("\n");
        if(sent) hex("commands", commands, sent);
        for(int sample = 0; sample < 6; sample++) {
            for(int at = 0; at < 12; at++) {
                seed = seed * 1103515245 + 12345;
                registers[first[which] + at] = seed >> 16;
            }
            if(which) registers[0x1E] = 3;
            double vec[6];
            if(sensors[which]->read(vec) != 3) return 1;
            printf("\n[sample %s %d]\n", names[which], sample);
            hex("bytes", registers + first[which], 12);
            printf("acceleration: %.9g %.9g %.9g\n", vec[0], vec[1], vec[2]);
            printf("rotation: %.9g %.9g %.9g\n", vec[3], vec[4], vec[5]);
        }
    }
}
