// SPDX-License-Identifier: GPL-3.0-only
// Momentum's driver of the NFC chip, with a chip in front of it that only remembers what it is told. Every transfer of the
// SPI is in the answer, and so is every pulse that the driver plays itself.
#include "oracle.h"

#include <digital_signal/digital_sequence.h>
#include <digital_signal/digital_signal_i.h>
#include <furi_hal_nfc_i.h>
#include <furi_hal_resources.h>
#include <signal_reader/signal_reader.h>
#include <stdio.h>
#include <string.h>

#define FIFO_CAPACITY     512
#define TRANSFER_CAPACITY (2 * FIFO_CAPACITY + 16)

#define IRQ (&gpio_nfc_irq_rfid_pull)

static int chip_port, bus_port;
const GpioPin gpio_nfc_irq_rfid_pull = {&chip_port, 1};
const GpioPin gpio_spi_r_mosi = {&bus_port, 1};
static const GpioPin select_pin = {&bus_port, 2};
const FuriHalSpiBusHandle furi_hal_spi_bus_handle_nfc = {.mosi = &gpio_spi_r_mosi, .cs = &select_pin};

/** The chip. Its registers start as the data sheet says that they do. */
static struct {
    uint8_t registers[128];
    uint8_t test;
    uint32_t happened;
    uint8_t fifo[FIFO_CAPACITY];
    size_t fifo_size;
    uint8_t fifo_bits;
    uint8_t supply;
    /** The transfer that goes on: what was sent, and what came back. */
    uint8_t sent[TRANSFER_CAPACITY];
    size_t sent_size;
    uint8_t got[TRANSFER_CAPACITY];
    size_t got_size;
} chip;

static uint32_t flags;
static GpioExtiCallback on_irq;

static void reset_registers(void) {
    static const struct {
        uint8_t address, value;
    } defaults[] = {
        {0x03, 0x08}, {0x0C, 0x2C}, {0x0D, 0xD8}, {0x0F, 0x08}, {0x15, 0x80}, {0x28, 0x70}, {0x29, 0x70}, {0x2A, 0x33},
        {0x2B, 0x33}, {0x3F, 0x2A}, {0x4C, 0x93}, {0x55, 0x33}, {0x68, 0x10}, {0x69, 0x7C},
    };
    uint8_t operation = chip.registers[0x02];
    memset(chip.registers, 0, sizeof(chip.registers));
    for(size_t i = 0; i < COUNT_OF(defaults); i++) {
        chip.registers[defaults[i].address] = defaults[i].value;
    }
    chip.registers[0x02] = operation;
    chip.test = 0;
}

static bool line_is_high(void) {
    uint32_t mask;
    memcpy(&mask, &chip.registers[0x16], sizeof(mask));
    return chip.happened & ~mask;
}

static void happen(uint32_t interrupts) {
    chip.happened |= interrupts;
    if(line_is_high() && on_irq) on_irq(NULL);
}

static void run_command(uint8_t command) {
    switch(command) {
    case ST25R3916_CMD_SET_DEFAULT:
        reset_registers();
        break;
    case ST25R3916_CMD_STOP:
        chip.happened = 0;
        chip.fifo_size = 0;
        break;
    case ST25R3916_CMD_CLEAR_FIFO:
        chip.fifo_size = 0;
        break;
    case ST25R3916_CMD_MEASURE_VDD:
        chip.registers[ST25R3916_REG_AD_RESULT] = chip.supply;
        happen(ST25R3916_IRQ_MASK_DCT);
        break;
    case ST25R3916_CMD_TRANSMIT_WITHOUT_CRC:
    case ST25R3916_CMD_TRANSMIT_REQA:
    case ST25R3916_CMD_TRANSMIT_WUPA:
        happen(ST25R3916_IRQ_MASK_TXE);
        break;
    default:
        break;
    }
}

