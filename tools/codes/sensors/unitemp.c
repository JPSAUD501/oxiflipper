// SPDX-License-Identifier: GPL-3.0-only

// The firmware and the sensors that Unitemp talks to. record.py says what is asked, a line for each thing, and what
// comes out are the fields of a case.
//
// has KEY BYTES         what the chip on I2C answers after KEY was written. A KEY of one byte is also a register, and
//                       those after it follow. "-" is what it answers before it was told anything.
// turns KEY AT BYTES    writing KEY changes what is at the register AT.
// lengths US...         how long the line of a DHT is low and high by turns, from its answer on.
// spi BYTES             what an SPI chip says.
// chip ADDRESS MEMORY   a chip on the 1-Wire bus.

#include "unitemp.h"
#include "interfaces/I2CSensor.h"
#include "interfaces/OneWireSensor.h"

#include <stdarg.h>

const GpioPin gpio_ext_pa7 = {GPIOA, LL_GPIO_PIN_7}, gpio_ext_pa6 = {GPIOA, LL_GPIO_PIN_6},
              gpio_ext_pa4 = {GPIOA, LL_GPIO_PIN_4}, gpio_ext_pb3 = {GPIOB, LL_GPIO_PIN_3},
              gpio_ext_pb2 = {GPIOB, LL_GPIO_PIN_2}, gpio_ext_pc3 = {GPIOC, LL_GPIO_PIN_3},
              gpio_ext_pc1 = {GPIOC, LL_GPIO_PIN_1}, gpio_ext_pc0 = {GPIOC, LL_GPIO_PIN_0},
              gpio_ibutton = {GPIOB, LL_GPIO_PIN_14};
const FuriHalI2cBusHandle furi_hal_i2c_handle_external;
const FuriHalSpiBusHandle furi_hal_spi_bus_handle_external;
const NotificationSequence sequence_display_backlight_enforce_on, sequence_display_backlight_enforce_auto;

typedef struct {
    uint8_t bytes[64];
    size_t count;
} Bytes;

static Bytes hex(const char* text) {
    Bytes found = {0};
    unsigned byte;
    while(sscanf(text + found.count * 2, "%2x", &byte) == 1) found.bytes[found.count++] = byte;
    return found;
}

static bool is_same(const Bytes* a, const Bytes* b) {
    return a->count == b->count && !memcmp(a->bytes, b->bytes, a->count);
}

static uint32_t now = 100000;

uint32_t furi_get_tick(void) {
    return now++;
}

void furi_delay_ms(uint32_t ms) {
    now += ms;
}

bool furi_hal_power_is_otg_enabled(void) {
    return true;
}

void furi_hal_power_enable_otg(void) {
}

void furi_hal_power_disable_otg(void) {
}

// Everything that was written, each thing once.
static Bytes wrote[64];
static size_t wrote_count;

static void log_written(const Bytes* written) {
    if(!written->count) return;
    for(size_t i = 0; i < wrote_count; i++) {
        if(is_same(&wrote[i], written)) return;
    }
    wrote[wrote_count++] = *written;
}

static struct {
    Bytes key, answer;
} has[32];
static size_t has_count;
static struct {
    Bytes key, at, answer;
} turns[8];
static size_t turns_count;
static Bytes last;

static bool i2c_write(const uint8_t* start, size_t start_count, const uint8_t* data, size_t count) {
    if(!has_count) return false;
    last = (Bytes){.count = start_count + count};
    memcpy(last.bytes, start, start_count);
    if(count) memcpy(last.bytes + start_count, data, count);
    log_written(&last);
    for(size_t i = 0; i < turns_count; i++) {
        if(!is_same(&turns[i].key, &last)) continue;
        for(size_t j = 0; j < has_count; j++) {
            if(is_same(&has[j].key, &turns[i].at)) has[j].answer = turns[i].answer;
        }
    }
    return true;
}

