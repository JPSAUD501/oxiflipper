// SPDX-License-Identifier: GPL-3.0-only
// What Momentum tells the Sub-GHz chip, inside the Flipper and on a module, and where it lets a person send.
//
//   cc1101 run <inside|module|amplifier|other-select> <step>...
//       reset | sleep | idle | rx | tx | flush-rx | preset <name> | custom <hex> | frequency <hertz> | send <hex>
//       | hear <hex, as the chip has it in its memory> | analyzer <hertz> <wide|narrow>
//   cc1101 check <inside|module> <region> <extended> <bypass> <hertz>...
//   cc1101 real <hertz>...
//   cc1101 strength
//
// The chip is a pretend one that writes down each transfer. It keeps what it is told and does everything at once. There is
// no radio.
#include "oracle.h"

#include <applications/drivers/subghz/cc1101_ext/cc1101_ext.h>
#include <cc1101.h>
#include <furi_hal_cortex.h>
#include <furi_hal_region.h>
#include <furi_hal_resources.h>
#include <furi_hal_rtc.h>
#include <furi_hal_spi.h>
#include <furi_hal_subghz.h>
#include <furi_hal_subghz_i.h>
#include <furi_hal_version.h>
#include <lib/subghz/devices/cc1101_configs.h>
#include <lib/subghz/devices/types.h>
#include <momentum/settings.h>
#include <setjmp.h>
#include <stdio.h>
#include <string.h>
#include <subghz_frequency_analyzer_worker.h>

#include "../shim/worker.h"

#define LINE_ROOM 1024

const GpioPin gpio_cc1101_g0 = {"data"};
const GpioPin gpio_rf_sw_0 = {"switch"};
const GpioPin gpio_ext_pa4 = {"a4"};
const GpioPin gpio_ext_pb2 = {"data"};
const GpioPin gpio_ext_pc3 = {"c3"};
static const GpioPin miso = {"miso"};

const FuriHalSpiBusHandle furi_hal_spi_bus_handle_subghz = {&miso};
const FuriHalSpiBusHandle furi_hal_spi_bus_handle_external = {&miso};
const FuriHalSpiBusHandle furi_hal_spi_bus_handle_external_extra = {&miso};
MomentumSettings momentum_settings;

static struct {
    CC1101State state;
    uint8_t registers[CC1101_FIFO + 1];
    uint8_t strength;
    uint8_t memory[64];
    size_t waiting;
} chip;

static char line[LINE_ROOM];
static size_t line_size;

static void end_line(void) {
    if(line_size) put_text(NULL, line);
    line_size = 0;
}

void furi_hal_gpio_init_simple(const GpioPin* pin, GpioMode mode) {
    (void)pin;
    (void)mode;
}

void furi_hal_gpio_init(const GpioPin* pin, GpioMode mode, GpioPull pull, GpioSpeed speed) {
    (void)pin;
    (void)mode;
    (void)pull;
    (void)speed;
}

void furi_hal_gpio_write(const GpioPin* pin, bool state) {
    char event[32];
    snprintf(event, sizeof(event), "%s=%d", pin->name, state);
    put_text(NULL, event);
}

// The chip is always ready, and its data pin does what the register says.
bool furi_hal_gpio_read(const GpioPin* pin) {
    return pin != &miso && chip.registers[CC1101_IOCFG0] == (CC1101IocfgHW | CC1101_IOCFG_INV);
}

void furi_hal_spi_bus_handle_init(const FuriHalSpiBusHandle* handle) {
    (void)handle;
}

void furi_hal_spi_bus_handle_deinit(const FuriHalSpiBusHandle* handle) {
    (void)handle;
}

void furi_hal_spi_acquire(const FuriHalSpiBusHandle* handle) {
    (void)handle;
}

void furi_hal_spi_release(const FuriHalSpiBusHandle* handle) {
    (void)handle;
    end_line();
}