static void write_register(uint8_t address, uint8_t value) {
    bool was_on = chip.registers[ST25R3916_REG_OP_CONTROL] & ST25R3916_REG_OP_CONTROL_en;
    chip.registers[address] = value;
    if(address != ST25R3916_REG_OP_CONTROL) return;
    bool is_on = value & ST25R3916_REG_OP_CONTROL_en;
    uint8_t* display = &chip.registers[ST25R3916_REG_AUX_DISPLAY];
    *display = is_on ? *display | ST25R3916_REG_AUX_DISPLAY_osc_ok : *display & ~ST25R3916_REG_AUX_DISPLAY_osc_ok;
    if(is_on && !was_on) happen(ST25R3916_IRQ_MASK_OSC);
}

/** The transfer is over: does what it asked for, and writes it down. */
static void end_transfer(void) {
    const uint8_t* sent = chip.sent;
    size_t size = chip.sent_size;
    bool is_second = sent[0] == ST25R3916_CMD_SPACE_B_ACCESS;
    if(sent[0] == ST25R3916_CMD_TEST_ACCESS) {
        if(!(sent[1] & 0x40)) chip.test = sent[2];
    } else if(is_second || sent[0] < 0x40) {
        size_t start = is_second ? 2 : 1;
        for(size_t i = start; i < size; i++) {
            write_register((sent[start - 1] & 0x3F) + i - start + 0x40 * is_second, sent[i]);
        }
    } else if(sent[0] == 0x80) {
        if(chip.fifo_size + size - 1 > FIFO_CAPACITY) refuse("the FIFO is full");
        memcpy(chip.fifo + chip.fifo_size, sent + 1, size - 1);
        chip.fifo_size += size - 1;
    } else if(size == 1 && sent[0] >= 0xC0) {
        run_command(sent[0]);
    }

    char line[4 * TRANSFER_CAPACITY + 16];
    size_t end = snprintf(line, sizeof(line), "spi ");
    for(size_t i = 0; i < size; i++) {
        end += snprintf(line + end, sizeof(line) - end, "%02X", sent[i]);
    }
    if(chip.got_size) end += snprintf(line + end, sizeof(line) - end, " gives ");
    for(size_t i = 0; i < chip.got_size; i++) {
        end += snprintf(line + end, sizeof(line) - end, "%02X", chip.got[i]);
    }
    put_text(NULL, line);
}

static uint8_t read_next(size_t at) {
    uint8_t first = chip.sent[0];
    if(first == ST25R3916_CMD_TEST_ACCESS) return chip.test;
    if(first == 0x9F) {
        if(!chip.fifo_size) refuse("the FIFO is empty");
        uint8_t byte = chip.fifo[0];
        memmove(chip.fifo, chip.fifo + 1, --chip.fifo_size);
        return byte;
    }
    bool is_second = first == ST25R3916_CMD_SPACE_B_ACCESS;
    uint8_t address = (chip.sent[is_second] & 0x3F) + at + 0x40 * is_second;
    if(address >= ST25R3916_REG_IRQ_MAIN && address < ST25R3916_REG_IRQ_MAIN + 4) {
        uint32_t shift = 8 * (address - ST25R3916_REG_IRQ_MAIN);
        uint8_t value = chip.happened >> shift;
        chip.happened &= ~(0xFFu << shift);
        return value;
    }
    if(address == ST25R3916_REG_FIFO_STATUS1) return chip.fifo_size;
    if(address == ST25R3916_REG_FIFO_STATUS2) return chip.fifo_size >> 8 << 6 | chip.fifo_bits << 1;
    return chip.registers[address];
}

// The board.

void furi_hal_gpio_init(const GpioPin* pin, GpioMode mode, GpioPull pull, GpioSpeed speed) {
    UNUSED(pin);
    UNUSED(mode);
    UNUSED(pull);
    UNUSED(speed);
}

void furi_hal_gpio_write(const GpioPin* pin, bool level) {
    if(pin != &select_pin) return;
    if(level) {
        end_transfer();
    } else {
        chip.sent_size = 0;
        chip.got_size = 0;
    }
}

