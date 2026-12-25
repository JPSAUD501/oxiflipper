// SPDX-License-Identifier: GPL-3.0-only
//
// A chip with ARM's debug port, for the C of other people to talk to: what is on the wire as the clock rises goes in, and
// what the chip puts there comes out. crates/swd/tests/chip has the same one in Rust. It is written from ARM's documents
// (IHI 0031, IHI 0029 and DDI 0403), and what it says about itself is what an STM32F4 says.

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#define FLASH 0x08000000u
#define RAM 0x20000000u
#define FLAKY 0x30000000u
#define LIST 0xE00FF000u
#define SIZE 0x1000u

typedef enum { Idle, Asked, Turn, Ack, Read, TurnToWrite, Write, Skip } Phase;

static struct {
    // How it was made, and what the test wants of it.
    uint32_t id, target;
    int turn; // Pulses when the line changes hands.
    bool always_data;
    int busy; // How often it says so before each access of a port.
    bool is_missing;

    int ones, collected;
    uint32_t bits;
    bool is_swd, is_lost, is_fresh;
    Phase phase;
    int count;
    uint32_t request, shift;
    int answer;
    int out; // -1 when the line is let go.

    uint32_t control, select, posted;
    bool has_error;
    int was_busy;
    uint32_t width, address;

    uint32_t ram[SIZE / 4];
    int flaky;
    bool is_halted;
    uint32_t halting, value, coprocessors;
    uint32_t registers[128];
} chip;

typedef struct {
    uint32_t base;
    uint8_t who[5], mark;
    uint32_t architecture;
} Component;

static const Component components[] = {
    {LIST, {0x13, 0x04, 0x0A, 0x00, 0x00}, 0x10, 0},
    {0xE000E000, {0x0C, 0xB0, 0x0B, 0x00, 0x04}, 0xE0, 0},
    {0xE0001000, {0x02, 0xB0, 0x3B, 0x00, 0x04}, 0xE0, 0},
    {0xE0002000, {0x03, 0xB0, 0x2B, 0x00, 0x04}, 0xE0, 0},
    {0xE0000000, {0x01, 0xB0, 0x3B, 0x00, 0x04}, 0xE0, 0},
    {0xE0040000, {0xA1, 0xB9, 0x0B, 0x00, 0x04}, 0x90, 0},
    {0xE0041000, {0x25, 0xB9, 0x0B, 0x00, 0x04}, 0x90, 0x47704A13},
};
static const uint32_t list[] = {0xFFF0F003, 0xFFF02003, 0xFFF03003, 0xFFF01003, 0xFFF41003, 0xFFF42003, 0};

static void chip_reset(void) {
    memset(&chip, 0, sizeof(chip));
    chip.id = 0x2BA01477;
    chip.target = 0x10413041;
    chip.turn = 1;
    chip.out = -1;
    chip.is_lost = true;
    chip.coprocessors = 0x00F00000;
    for(uint32_t i = 0; i < 128; i++) chip.registers[i] = 0x10000000 + i * 0x01010101;
}

static bool chip_part(uint32_t address, uint32_t* value) {
    for(size_t i = 0; i < sizeof(components) / sizeof(components[0]); i++) {
        const Component* part = &components[i];
        if((address & ~0xFFFu) != part->base) continue;
        uint32_t offset = address & 0xFFF;
        *value = 0;
        if(offset >= 0xFE0 && offset < 0xFF0) *value = part->who[(offset - 0xFE0) / 4];
        if(offset == 0xFD0) *value = part->who[4];
        if(offset == 0xFBC) *value = part->architecture;
        if(offset == 0xFF0) *value = 0x0D;
        if(offset == 0xFF4) *value = part->mark;
        if(offset == 0xFF8) *value = 0x05;
        if(offset == 0xFFC) *value = 0xB1;
        if(part->base == LIST && offset < sizeof(list)) *value = list[offset / 4];
        return true;
    }
    return false;
}