static void strobe(uint8_t order) {
    switch(order) {
    case CC1101_STROBE_SRES:
        memset(chip.registers, 0, sizeof(chip.registers));
        chip.state = CC1101StateIDLE;
        break;
    case CC1101_STROBE_SRX:
        chip.state = CC1101StateRX;
        break;
    case CC1101_STROBE_STX:
        chip.state = CC1101StateTX;
        break;
    case CC1101_STROBE_SIDLE:
        chip.state = CC1101StateIDLE;
        break;
    }
}

static uint8_t status(uint8_t address) {
    switch(address) {
    case CC1101_STATUS_RSSI:
        return chip.strength;
    case CC1101_STATUS_RXBYTES:
        return chip.waiting;
    default:
        return 0;
    }
}

bool furi_hal_spi_bus_trx(
    const FuriHalSpiBusHandle* handle,
    const uint8_t* tx,
    uint8_t* rx,
    size_t size,
    uint32_t timeout) {
    (void)handle;
    (void)timeout;
    static size_t taken;

    // One word for each call, and one line for as long as the chip is selected.
    if(line_size + 2 * size + 2 > sizeof(line)) refuse("a transfer of %zu bytes does not fit", size);
    if(line_size) line[line_size++] = ' ';
    // What goes out while something is read means nothing, and Momentum sets only some of it.
    bool is_read = !tx || (tx[0] & CC1101_READ);
    for(size_t i = 0; i < size; i++) {
        bool counts = !is_read || (tx && i == 0);
        line_size += snprintf(line + line_size, sizeof(line) - line_size, "%02X", counts ? tx[i] : 0);
    }

    uint8_t header = tx ? tx[0] : CC1101_FIFO | CC1101_READ | CC1101_BURST;
    uint8_t address = header & CC1101_FIFO;
    bool is_order = address >= CC1101_STROBE_SRES && address <= CC1101_STROBE_SNOP;
    CC1101Status state = {.STATE = chip.state, .FIFO_BYTES_AVAILABLE = 15};
    size_t from = 0;
    if(tx) {
        if(is_order && size == 1) strobe(address);
        if(!is_order && !(header & CC1101_READ) && size == 2) chip.registers[address] = tx[1];
        taken = 0;
        memcpy(rx, &state, 1);
        from = 1;
    }
    for(size_t i = from; i < size; i++) {
        if(!(header & CC1101_READ)) {
            memcpy(&rx[i], &state, 1);
        } else if(address == CC1101_FIFO) {
            rx[i] = taken < chip.waiting ? chip.memory[taken++] : 0;
        } else {
            rx[i] = is_order ? status(address) : chip.registers[address];
        }
    }
    return true;
}

// Time stands still, so nothing expires.
FuriHalCortexTimer furi_hal_cortex_timer_get(uint32_t timeout_us) {
    return (FuriHalCortexTimer){.value = timeout_us};
}

bool furi_hal_cortex_timer_is_expired(FuriHalCortexTimer timer) {
    (void)timer;
    return false;
}

bool furi_hal_rtc_is_flag_set(FuriHalRtcFlag flag) {
    (void)flag;
    return false;
}

FuriMutex* furi_mutex_alloc(FuriMutexType type) {
    static uint8_t mutex;
    (void)type;
    return (FuriMutex*)&mutex;
}

FuriStatus furi_mutex_acquire(FuriMutex* mutex, uint32_t timeout) {
    (void)mutex;
    (void)timeout;
    return FuriStatusOk;
}

FuriStatus furi_mutex_release(FuriMutex* mutex) {
    (void)mutex;
    return FuriStatusOk;
}

static FuriHalVersionRegion region;

FuriHalVersionRegion furi_hal_version_get_hw_region(void) {
    return region;
}

// The frequency analyzer looks at one frequency, first with a wide filter and then with a narrow one. It never ends, so it
// is left while it listens.
static uint32_t scanned;
static int listens_left;
static jmp_buf left;

SubGhzSetting* subghz_txrx_get_setting(SubGhzTxRx* txrx) {
    (void)txrx;
    return NULL;
}

size_t subghz_setting_get_frequency_count(SubGhzSetting* setting) {
    (void)setting;
    return 1;
}

uint32_t subghz_setting_get_frequency(SubGhzSetting* setting, size_t index) {
    (void)setting;
    (void)index;
    return scanned;
}