bool furi_hal_gpio_read_port_pin(void* port, uint32_t pin) {
    return port == IRQ->port && pin == IRQ->pin && line_is_high();
}

void furi_hal_gpio_add_int_callback(const GpioPin* pin, GpioExtiCallback callback, void* context) {
    UNUSED(pin);
    UNUSED(context);
    on_irq = callback;
}

void furi_hal_gpio_enable_int_callback(const GpioPin* pin) {
    UNUSED(pin);
}

void furi_hal_gpio_remove_int_callback(const GpioPin* pin) {
    UNUSED(pin);
    on_irq = NULL;
}

bool furi_hal_spi_bus_tx(const FuriHalSpiBusHandle* handle, const uint8_t* bytes, size_t size, uint32_t timeout) {
    UNUSED(handle);
    UNUSED(timeout);
    if(chip.sent_size + size > TRANSFER_CAPACITY) refuse("the transfer is too long");
    memcpy(chip.sent + chip.sent_size, bytes, size);
    chip.sent_size += size;
    return true;
}

bool furi_hal_spi_bus_rx(const FuriHalSpiBusHandle* handle, uint8_t* bytes, size_t size, uint32_t timeout) {
    UNUSED(handle);
    UNUSED(timeout);
    for(size_t i = 0; i < size; i++) {
        bytes[i] = chip.got[chip.got_size++] = read_next(i);
    }
    return true;
}

void furi_hal_spi_acquire(const FuriHalSpiBusHandle* handle) {
    UNUSED(handle);
}

void furi_hal_spi_release(const FuriHalSpiBusHandle* handle) {
    UNUSED(handle);
}

void furi_hal_spi_bus_handle_init(const FuriHalSpiBusHandle* handle) {
    UNUSED(handle);
}

void furi_hal_spi_bus_handle_deinit(const FuriHalSpiBusHandle* handle) {
    UNUSED(handle);
}

// The timers of the processor do not talk to the chip.
void furi_hal_nfc_timers_init(void) {
}

void furi_hal_nfc_timers_deinit(void) {
}

// One thread, which nobody interrupts.

FuriThreadId furi_thread_get_current_id(void) {
    return &chip;
}

uint32_t furi_thread_flags_set(FuriThreadId thread, uint32_t set) {
    UNUSED(thread);
    return flags |= set;
}

uint32_t furi_thread_flags_clear(uint32_t cleared) {
    uint32_t before = flags;
    flags &= ~cleared;
    return before;
}

static bool hear_pause(void);

/** What does not happen at once does not happen at all. */
uint32_t furi_thread_flags_wait(uint32_t wanted, uint32_t options, uint32_t timeout) {
    UNUSED(options);
    UNUSED(timeout);
    if(wanted & FuriHalNfcEventInternalTypeTransparentDataReceived) {
        while(!(flags & wanted)) {
            // The person leaves when the reader has no more to say. Otherwise the driver waits for ever.
            if(!hear_pause()) flags |= FuriHalNfcEventInternalTypeAbort;
        }
    }
    uint32_t set = flags;
    if(!(set & wanted)) return FuriFlagErrorTimeout;
    flags &= ~wanted;
    return set;
}

FuriMutex* furi_mutex_alloc(FuriMutexType type) {
    UNUSED(type);
    return (FuriMutex*)&chip;
}

FuriStatus furi_mutex_acquire(FuriMutex* mutex, uint32_t timeout) {
    UNUSED(mutex);
    UNUSED(timeout);
    return FuriStatusOk;
}

FuriStatus furi_mutex_release(FuriMutex* mutex) {
    UNUSED(mutex);
    return FuriStatusOk;
}

FuriThreadId furi_mutex_get_owner(FuriMutex* mutex) {
    UNUSED(mutex);
    return &chip;
}

void furi_delay_ms(uint32_t milliseconds) {
    UNUSED(milliseconds);
}

__FuriCriticalInfo __furi_critical_enter(void) {
    return (__FuriCriticalInfo){0};
}