static bool i2c_answer(const Bytes* key, uint8_t* data, size_t size) {
    for(size_t i = 0; i < has_count; i++) {
        size_t skip = 0;
        if(!is_same(&has[i].key, key)) {
            if(key->count != 1 || has[i].key.count != 1 || key->bytes[0] < has[i].key.bytes[0]) continue;
            skip = key->bytes[0] - has[i].key.bytes[0];
        }
        if(skip + size > has[i].answer.count) continue;
        memcpy(data, has[i].answer.bytes + skip, size);
        return true;
    }
    return false;
}

bool furi_hal_i2c_is_device_ready(const FuriHalI2cBusHandle* bus, uint8_t address, uint32_t ms) {
    return has_count;
}

bool furi_hal_i2c_tx(const FuriHalI2cBusHandle* bus, uint8_t address, const uint8_t* data, size_t size, uint32_t ms) {
    return i2c_write(data, size, NULL, 0);
}

bool furi_hal_i2c_rx(const FuriHalI2cBusHandle* bus, uint8_t address, uint8_t* data, size_t size, uint32_t ms) {
    const Bytes nothing = {0};
    return i2c_answer(&last, data, size) || i2c_answer(&nothing, data, size);
}

bool furi_hal_i2c_read_mem(
    const FuriHalI2cBusHandle* bus, uint8_t address, uint8_t at, uint8_t* data, size_t size, uint32_t ms) {
    return i2c_write(&at, 1, NULL, 0) && i2c_answer(&last, data, size);
}

bool furi_hal_i2c_write_mem(
    const FuriHalI2cBusHandle* bus, uint8_t address, uint8_t at, const uint8_t* data, size_t size, uint32_t ms) {
    return i2c_write(&at, 1, data, size);
}

static Bytes spi;

bool furi_hal_spi_bus_rx(const FuriHalSpiBusHandle* bus, uint8_t* data, size_t size, uint32_t ms) {
    memcpy(data, spi.bytes, size);
    return true;
}

static int lengths[128];
static size_t lengths_count;

// Each look at the pin takes a microsecond. The sensor lets the line high for 30 of them before it answers.
bool furi_hal_gpio_read(const GpioPin* pin) {
    static int at;
    int rest = at++ - 30;
    if(rest < 0) return true;
    for(size_t i = 0; i < lengths_count; i++) {
        if(rest < lengths[i]) return i % 2;
        rest -= lengths[i];
    }
    // The last bit ends as the others, with the line low.
    return rest >= 50;
}

static struct {
    Bytes address, memory;
    bool is_out;
} chips[8];
static size_t chips_count;
static Bytes sent;
static int search_bit = -1, search_read;

bool onewire_host_reset(OneWireHost* host) {
    log_written(&sent);
    sent.count = 0;
    search_bit = -1;
    return chips_count;
}

void onewire_host_write(OneWireHost* host, uint8_t byte) {
    sent.bytes[sent.count++] = byte;
    if(sent.count == 1 && byte == 0xF0) {
        search_bit = search_read = 0;
        for(size_t i = 0; i < chips_count; i++) chips[i].is_out = false;
    }
}

void onewire_host_read_bytes(OneWireHost* host, uint8_t* data, uint16_t count) {
    memset(data, 0xFF, count);
    for(size_t i = 0; i < chips_count; i++) {
        bool is_meant = sent.bytes[0] == 0x55 && !memcmp(sent.bytes + 1, chips[i].address.bytes, 8);
        if(is_meant && sent.count == 10 && sent.bytes[9] == 0xBE) memcpy(data, chips[i].memory.bytes, count);
    }
}

static bool address_bit(size_t chip) {
    return chips[chip].address.bytes[search_bit / 8] >> (search_bit % 8) & 1;
}

// Whoever says 0 pulls the line down, and the others do not notice.
bool onewire_host_read_bit(OneWireHost* host) {
    bool line = true;
    for(size_t i = 0; i < chips_count; i++) {
        if(!chips[i].is_out) line = line && address_bit(i) != search_read;
    }
    search_read = !search_read;
    return line;
}

void onewire_host_write_bit(OneWireHost* host, bool bit) {
    for(size_t i = 0; i < chips_count; i++) {
        if(address_bit(i) != bit) chips[i].is_out = true;
    }
    search_bit++;
}