void furi_delay_ms(uint32_t milliseconds) {
    if(milliseconds == 2 && --listens_left == 0) longjmp(left, 1);
}

static void analyze(bool narrow) {
    static SubGhzLastSettings settings = {.frequency_analyzer_trigger = -93.0f};
    static SubGhz app = {.last_settings = &settings};
    // Strong enough to be looked at again.
    chip.strength = 0;
    listens_left = narrow ? 2 : 1;
    subghz_frequency_analyzer_worker_start(subghz_frequency_analyzer_worker_alloc(&app));
    if(!setjmp(left)) worker_run(0);
}

static const uint8_t* preset(const char* name) {
    static const struct {
        const char* name;
        const uint8_t* registers;
    } presets[] = {
        {"AM270", subghz_device_cc1101_preset_ook_270khz_async_regs},
        {"AM650", subghz_device_cc1101_preset_ook_650khz_async_regs},
        {"FM238", subghz_device_cc1101_preset_2fsk_dev2_38khz_async_regs},
        {"FM476", subghz_device_cc1101_preset_2fsk_dev47_6khz_async_regs},
        {"MSK", subghz_device_cc1101_preset_msk_99_97kb_async_regs},
        {"GFSK", subghz_device_cc1101_preset_gfsk_9_99kb_async_regs},
    };
    for(size_t i = 0; i < sizeof(presets) / sizeof(presets[0]); i++) {
        if(strcmp(presets[i].name, name) == 0) return presets[i].registers;
    }
    refuse("there is no preset %s", name);
}

// The same calls for the chip inside and for the one on a module.
typedef struct {
    void (*reset)(void);
    void (*sleep)(void);
    void (*idle)(void);
    void (*rx)(void);
    bool (*tx)(void);
    void (*flush_rx)(void);
    void (*load)(const uint8_t*);
    uint32_t (*tune)(uint32_t);
    void (*write)(const uint8_t*, uint8_t);
    void (*read)(uint8_t*, uint8_t*);
} Driver;

static const Driver inside = {
    furi_hal_subghz_reset,
    furi_hal_subghz_sleep,
    furi_hal_subghz_idle,
    furi_hal_subghz_rx,
    furi_hal_subghz_tx,
    furi_hal_subghz_flush_rx,
    furi_hal_subghz_load_custom_preset,
    furi_hal_subghz_set_frequency_and_path,
    furi_hal_subghz_write_packet,
    furi_hal_subghz_read_packet,
};

static const Driver module = {
    subghz_device_cc1101_ext_reset,
    subghz_device_cc1101_ext_sleep,
    subghz_device_cc1101_ext_idle,
    subghz_device_cc1101_ext_rx,
    subghz_device_cc1101_ext_tx,
    subghz_device_cc1101_ext_flush_rx,
    subghz_device_cc1101_ext_load_custom_preset,
    subghz_device_cc1101_ext_set_frequency,
    subghz_device_cc1101_ext_write_packet,
    subghz_device_cc1101_ext_read_packet,
};

static void run_step(const Driver* driver, const char* step, Words* words) {
    uint8_t bytes[256] = {0};
    if(strcmp(step, "reset") == 0) {
        driver->reset();
    } else if(strcmp(step, "sleep") == 0) {
        driver->sleep();
    } else if(strcmp(step, "idle") == 0) {
        driver->idle();
    } else if(strcmp(step, "rx") == 0) {
        driver->rx();
    } else if(strcmp(step, "tx") == 0) {
        if(!driver->tx()) refuse("it may not send there");
    } else if(strcmp(step, "flush-rx") == 0) {
        driver->flush_rx();
    } else if(strcmp(step, "preset") == 0) {
        driver->load(preset(next_name(words)));
    } else if(strcmp(step, "custom") == 0) {
        next_hex(words, bytes, sizeof(bytes));
        driver->load(bytes);
    } else if(strcmp(step, "frequency") == 0) {
        driver->tune(next_number(words));
    } else if(strcmp(step, "send") == 0) {
        size_t size = next_hex(words, bytes, 63);
        driver->write(bytes, size);
    } else if(strcmp(step, "hear") == 0) {
        chip.waiting = next_hex(words, chip.memory, sizeof(chip.memory));
        uint8_t size;
        driver->read(bytes, &size);
        char event[4 + 2 * sizeof(chip.memory)] = "< ";
        for(size_t i = 0; i < size; i++) {
            snprintf(event + 2 + 2 * i, 3, "%02X", bytes[i]);
        }
        put_text(NULL, event);
    } else if(strcmp(step, "analyzer") == 0) {
        scanned = next_number(words);
        analyze(strcmp(next_name(words), "narrow") == 0);
    } else {
        refuse("there is no step %s", step);
    }
}