void __furi_critical_exit(__FuriCriticalInfo info) {
    UNUSED(info);
}

// The pulses that the driver plays on the data line, in ticks of the processor's clock of 64 MHz.

#define SIGNALS 16

struct DigitalSequence {
    const DigitalSignal* signals[SIGNALS];
    Pulses pulses;
};

DigitalSequence* digital_sequence_alloc(uint32_t size, const GpioPin* pin) {
    UNUSED(size);
    UNUSED(pin);
    return calloc(1, sizeof(DigitalSequence));
}

void digital_sequence_free(DigitalSequence* sequence) {
    UNUSED(sequence);
}

void digital_sequence_register_signal(DigitalSequence* sequence, uint8_t index, const DigitalSignal* signal) {
    if(index >= SIGNALS) refuse("too many signals");
    sequence->signals[index] = signal;
}

void digital_sequence_add_signal(DigitalSequence* sequence, uint8_t index) {
    const DigitalSignal* signal = sequence->signals[index];
    bool level = signal->start_level;
    for(uint32_t i = 0; i < signal->size; i++) {
        add_pulse(&sequence->pulses, level, signal->data[i] + 1);
        level = !level;
    }
}

void digital_sequence_transmit(DigitalSequence* sequence) {
    open_list(NULL);
    for(size_t i = 0; i < sequence->pulses.count; i++) {
        put_number(NULL, sequence->pulses.items[i]);
    }
    close_list();
}

void digital_sequence_clear(DigitalSequence* sequence) {
    sequence->pulses.count = 0;
}

// The pauses that the chip hears on the interrupt line, eight places in each byte.

struct SignalReader {
    SignalReaderCallback callback;
    void* context;
};

static SignalReader reader;

SignalReader* signal_reader_alloc(const GpioPin* pin, uint32_t size) {
    UNUSED(pin);
    UNUSED(size);
    return &reader;
}

void signal_reader_free(SignalReader* instance) {
    UNUSED(instance);
}

void signal_reader_set_pull(SignalReader* instance, GpioPull pull) {
    UNUSED(instance);
    UNUSED(pull);
}

void signal_reader_set_polarity(SignalReader* instance, SignalReaderPolarity polarity) {
    UNUSED(instance);
    if(polarity != SignalReaderPolarityNormal) refuse("a pause is not a one any more");
}

void signal_reader_set_sample_rate(SignalReader* instance, SignalReaderTimeUnit unit, uint32_t time) {
    UNUSED(instance);
    UNUSED(unit);
    UNUSED(time);
}

void signal_reader_set_trigger(SignalReader* instance, SignalReaderTrigger trigger) {
    UNUSED(instance);
    UNUSED(trigger);
}

void signal_reader_start(SignalReader* instance, SignalReaderCallback callback, void* context) {
    instance->callback = callback;
    instance->context = context;
}

void signal_reader_stop(SignalReader* instance) {
    UNUSED(instance);
}

/** What the reader still has to say. */
static const uint8_t* pauses;
static size_t pauses_size;

static bool hear_pause(void) {
    if(!pauses_size) return false;
    pauses_size--;
    uint8_t byte = *pauses++;
    SignalReaderEventData data = {&byte, 1};
    reader.callback((SignalReaderEvent){SignalReaderEventTypeHalfBufferFilled, &data}, reader.context);
    return true;
}

// The requests.

/** Reads bytes, and after a slash how many bits they are. */
static size_t read_bits(char* word, uint8_t* bytes, size_t capacity) {
    char* slash = strchr(word, '/');
    if(slash) *slash = 0;
    Words hex = {word};
    size_t size = next_hex(&hex, bytes, capacity);
    if(!slash) return size * 8;
    Words number = {slash + 1};
    return next_number_between(&number, 1, size * 8);
}

static void put_heard(const uint8_t* bytes, size_t bits) {
    char line[2 * FIFO_CAPACITY + 64];
    size_t end = snprintf(line, sizeof(line), "heard ");
    for(size_t i = 0; i < (bits + 7) / 8; i++) {
        end += snprintf(line + end, sizeof(line) - end, "%02X", bytes[i]);
    }
    snprintf(line + end, sizeof(line) - end, "/%zu", bits);
    put_text(NULL, line);
}

