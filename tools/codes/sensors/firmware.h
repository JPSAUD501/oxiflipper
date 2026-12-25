// SPDX-License-Identifier: GPL-3.0-only

// What Unitemp wants from the firmware, for a computer. record.py puts it in the place of every header of the firmware.
// What the bus, the pin and the file do is in unitemp.c.

#pragma once

#include <endian.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// The one of the firmware clears what it gives.
#define malloc(size) calloc(1, size)
#define UNUSED(x) (void)(x)
#define furi_check(x) UNUSED(x)
#define FURI_LOG_D(...) ((void)0)
#define FURI_LOG_E(...) ((void)0)
#define FURI_LOG_I(...) ((void)0)
#define FURI_LOG_W(...) ((void)0)
#define __disable_irq() ((void)0)
#define __enable_irq() ((void)0)
#define READ_BIT(from, bit) ((from) & (bit))
#define CLEAR_BIT(from, bit) ((from) &= ~(bit))
#define EXT_PATH(path) "/ext/" path

typedef void Gui, ViewDispatcher, NotificationApp, Widget, Popup, Storage, View, VariableItem, VariableItemList;
typedef struct {
    int nothing;
} Icon, NotificationSequence;
extern const NotificationSequence sequence_display_backlight_enforce_on, sequence_display_backlight_enforce_auto;
enum { ViewDispatcherTypeFullscreen };
#define RECORD_GUI "gui"
#define RECORD_NOTIFICATION "notification"
#define RECORD_STORAGE "storage"

uint32_t furi_get_tick(void);
void furi_delay_ms(uint32_t ms);

typedef struct {
    int port;
    uint16_t pin;
} GpioPin;
enum { GPIOA, GPIOB, GPIOC };
enum {
    LL_GPIO_PIN_0 = 1 << 0,
    LL_GPIO_PIN_1 = 1 << 1,
    LL_GPIO_PIN_2 = 1 << 2,
    LL_GPIO_PIN_3 = 1 << 3,
    LL_GPIO_PIN_4 = 1 << 4,
    LL_GPIO_PIN_6 = 1 << 6,
    LL_GPIO_PIN_7 = 1 << 7,
    LL_GPIO_PIN_13 = 1 << 13,
    LL_GPIO_PIN_14 = 1 << 14,
};
extern const GpioPin gpio_ext_pa7, gpio_ext_pa6, gpio_ext_pa4, gpio_ext_pb3, gpio_ext_pb2, gpio_ext_pc3, gpio_ext_pc1,
    gpio_ext_pc0, gpio_ibutton;
enum { GpioModeOutputOpenDrain, GpioModeOutputPushPull, GpioModeAnalog, GpioPullUp, GpioPullNo };
enum { GpioSpeedLow, GpioSpeedVeryHigh, LL_GPIO_PULL_UP };
#define LL_GPIO_SetPinPull(...) ((void)0)
#define furi_hal_gpio_init(...) ((void)0)
#define furi_hal_gpio_write(...) ((void)0)
bool furi_hal_gpio_read(const GpioPin* pin);

bool furi_hal_power_is_otg_enabled(void);
void furi_hal_power_enable_otg(void);
void furi_hal_power_disable_otg(void);

typedef struct {
    int nothing;
} FuriHalI2cBusHandle;
extern const FuriHalI2cBusHandle furi_hal_i2c_handle_external;
#define furi_hal_i2c_acquire(bus) UNUSED(bus)
#define furi_hal_i2c_release(bus) UNUSED(bus)
bool furi_hal_i2c_is_device_ready(const FuriHalI2cBusHandle* bus, uint8_t address, uint32_t ms);
bool furi_hal_i2c_tx(const FuriHalI2cBusHandle* bus, uint8_t address, const uint8_t* data, size_t size, uint32_t ms);
bool furi_hal_i2c_rx(const FuriHalI2cBusHandle* bus, uint8_t address, uint8_t* data, size_t size, uint32_t ms);
bool furi_hal_i2c_read_mem(
    const FuriHalI2cBusHandle* bus, uint8_t address, uint8_t at, uint8_t* data, size_t size, uint32_t ms);
bool furi_hal_i2c_write_mem(
    const FuriHalI2cBusHandle* bus, uint8_t address, uint8_t at, const uint8_t* data, size_t size, uint32_t ms);

typedef struct {
    const GpioPin* cs;
} FuriHalSpiBusHandle;
extern const FuriHalSpiBusHandle furi_hal_spi_bus_handle_external;
#define furi_hal_spi_bus_handle_init(bus) UNUSED(bus)
#define furi_hal_spi_bus_handle_deinit(bus) UNUSED(bus)
#define furi_hal_spi_acquire(bus) UNUSED(bus)
#define furi_hal_spi_release(bus) UNUSED(bus)
bool furi_hal_spi_bus_rx(const FuriHalSpiBusHandle* bus, uint8_t* data, size_t size, uint32_t ms);

typedef struct OneWireHost OneWireHost;
typedef enum { OneWireHostSearchModeConditional, OneWireHostSearchModeNormal } OneWireHostSearchMode;
OneWireHost* onewire_host_alloc(const GpioPin* pin);
bool onewire_host_reset(OneWireHost* host);
bool onewire_host_read_bit(OneWireHost* host);
uint8_t onewire_host_read(OneWireHost* host);
void onewire_host_read_bytes(OneWireHost* host, uint8_t* data, uint16_t count);
void onewire_host_write_bit(OneWireHost* host, bool bit);
void onewire_host_write(OneWireHost* host, uint8_t byte);
void onewire_host_reset_search(OneWireHost* host);
bool onewire_host_search(OneWireHost* host, uint8_t* found, OneWireHostSearchMode mode);

typedef struct FuriString FuriString;
FuriString* furi_string_alloc(void);
FuriString* furi_string_alloc_set_str(const char* text);
void furi_string_free(FuriString* string);
const char* furi_string_get_cstr(const FuriString* string);
size_t furi_string_search_char(const FuriString* string, char letter, size_t from);
#define furi_string_printf(...) ((void)0)

typedef struct Stream Stream;
enum { FSAM_READ_WRITE, FSOM_CREATE_ALWAYS, FSOM_OPEN_EXISTING, FSE_NOT_EXIST };
Stream* file_stream_alloc(Storage* storage);
bool file_stream_open(Stream* stream, const char* path, int access, int mode);
#define file_stream_get_error(stream) FSE_NOT_EXIST
#define file_stream_close(stream) UNUSED(stream)
#define stream_free(stream) UNUSED(stream)
#define storage_common_mkdir(...) ((void)0)
size_t stream_size(Stream* stream);
size_t stream_read(Stream* stream, uint8_t* data, size_t size);
size_t stream_write_format(Stream* stream, const char* format, ...);