static void answer_run(Words* words) {
    const char* place = next_name(words);
    const Driver* driver = strcmp(place, "inside") == 0 ? &inside : &module;
    open_list("events");
    if(driver == &inside) {
        furi_hal_subghz_set_extended_range(true);
        furi_hal_subghz_set_bypass_region(true);
        furi_hal_subghz_init();
    } else {
        if(strcmp(place, "other-select") == 0) momentum_settings.spi_cc1101_handle = SpiExtra;
        SubGhzDeviceConf conf = {
            .ver = 1,
            .extended_range = true,
            .bypass_region = true,
            .amp_and_leds = strcmp(place, "amplifier") == 0,
        };
        if(!subghz_device_cc1101_ext_alloc(&conf)) refuse("the module is not there");
    }
    while(more_words(words)) {
        const char* step = next_name(words);
        char event[32];
        snprintf(event, sizeof(event), "> %s", step);
        put_text(NULL, event);
        run_step(driver, step, words);
    }
    end_line();
    close_list();
}

static void answer_check(Words* words) {
    static const char* const answers[] = {
        [SubGhzTxAllowed] = "allowed",
        [SubGhzTxBlockedRegionNotProvisioned] = "unknown-place",
        [SubGhzTxBlockedRegion] = "outside-bands",
        [SubGhzTxBlockedDefault] = "outside-range",
        [SubGhzTxUnsupported] = "unsupported",
    };
    bool is_module = strcmp(next_name(words), "module") == 0;
    region = next_number_between(words, 0, 255);
    bool extended = next_number_between(words, 0, 1);
    bool bypass = next_number_between(words, 0, 1);
    furi_hal_region_init();
    furi_hal_subghz_set_extended_range(extended);
    furi_hal_subghz_set_bypass_region(bypass);
    open_list("events");
    if(is_module) {
        SubGhzDeviceConf conf = {.ver = 1, .extended_range = extended, .bypass_region = bypass};
        subghz_device_cc1101_ext_alloc(&conf);
    }
    close_list();
    open_list("answers");
    while(more_words(words)) {
        uint32_t hertz = next_number(words);
        put_text(
            NULL,
            answers[is_module ? subghz_device_cc1101_ext_check_tx(hertz) : furi_hal_subghz_check_tx(hertz)]);
    }
    close_list();
}

void answer_cc1101(Words* words) {
    const char* what = next_name(words);
    if(strcmp(what, "run") == 0) {
        answer_run(words);
    } else if(strcmp(what, "check") == 0) {
        answer_check(words);
    } else if(strcmp(what, "real") == 0) {
        uint32_t real[64];
        size_t count = 0;
        open_list("events");
        while(more_words(words) && count < 64) {
            real[count++] = cc1101_set_frequency(&furi_hal_spi_bus_handle_subghz, next_number(words));
        }
        end_line();
        close_list();
        open_list("hertz");
        for(size_t i = 0; i < count; i++) {
            put_number(NULL, real[i]);
        }
        close_list();
    } else if(strcmp(what, "strength") == 0) {
        double strengths[256];
        open_list("events");
        for(size_t i = 0; i < 256; i++) {
            chip.strength = i;
            strengths[i] = furi_hal_subghz_get_rssi();
        }
        close_list();
        open_list("dbm");
        for(size_t i = 0; i < 256; i++) {
            put_double(NULL, strengths[i]);
        }
        close_list();
    } else {
        refuse("the CC1101 cannot %s", what);
    }
}