// Whether there is something at this address.
static bool chip_memory(uint32_t address, bool is_write, uint32_t* value) {
    if(address - FLASH < SIZE && !is_write) {
        *value = address * 0x9E3779B1u;
        return true;
    }
    if(address - RAM < SIZE) {
        uint32_t* word = &chip.ram[(address - RAM) / 4];
        if(is_write)
            *word = *value;
        else
            *value = *word;
        return true;
    }
    // Every third time it works.
    if(address - FLAKY < SIZE) {
        chip.flaky = (chip.flaky + 1) % 3;
        if(!is_write) *value = 0x12345678;
        return chip.flaky == 0;
    }
    switch(address) {
    case 0xE000ED00:
        *value = is_write ? *value : 0x410FC241;
        return true;
    case 0xE000ED88:
        if(is_write)
            chip.coprocessors = *value;
        else
            *value = chip.coprocessors;
        return true;
    case 0xE000EDF0:
        if(!is_write) {
            *value = 1 << 16 | (uint32_t)chip.is_halted << 17 | chip.halting;
        } else if(*value >> 16 == 0xA05F) {
            chip.halting = *value & 0xF;
            bool is_step = chip.is_halted && (*value & 5) == 5;
            if(is_step) chip.registers[15] += 2;
            chip.is_halted = (*value & 3) == 3 || is_step;
        }
        return true;
    case 0xE000EDF4:
        if(is_write && chip.is_halted) {
            uint32_t* place = &chip.registers[*value & 0x7F];
            if(*value >> 16 & 1)
                *place = chip.value;
            else
                chip.value = *place;
        }
        return true;
    case 0xE000EDF8:
        if(is_write)
            chip.value = *value;
        else
            *value = chip.value;
        return true;
    }
    return !is_write && chip_part(address, value);
}

static bool chip_port(int offset, bool is_write, uint32_t* value) {
    uint32_t port = chip.select >> 24;
    if(!is_write) *value = 0;
    if(!(chip.control >> 28 & 1)) return false;
    if(port > 1) return true;
    switch((chip.select & 0xF0) | (uint32_t)offset) {
    case 0x00:
        if(is_write)
            chip.width = *value;
        else
            *value = chip.width;
        return true;
    case 0x04:
        if(is_write)
            chip.address = *value;
        else
            *value = chip.address;
        return true;
    case 0x0C: {
        if(port == 1) return false;
        bool is_there = chip_memory(chip.address, is_write, value);
        // It goes on by itself in the lower ten bits alone.
        if(is_there && chip.width >> 4 & 1) chip.address = (chip.address & ~0x3FFu) | ((chip.address + 4) & 0x3FF);
        return is_there;
    }
    case 0xF8:
        if(!is_write) *value = port ? 0xFFFFFFFF : LIST | 3;
        return true;
    case 0xFC:
        if(!is_write) *value = port ? 0x44770001 : 0x24770011;
        return true;
    }
    return true;
}

static uint32_t chip_status(void) {
    return chip.control | (chip.control & (1u << 28 | 1u << 30)) << 1 | (uint32_t)chip.has_error << 5;
}

// What the chip does with a request, which has the four bits that SWD and JTAG have in common. A read gives its word at
// once, or that of the one before it when it is one of an access port. It gives 1, 2 or 4, as SWD does.
static int chip_begin(uint32_t request, uint32_t* word) {
    bool is_port = request & 1, is_read = request & 2;
    int offset = request & 0xC;
    if(!is_port && is_read && offset == 0) {
        *word = chip.id;
        return 1;
    }
    if(!is_port && is_read && offset == 4) {
        switch(chip.select & 0xF) {
        case 0: *word = chip_status(); break;
        case 1: *word = 0x40 | (uint32_t)(chip.turn - 1) << 8; break;
        case 2: *word = chip.target; break;
        case 3: *word = 0x00000001; break;
        case 4: *word = 0x00000001; break;
        default: *word = 0;
        }
        return 1;
    }
    if(!is_port && !is_read && offset == 0) return 1;
    if(chip.has_error) return 4;
    if(is_port && chip.was_busy < chip.busy) {
        chip.was_busy++;
        return 2;
    }
    chip.was_busy = 0;
    if(!is_read) return 1;
    *word = chip.posted;
    if(is_port) chip.has_error = !chip_port(offset, false, &chip.posted);
    return 1;
}

