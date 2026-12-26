// SPDX-License-Identifier: GPL-3.0-only
#include "wire.h"

#include <furi.h>
#include <furi_hal.h>
#include <furi_hal_resources.h>
#include <furi_hal_rfid.h>

#define CYCLES_IN_A_MICROSECOND 64

const GpioPin gpio_ibutton;

static uint32_t now;

// The bus. Whoever pulls it down wins.
static WireOther other;
static void* other_context;
static bool flipper_pulls, other_pulls;

static GpioExtiCallback on_edge;
static void* on_edge_context;
static bool edges_are_heard;

void wire_connect(WireOther new_other, void* context) {
    other = new_other;
    other_context = context;
}

static bool is_high(void) {
    return !flipper_pulls && !other_pulls;
}

static void tick(void) {
    now++;
    if(!other) return;
    bool was_high = is_high();
    other_pulls = other(other_context, now, flipper_pulls);
    // An interrupt can itself wait, and then nothing interrupts it.
    static bool interrupted;
    if(is_high() != was_high && on_edge && edges_are_heard && !interrupted) {
        interrupted = true;
        on_edge(on_edge_context);
        interrupted = false;
    }
}

void wire_wait_ticks(uint32_t ticks) {
    if(!other) {
        now += ticks;
        return;
    }
    while(ticks--) {
        tick();
    }
}

void furi_delay_us(uint32_t microseconds) {
    wire_wait_ticks(microseconds * WIRE_TICKS_IN_A_MICROSECOND);
}

uint32_t cycles_now(void) {
    tick();
    return now * (CYCLES_IN_A_MICROSECOND / WIRE_TICKS_IN_A_MICROSECOND);
}

uint32_t furi_hal_cortex_instructions_per_microsecond(void) {
    return CYCLES_IN_A_MICROSECOND;
}

void furi_hal_gpio_write(const GpioPin* pin, bool high) {
    UNUSED(pin);
    flipper_pulls = !high;
}

bool furi_hal_gpio_read(const GpioPin* pin) {
    UNUSED(pin);
    return is_high();
}

void furi_hal_gpio_init(const GpioPin* pin, GpioMode mode, GpioPull pull, GpioSpeed speed) {
    UNUSED(pin);
    UNUSED(pull);
    UNUSED(speed);
    edges_are_heard = mode == GpioModeInterruptRiseFall;
}

void furi_hal_gpio_add_int_callback(const GpioPin* pin, GpioExtiCallback callback, void* context) {
    UNUSED(pin);
    on_edge = callback;
    on_edge_context = context;
}

void furi_hal_gpio_remove_int_callback(const GpioPin* pin) {
    UNUSED(pin);
    on_edge = NULL;
}

// The mode of the pin says the same.
void furi_hal_gpio_enable_int_callback(const GpioPin* pin) {
    UNUSED(pin);
}

void furi_hal_gpio_disable_int_callback(const GpioPin* pin) {
    UNUSED(pin);
}

void furi_hal_ibutton_pin_configure(void) {
    flipper_pulls = false;
}

void furi_hal_ibutton_pin_reset(void) {
    flipper_pulls = false;
}

void furi_hal_ibutton_pin_write(const bool state) {
    flipper_pulls = !state;
}

// The field.
static FieldChange field_change;
static void* field_context;
static bool field_on;
static uint32_t field_since;

void field_connect(FieldChange change, void* context) {
    field_change = change;
    field_context = context;
}

static void turn_field(bool on) {
    int32_t microseconds = (now - field_since) / WIRE_TICKS_IN_A_MICROSECOND;
    if(field_change && microseconds) field_change(field_context, field_on ? microseconds : -microseconds);
    field_on = on;
    field_since = now;
}

void furi_hal_rfid_tim_read_start(float frequency, float duty_cycle) {
    furi_check(frequency == 125000 && duty_cycle == 0.5f);
    field_since = now;
    field_on = true;
}

void furi_hal_rfid_tim_read_pause(void) {
    turn_field(false);
}

void furi_hal_rfid_tim_read_continue(void) {
    turn_field(true);
}

void furi_hal_rfid_tim_read_stop(void) {
    turn_field(false);
}

void furi_hal_rfid_pins_reset(void) {
}

void furi_hal_rfid_pin_pull_release(void) {
}

void furi_hal_rfid_pin_pull_pulldown(void) {
}

// The wire has no key that sends by itself, so the comparator that hears one stays quiet. `ibutton decode` feeds the
// decoders of such keys.
void furi_hal_rfid_comp_start(void) {
}

void furi_hal_rfid_comp_stop(void) {
}

void furi_hal_rfid_comp_set_callback(FuriHalRfidCompCallback callback, void* context) {
    UNUSED(callback);
    UNUSED(context);
}