static FuriHalNfcTech technology(const char* name) {
    switch(*name) {
    case 'a':
        return FuriHalNfcTechIso14443a;
    case 'b':
        return FuriHalNfcTechIso14443b;
    case 'f':
        return FuriHalNfcTechFelica;
    case 'v':
        return FuriHalNfcTechIso15693;
    default:
        refuse("there is no technology %s", name);
    }
}

static FuriHalNfcError hear(char* what) {
    chip.fifo_bits = 0;
    if(furi_hal_nfc.mode == FuriHalNfcModeListener && furi_hal_nfc.tech == FuriHalNfcTechIso15693) {
        static uint8_t bytes[TRANSFER_CAPACITY];
        pauses = bytes;
        pauses_size = read_bits(what, bytes, sizeof(bytes)) / 8;
    } else {
        size_t bits = read_bits(what, chip.fifo, sizeof(chip.fifo));
        chip.fifo_size = (bits + 7) / 8;
        chip.fifo_bits = bits % 8;
        happen(ST25R3916_IRQ_MASK_RXS | ST25R3916_IRQ_MASK_RXE);
    }
    static uint8_t bytes[FIFO_CAPACITY];
    size_t bits = 0;
    bool is_reader = furi_hal_nfc.mode == FuriHalNfcModePoller;
    FuriHalNfcEvent event = is_reader ? furi_hal_nfc_poller_wait_event(1) : furi_hal_nfc_listener_wait_event(1);
    if(event & FuriHalNfcEventAbortRequest) {
        put_text(NULL, "heard nothing");
        return FuriHalNfcErrorNone;
    }
    FuriHalNfcError error = is_reader ? furi_hal_nfc_poller_rx(bytes, sizeof(bytes), &bits) :
                                        furi_hal_nfc_listener_rx(bytes, sizeof(bytes), &bits);
    if(error == FuriHalNfcErrorNone) put_heard(bytes, bits);
    return error;
}

static FuriHalNfcError be_a(char* what) {
    uint8_t uid[10], atqa[2], sak;
    char* second = strchr(what, ':');
    char* third = second ? strchr(second + 1, ':') : NULL;
    if(!third) refuse("a card of type A is NUMBER:ATQA:SAK");
    *second++ = 0;
    *third++ = 0;
    size_t size = next_hex(&(Words){what}, uid, sizeof(uid));
    next_hex(&(Words){second}, atqa, sizeof(atqa));
    next_hex(&(Words){third}, &sak, 1);
    return furi_hal_nfc_iso14443a_listener_set_col_res_data(uid, size, atqa, sak);
}

static FuriHalNfcError be_f(char* what) {
    uint8_t all[18];
    if(next_hex(&(Words){what}, all, sizeof(all)) != sizeof(all)) refuse("a FeliCa card has 18 bytes");
    // The two bytes of the system code go to the chip in the order in which they are in memory.
    uint16_t system;
    memcpy(&system, all, sizeof(system));
    return furi_hal_nfc_felica_listener_set_sensf_res_data(all + 2, 8, all + 10, 8, system);
}