uint8_t onewire_host_read(OneWireHost* host) {
    return 0xFF;
}

struct FuriString {
    char text[4096];
};

FuriString* furi_string_alloc(void) {
    return calloc(1, sizeof(FuriString));
}

FuriString* furi_string_alloc_set_str(const char* text) {
    FuriString* string = furi_string_alloc();
    strcpy(string->text, text);
    return string;
}

void furi_string_free(FuriString* string) {
    free(string);
}

const char* furi_string_get_cstr(const FuriString* string) {
    return string->text;
}

size_t furi_string_search_char(const FuriString* string, char letter, size_t from) {
    const char* found = from < strlen(string->text) ? strchr(string->text + from, letter) : NULL;
    return found ? found - string->text : (size_t)-1;
}

// The one file, whichever it is.
static char file[4096];

Stream* file_stream_alloc(Storage* storage) {
    return (Stream*)file;
}

bool file_stream_open(Stream* stream, const char* path, int access, int mode) {
    if(mode == FSOM_CREATE_ALWAYS) file[0] = 0;
    return true;
}

size_t stream_size(Stream* stream) {
    return strlen(file);
}

size_t stream_read(Stream* stream, uint8_t* data, size_t size) {
    memcpy(data, file, size);
    return size;
}

size_t stream_write_format(Stream* stream, const char* format, ...) {
    va_list values;
    va_start(values, format);
    int count = vsprintf(file + strlen(file), format, values);
    va_end(values);
    return count;
}

static void print_quoted(const char* key, const char* text) {
    printf("%s: \"", key);
    for(; *text; text++) {
        if(*text == '\n') {
            printf("\\n");
        } else {
            putchar(*text);
        }
    }
    printf("\"\n");
}

static void print_bytes(const Bytes* bytes) {
    for(size_t i = 0; i < bytes->count; i++) printf("%02X", bytes->bytes[i]);
}

static void measure(void) {
    static const char* names[] = {"ok", "timeout", "early", "checksum", "error", "polling", "inactive"};
    unitemp_sensors_load();
    unitemp_sensors_init();
    Sensor* sensor = unitemp_sensor_getActive(0);
    // Some take several turns, and until the last one they say that they are not ready.
    for(int turn = 0; turn < 8; turn++) {
        now += sensor->type->pollingInterval;
        sensor->status = sensor->type->interface->updater(sensor);
        if(sensor->status != UT_SENSORSTATUS_POLLING && sensor->status != UT_SENSORSTATUS_EARLYPOOL) break;
    }
    log_written(&sent);
    printf("status: %s\n", names[sensor->status]);
    if(sensor->status == UT_SENSORSTATUS_OK) {
        SensorDataType has_what = sensor->type->datatype;
        if(has_what & UT_TEMPERATURE) printf("temperature: %.9g\n", sensor->temp);
        if(has_what & UT_HUMIDITY) printf("humidity: %.9g\n", sensor->hum);
        if(has_what & UT_PRESSURE) printf("pressure: %.9g\n", sensor->pressure);
        if(has_what & UT_CO2) printf("co2: %.9g\n", sensor->co2);
    }
    if(!wrote_count) return;
    printf("wrote:");
    for(size_t i = 0; i < wrote_count; i++) {
        putchar(' ');
        print_bytes(&wrote[i]);
    }
    putchar('\n');
}

static void print_room(const char* name, const Interface* interface) {
    printf("room for %s:", name);
    const GPIO* pin;
    for(uint8_t i = 0; (pin = unitemp_gpio_getAviablePort(interface, i, NULL)); i++) printf(" %d", pin->num);
    putchar('\n');
}

static void list(void) {
    unitemp_sensors_load();
    unitemp_sensors_init();
    print_room("single wire", &SINGLE_WIRE);
    print_room("one wire", &ONE_WIRE);
    print_room("spi", &SPI);
    printf("room for i2c: %s\n", unitemp_gpio_getAviablePort(&I2C, 0, NULL) ? "yes" : "no");
    unitemp_sensors_save();
    print_quoted("saved", file);
}