static void chip_write(uint32_t request, uint32_t word) {
    int offset = request & 0xC;
    if(request & 1) {
        chip.has_error = !chip_port(offset, true, &word);
    } else if(offset == 0) {
        if(word & 0x1E) chip.has_error = false;
    } else if(offset == 4 && (chip.select & 0xF) == 0) {
        chip.control = word & (1u << 28 | 1u << 30);
    } else if(offset == 8) {
        chip.select = word;
    }
}

static int chip_parity(uint32_t word) {
    return __builtin_parity(word);
}

// What is on the data line as the clock rises: what the other side puts there, or else what the chip does, or else 1.
static void chip_edge(int level) {
    if(chip.is_missing) return;
    if(level) {
        chip.ones++;
        chip.collected = chip.collected ? chip.collected + 1 : 0;
    } else {
        if(chip.ones >= 50) {
            chip.collected = 1;
            chip.bits = 0;
            chip.is_lost = !chip.is_swd;
            chip.is_fresh = true;
            chip.phase = Idle;
            chip.out = -1;
        } else {
            chip.collected = chip.collected ? chip.collected + 1 : 0;
        }
        chip.ones = 0;
    }
    if(chip.collected) {
        chip.bits |= (uint32_t)level << (chip.collected - 1);
        if(chip.collected == 16) {
            if(chip.bits == 0xE79E) {
                chip.is_swd = true;
                chip.is_lost = true;
            }
            chip.collected = 0;
        }
    }
    if(chip.is_lost) return;
    switch(chip.phase) {
    case Idle:
        if(!level) return;
        chip.request = 1;
        chip.count = 1;
        chip.phase = Asked;
        return;
    case Asked:
        chip.request |= (uint32_t)level << chip.count++;
        if(chip.count < 8) return;
        {
            uint32_t request = chip.request >> 1 & 0xF;
            bool is_right = chip.request >> 6 == 2 && chip_parity(request) == (int)(chip.request >> 5 & 1);
            if(!is_right || (chip.is_fresh && request != 2)) {
                chip.is_lost = true;
                return;
            }
            chip.is_fresh = false;
            chip.request = request;
            chip.answer = chip_begin(request, &chip.shift);
            chip.phase = Turn;
            chip.count = chip.turn;
        }
        return;
    case Turn:
        if(--chip.count) return;
        chip.phase = Ack;
        chip.out = chip.answer & 1;
        return;
    case Ack:
        if(++chip.count < 3) {
            chip.out = chip.answer >> chip.count & 1;
            return;
        }
        chip.count = 0;
        if(chip.answer == 1 && chip.request & 2) {
            chip.phase = Read;
            chip.out = chip.shift & 1;
            return;
        }
        chip.out = -1;
        chip.phase = chip.answer == 1 ? TurnToWrite : Skip;
        chip.count = chip.turn + (chip.answer != 1 && chip.always_data ? 33 : 0);
        return;
    case Read:
        chip.count++;
        if(chip.count < 32) {
            chip.out = chip.shift >> chip.count & 1;
        } else if(chip.count == 32) {
            chip.out = chip_parity(chip.shift);
        } else {
            chip.out = -1;
            chip.phase = Skip;
            chip.count = chip.turn;
        }
        return;
    case TurnToWrite:
        if(--chip.count) return;
        chip.phase = Write;
        chip.shift = 0;
        return;
    case Write:
        if(chip.count < 32) {
            chip.shift |= (uint32_t)level << chip.count++;
            return;
        }
        chip.phase = Idle;
        if(level == chip_parity(chip.shift))
            chip_write(chip.request, chip.shift);
        else
            chip.has_error = true;
        return;
    case Skip:
        if(--chip.count == 0) chip.phase = Idle;
        return;
    }
}