static FuriHalNfcError talk(const char* name, char* what) {
    static uint8_t bytes[TRANSFER_CAPACITY];
    if(strcmp(name, "hear") == 0) return hear(what);
    if(strcmp(name, "be-a") == 0) return be_a(what);
    if(strcmp(name, "be-f") == 0) return be_f(what);
    if(strcmp(name, "reader") == 0) return furi_hal_nfc_set_mode(FuriHalNfcModePoller, technology(what));
    if(strcmp(name, "card") == 0) return furi_hal_nfc_set_mode(FuriHalNfcModeListener, technology(what));
    if(strcmp(name, "ask") == 0) {
        size_t bits = read_bits(what, bytes, sizeof(bytes));
        return furi_hal_nfc_poller_tx(bytes, bits);
    }
    if(strcmp(name, "ask-number") == 0) {
        size_t bits = read_bits(what, bytes, sizeof(bytes));
        return furi_hal_nfc_iso14443a_tx_sdd_frame(bytes, bits);
    }
    if(strcmp(name, "ask-own") == 0) {
        size_t bits = read_bits(what, bytes, sizeof(bytes));
        return furi_hal_nfc_iso14443a_poller_tx_custom_parity(bytes, bits);
    }
    if(strcmp(name, "answer") == 0) {
        size_t bits = read_bits(what, bytes, sizeof(bytes));
        return furi_hal_nfc_listener_tx(bytes, bits);
    }
    if(strcmp(name, "answer-own") == 0) {
        uint8_t parity[TRANSFER_CAPACITY / 8];
        char* second = strchr(what, ':');
        if(!second) refuse("an answer with a parity of its own is BYTES:PARITY");
        *second++ = 0;
        size_t bits = read_bits(what, bytes, sizeof(bytes));
        next_hex(&(Words){second}, parity, sizeof(parity));
        return furi_hal_nfc_iso14443a_listener_tx_custom_parity(bytes, parity, bits);
    }
    refuse("there is no step %s", name);
}

static FuriHalNfcError act(const char* name) {
    if(strcmp(name, "init") == 0) return furi_hal_nfc_init();
    if(strcmp(name, "wake") == 0) return furi_hal_nfc_low_power_mode_stop();
    if(strcmp(name, "rest") == 0) return furi_hal_nfc_low_power_mode_start();
    if(strcmp(name, "watch") == 0) return furi_hal_nfc_field_detect_start();
    if(strcmp(name, "unwatch") == 0) return furi_hal_nfc_field_detect_stop();
    if(strcmp(name, "reset") == 0) return furi_hal_nfc_reset_mode();
    if(strcmp(name, "field") == 0) return furi_hal_nfc_poller_field_on();
    if(strcmp(name, "stop") == 0) return furi_hal_nfc_trx_reset();
    if(strcmp(name, "sleep") == 0) return furi_hal_nfc_listener_sleep();
    if(strcmp(name, "idle") == 0) return furi_hal_nfc_listener_idle();
    if(strcmp(name, "start-only") == 0) return furi_hal_nfc_iso15693_listener_tx_sof();
    // furi_hal_nfc_iso14443a.c gives them these names, and sends WUPA for the first one.
    if(strcmp(name, "wupa") == 0) return furi_hal_nfc_iso14443a_poller_trx_short_frame(FuriHalNfcaShortFrameSensReq);
    if(strcmp(name, "reqa") == 0) return furi_hal_nfc_iso14443a_poller_trx_short_frame(FuriHalNfcaShortFrameAllReq);
    if(strcmp(name, "chosen") == 0) {
        happen(ST25R3916_IRQ_MASK_WU_A);
        furi_hal_nfc_listener_wait_event(1);
        return FuriHalNfcErrorNone;
    }
    refuse("there is no step %s", name);
}

/** The supply as the chip measures it, and then steps, some of them with something after a =. */
void answer_nfc_chip(Words* words) {
    chip.supply = next_number_between(words, 0, 255);
    reset_registers();
    open_list("log");
    while(more_words(words)) {
        const char* step = next_name(words);
        char line[2 * TRANSFER_CAPACITY + 16];
        snprintf(line, sizeof(line), "do %s", step);
        put_text(NULL, line);

        char* name = strcpy(line, step);
        char* what = strchr(name, '=');
        if(what) *what++ = 0;
        FuriHalNfcError error = what ? talk(name, what) : act(name);
        if(error != FuriHalNfcErrorNone) {
            snprintf(line, sizeof(line), "error %d", error);
            put_text(NULL, line);
        }
        // The driver waits for the end of an answer by looking at the line, which nobody does for this one.
        flags = 0;
        chip.happened = 0;
    }
    close_list();
}
