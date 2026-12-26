// SPDX-License-Identifier: GPL-3.0-only

// The drivers of Momentum's INA Meter, over registers of 16 and of 24 bits.
//
// config: what the driver writes, as register=value, after the model, the two precisions and the averaging of the file
// reading: the shunt and the bus as the registers have them, the resistor, and the current and the voltage that come
//          out
// file: a config.ini that is read, and the config.ini that is written from what it said
#include "firmware.h"

typedef struct Storage Storage;
typedef struct File File;
enum {
    FSAM_READ,
    FSAM_WRITE,
    FSOM_OPEN_EXISTING,
    FSOM_CREATE_ALWAYS
};

#include "app_config.c"
#include "ina209_driver.c"
#include "ina219_driver.c"
#include "ina226_driver.c"
#include "ina228_driver.c"
#include "slice.c"

typedef struct {
    AppConfig config;
    SensorDriver* sensor;
} App;
#include "cut.c"

static uint32_t registers[256];
static uint8_t place;
static bool prints;

bool bus_tx(uint8_t address, const uint8_t* data, size_t length) {
    if(length) place = data[0];
    if(length == 3) {
        registers[place] = data[1] << 8 | data[2];
        if(prints) printf(" %02x=%04x", place, registers[place]);
    }
    return true;
}

bool bus_rx(uint8_t address, uint8_t* data, size_t length) {
    for(size_t at = 0; at < length; at++) data[at] = registers[place] >> 8 * (length - 1 - at);
    return true;
}

static void identity(SensorType type) {
    memset(registers, 0, sizeof(registers));
    if(type == SensorType_INA226) registers[0xFE] = 0x5449, registers[0xFF] = 0x2260;
    if(type == SensorType_INA228) registers[0x3E] = 0x5449, registers[0x3F] = 0x2281;
}

static void config(SensorType type, int voltage, int current, int averaging) {
    App app = {.config = {type, 0x40, 0.1, 0.1, voltage, current, averaging, true}};
    printf(
        "\n[config %s %s %s %s]\nwrites:",
        sensor_type_name(type),
        sensor_precision_name(voltage),
        sensor_precision_name(current),
        sensor_averaging_name(averaging));
    identity(type);
    app_restart_sensor_driver(&app);
    prints = true;
    app.sensor->tick(app.sensor);
    prints = false;
    printf("\n");
}

static void reading(const char* name, SensorDriver* driver, int ready, int flag, int shunt, int bus) {
    static int count;
    driver->tick(driver);
    registers[ready] |= flag;
    printf("\n[reading %d %s]\n", count++, name);
    printf("shunt: %x\nbus: %x\n", registers[shunt], registers[bus]);
    SensorState state;
    driver->tick(driver);
    driver->get_state(driver, &state);
    printf("ohms: %.9g\namperes: %.9g\nvolts: %.9g\n", state.shunt_resistor, state.current, state.voltage);
}

static void file(const char* name, const char* text) {
    AppConfig config;
    app_config_init(&config);
    // Upstream's own is 100000 ohms, which only says that nobody chose one.
    config.shunt_resistor = config.shunt_resistor_alt = 0.1;
    printf("\n[file %s]\n", name);
    quote("read", text);
    app_config_parse(&config, (Slice){text, text + strlen(text)});
    quote("written", app_config_build(&config)->text);
}

int main(void) {
    config(SensorType_INA219, 1, 1, 1);
    for(int type = SensorType_INA226; type <= SensorType_INA228; type++) {
        for(int precision = 0; precision < SensorPrecision_count; precision++) {
            config(type, precision, 3 - precision, precision % 2);
            config(type, precision, precision, 1 - precision % 2);
        }
    }

    static const uint16_t shunts[] = {0, 1, 2000, 8000, 0x7D00, 0xFFFF, 0x8300, 0xE0C0, 0x7FFF, 0x8000};
    static const uint16_t buses[] = {0, 8, 0x5D98, 9584, 0x7FF8, 0x1F40, 0xFFF8, 0x100, 0x2EE0, 0x1230};
    static const double ohms[] = {0.1, 0.002, 0.05, 1, 1000, 0.000001, 0.1, 0.0125, 10, 0.1};
    for(int at = 0; at < 10; at++) {
        identity(SensorType_INA219);
        registers[3] = shunts[at], registers[4] = buses[at];
        reading("INA209", ina209_driver_alloc(&(Ina209Config){0x40, ohms[at]}), 1, 0x20, 3, 4);
        identity(SensorType_INA219);
        registers[1] = shunts[at], registers[2] = buses[at];
        reading("INA219", ina219_driver_alloc(&(Ina219Config){0x40, ohms[at]}), 2, 2, 1, 2);
        identity(SensorType_INA226);
        registers[1] = shunts[at], registers[2] = buses[at];
        Ina226Config ina226 = {.i2c_address = 0x40, .shunt_resistor = ohms[at]};
        reading("INA226", ina226_driver_alloc(&ina226), 6, 8, 1, 2);
        identity(SensorType_INA228);
        registers[4] = shunts[at] << 8 | at << 4, registers[5] = (buses[at] & 0x7FFF) << 8 | at << 4;
        Ina228Config ina228 = {.i2c_address = 0x40, .shunt_resistor = ohms[at], .adc_range = Ina228AdcRange_160mV};
        reading("INA228", ina228_driver_alloc(&ina228), 0x0B, 2, 4, 5);
    }

    file("without anything", "");
    file(
        "of a person",
        "[app]\nledBlinking = 0\n\n[sensor]\nsensorType = INA226\ni2cAddress = 0x45\nshuntResistor = 0.002000\n"
        "altShuntResistor = 0.050000\nvoltagePrecision = Max\ncurrentPrecision = High\nsensorAveraging = Medium\n");
    file(
        "by hand",
        "# mine\r\n  [ sensor ] rest\r\n\tsensorType=INA228\r\ni2cAddress = 65\r\nshuntResistor= 12.5 \r\n");
    file(
        "with mistakes",
        "sensorType = INA226\n[sensor]\nsensorType = ina226\ni2cAddress = 200\nshuntResistor = much\n"
        "voltagePrecision = high\nunknown = 1\ncurrentPrecision\n[app]\nledBlinking = no\n");
    file("in octal", "[sensor]\ni2cAddress = 0101\n[app]\nledBlinking = 0x0\n");
}