static void settings(void) {
    app->settings = (UnitempSettings){.infinityBacklight = true, .pressure_unit = UT_PRESSURE_MM_HG};
    unitemp_loadSettings();
    unitemp_saveSettings();
    print_quoted("saved", file);
}

static void search(void) {
    OneWireBus* bus = uintemp_onewire_bus_alloc(unitemp_gpio_getFromInt(17));
    unitemp_onewire_bus_init(bus);
    unitemp_onewire_bus_enum_init(bus);
    uint8_t* found;
    while((found = unitemp_onewire_bus_enum_next(bus))) {
        Bytes address = {.count = 8};
        memcpy(address.bytes, found, 8);
        printf("found: ");
        print_bytes(&address);
        putchar('\n');
    }
}

static void kinds(void) {
    for(uint8_t i = 0; i < unitemp_sensors_getTypesCount(); i++) {
        const SensorType* type = unitemp_sensors_getTypes()[i];
        printf(
            "kind: %s, %s, %s%s%s%s, %d ms",
            type->typename,
            type->interface->name,
            type->datatype & UT_TEMPERATURE ? "t" : "",
            type->datatype & UT_HUMIDITY ? "h" : "",
            type->datatype & UT_PRESSURE ? "p" : "",
            type->datatype & UT_CO2 ? "c" : "",
            type->pollingInterval);
        if(type->interface == &I2C) {
            I2CSensor instance = {0};
            Sensor sensor = {.type = type, .instance = &instance};
            type->allocator(&sensor, "");
            printf(", %X to %X", instance.minI2CAdr, instance.maxI2CAdr);
        }
        putchar('\n');
    }
}

static void units(float temperature, float humidity, float pressure) {
    Sensor sensor = {.temp = temperature, .hum = humidity};
    unitemp_calculate_heat_index(&sensor);
    printf("heat index: %.9g\n", sensor.heat_index);
    uintemp_celsiumToFarengate(&sensor);
    printf("fahrenheit: %.9g\n", sensor.temp);
    void (*const convert[])(Sensor*) = {
        unitemp_pascalToMmHg, unitemp_pascalToInHg, unitemp_pascalToKPa, unitemp_pascalToHPa};
    printf("pressures:");
    for(size_t i = 0; i < 4; i++) {
        sensor.pressure = pressure;
        convert[i](&sensor);
        printf(" %.9g", sensor.pressure);
    }
    putchar('\n');
}

float hc_sr04_us_to_m(uint32_t us);

int main(int count, char** words) {
    app = calloc(1, sizeof(Unitemp));
    char line[1024];
    while(fgets(line, sizeof(line), stdin)) {
        char key[64], at[64], bytes[256];
        if(!strncmp(line, "file ", 5)) {
            strcat(file, line + 5);
        } else if(sscanf(line, "has %63s %255s", key, bytes) == 2) {
            has[has_count].key = hex(key);
            has[has_count++].answer = hex(bytes);
        } else if(sscanf(line, "turns %63s %63s %255s", key, at, bytes) == 3) {
            turns[turns_count].key = hex(key);
            turns[turns_count].at = hex(at);
            turns[turns_count++].answer = hex(bytes);
        } else if(sscanf(line, "spi %255s", bytes) == 1) {
            spi = hex(bytes);
        } else if(sscanf(line, "chip %63s %255s", key, bytes) == 2) {
            chips[chips_count].address = hex(key);
            chips[chips_count++].memory = hex(bytes);
        } else if(!strncmp(line, "lengths ", 8)) {
            for(char* word = strtok(line + 8, " \n"); word; word = strtok(NULL, " \n")) {
                lengths[lengths_count++] = atoi(word);
            }
        }
    }
    const char* what = words[1];
    if(!strcmp(what, "measure")) measure();
    if(!strcmp(what, "list")) list();
    if(!strcmp(what, "settings")) settings();
    if(!strcmp(what, "search")) search();
    if(!strcmp(what, "kinds")) kinds();
    if(!strcmp(what, "units")) units(atof(words[2]), atof(words[3]), atof(words[4]));
    if(!strcmp(what, "distance")) printf("meters: %.9g\n", hc_sr04_us_to_m(atoi(words[2])));
}
