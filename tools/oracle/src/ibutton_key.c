// SPDX-License-Identifier: GPL-3.0-only
// The times and commands are the ones of the datasheets of the DS1990A, DS1992, DS1996 and DS1971, and of Maxim's
// application note 126 for the reader. The blank keys have none that says enough, so their commands are the ones that
// Momentum sends them.
#include "ibutton_key.h"

#include <stdio.h>
#include <string.h>

#include "../shim/wire.h"

#define MICROSECONDS(count) ((uint32_t)((count) * WIRE_TICKS_IN_A_MICROSECOND))

#define PAGE_SIZE       32
#define MEMORY_CAPACITY 8192

typedef enum {
    /** The scratchpad and the memory have an address of two bytes. */
    WithPages,
    /** One page of EEPROM, with an address of one byte. */
    WithOnePage,
    WithoutMemory,
    /** A key whose ROM can be written. */
    Rw1990v1,
    Rw1990v2,
    Tm01,
    Tm2004,
} Kind;

static const struct {
    const char* name;
    Kind kind;
    size_t memory_size;
    bool has_overdrive;
} kinds[] = {
    {"ds1990", WithoutMemory, 0, false},
    {"ds1992", WithPages, 128, false},
    {"ds1996", WithPages, MEMORY_CAPACITY, true},
    {"ds1971", WithOnePage, PAGE_SIZE, false},
    {"rw1990.1", Rw1990v1, 0, false},
    {"rw1990.2", Rw1990v2, 0, false},
    {"tm01", Tm01, 0, false},
    {"tm2004", Tm2004, 0, false},
};

typedef struct Key Key;
/** What the key does when it has heard, or said, all that it was waiting for. */
typedef void (*Then)(Key* key);

struct Key {
    Kind kind;
    bool has_overdrive;
    uint8_t rom[ROM_SIZE];
    uint8_t memory[MEMORY_CAPACITY];
    size_t memory_size;

    uint8_t scratch[PAGE_SIZE];
    uint16_t address;
    uint8_t status;
    bool can_be_written;

    // The bits that go in or out now, the lowest of each byte first.
    uint8_t heard[PAGE_SIZE];
    const uint8_t* said;
    size_t bits;
    size_t bits_done;
    size_t place;
    uint8_t answer[4];
    Then then;

    // The wire.
    bool was_pulled;
    // In this slot, which then says nothing to the key.
    bool has_spoken;
    bool is_fast;
    uint32_t pulled_at;
    uint32_t pulls_from;
    uint32_t pulls_until;
};

static Key key;

static void hear(size_t bits, Then then) {
    memset(key.heard, 0, sizeof(key.heard));
    key.said = NULL;
    key.bits = bits;
    key.bits_done = 0;
    key.then = then;
}

static void say(const uint8_t* bytes, size_t bits, Then then) {
    hear(bits, then);
    key.said = bytes;
}

static void bit_is_done(void) {
    if(++key.bits_done < key.bits) return;
    Then then = key.then;
    // Until the next reset, unless what comes now says otherwise.
    key.bits = 0;
    key.bits_done = 0;
    if(then) then(&key);
}

// The memory.
static uint16_t heard_address(const Key* key) {
    return key->heard[0] | key->heard[1] << 8;
}

static void read_memory(Key* key) {
    uint16_t address = key->kind == WithPages ? heard_address(key) : key->heard[0];
    if(address < key->memory_size) say(&key->memory[address], (key->memory_size - address) * 8, NULL);
}

// A reader can stop after any byte, and the key remembers where the last one went.
static void keep_in_scratch(Key* key) {
    key->scratch[key->place] = key->heard[0];
    key->status = key->place++;
    if(key->place < PAGE_SIZE) hear(8, keep_in_scratch);
}

static void write_scratch(Key* key) {
    key->address = key->kind == WithPages ? heard_address(key) : key->heard[0];
    key->place = key->address % PAGE_SIZE;
    hear(8, keep_in_scratch);
}

static void say_scratch(Key* key) {
    size_t from = (key->kind == WithPages ? key->address : key->heard[0]) % PAGE_SIZE;
    say(&key->scratch[from], (PAGE_SIZE - from) * 8, NULL);
}

static void copy_scratch(Key* key) {
    static const uint8_t done[ROM_SIZE] = {0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55};
    if(key->kind == WithOnePage) {
        if(key->heard[0] == 0xA5) memcpy(key->memory, key->scratch, PAGE_SIZE);
        return;
    }
    if(heard_address(key) != key->address || key->heard[2] != key->status) return;
    size_t first = key->address % PAGE_SIZE;
    if(key->address >= key->memory_size || key->status < first) return;
    memcpy(&key->memory[key->address], &key->scratch[first], key->status - first + 1);
    // The scratchpad was accepted.
    key->status |= 0x80;
    say(done, sizeof(done) * 8, NULL);
}

static void on_memory_command(Key* key) {
    bool pages = key->kind == WithPages;
    size_t address_bits = pages ? 16 : 8;
    switch(key->heard[0]) {
    case 0xF0:
        hear(address_bits, read_memory);
        break;
    case 0x0F:
        hear(address_bits, write_scratch);
        break;
    case 0xAA:
        if(pages) {
            key->answer[0] = key->address;
            key->answer[1] = key->address >> 8;
            key->answer[2] = key->status;
            say(key->answer, 24, say_scratch);
        } else {
            hear(address_bits, say_scratch);
        }
        break;
    case 0x55:
        hear(pages ? 24 : 8, copy_scratch);
        break;
    }
}

static void after_rom(Key* key) {
    if(key->memory_size) hear(8, on_memory_command);
}

// Writing the ROM of a blank key.
static void on_rom_command(Key* key);

static void open_or_close(Key* key) {
    bool bit = key->heard[0] & 1;
    key->can_be_written = key->kind == Rw1990v1 ? !bit : bit;
    hear(8, on_rom_command);
}

static void write_rom(Key* key) {
    for(size_t i = 0; i < ROM_SIZE; i++) {
        key->rom[i] = key->kind == Rw1990v1 ? ~key->heard[i] : key->heard[i];
    }
    hear(8, on_rom_command);
}

// The TM2004 takes a byte, says something, gets a pulse that burns the byte, and says what it has now.
static void burn_byte(Key* key);

static void hear_pulse(Key* key) {
    (void)key;
    hear(1, burn_byte);
}

static void hear_byte_of_rom(Key* key) {
    key->answer[0] = key->heard[0];
    // Momentum does not look at this one.
    static const uint8_t something = 0;
    say(&something, 8, hear_pulse);
}

static void next_byte_of_rom(Key* key) {
    if(key->place < ROM_SIZE) hear(8, hear_byte_of_rom);
}

static void burn_byte(Key* key) {
    key->rom[key->place++] = key->answer[0];
    say(key->answer, 8, next_byte_of_rom);
}

static void choose_place(Key* key) {
    key->place = heard_address(key);
    next_byte_of_rom(key);
}

// A search asks for each bit, then for its opposite, and then says which keys go on.
static void next_of_search(Key* key);

static void compare_bit(Key* key) {
    bool mine = key->rom[key->place / 8] >> (key->place % 8) & 1;
    if((key->heard[0] & 1) != mine) return;
    key->place++;
    next_of_search(key);
}

static void hear_choice(Key* key) {
    (void)key;
    hear(1, compare_bit);
}

static void next_of_search(Key* key) {
    if(key->place == ROM_SIZE * 8) {
        after_rom(key);
        return;
    }
    bool mine = key->rom[key->place / 8] >> (key->place % 8) & 1;
    key->answer[0] = mine ? 0b01 : 0b10;
    say(key->answer, 2, hear_choice);
}

static void compare_rom(Key* key) {
    if(memcmp(key->heard, key->rom, ROM_SIZE) == 0) after_rom(key);
}

static void on_rom_command(Key* key) {
    switch(key->heard[0]) {
    case 0x0F:
        if(key->kind != WithoutMemory) break;
        [[fallthrough]];
    case 0x33:
        say(key->rom, ROM_SIZE * 8, after_rom);
        break;
    case 0xF0:
        key->place = 0;
        next_of_search(key);
        break;
    case 0xCC:
        after_rom(key);
        break;
    case 0x55:
        hear(ROM_SIZE * 8, compare_rom);
        break;
    case 0x3C:
        if(key->kind == Tm2004) {
            hear(16, choose_place);
        } else if(key->has_overdrive) {
            key->is_fast = true;
            after_rom(key);
        }
        break;
    case 0xD1:
        if(key->kind == Rw1990v1) hear(1, open_or_close);
        break;
    case 0x1D:
        if(key->kind == Rw1990v2) hear(1, open_or_close);
        break;
    case 0xC1:
        if(key->kind == Tm01) hear(1, open_or_close);
        break;
    case 0xD5:
        if((key->kind == Rw1990v1 || key->kind == Rw1990v2) && key->can_be_written) {
            hear(ROM_SIZE * 8, write_rom);
        }
        break;
    case 0xC5:
        if(key->kind == Tm01 && key->can_be_written) hear(ROM_SIZE * 8, write_rom);
        break;
    }
}

static bool key_on_the_wire(void* context, uint32_t now, bool pulled) {
    (void)context;
    if(pulled && !key.was_pulled) {
        key.pulled_at = now;
        key.has_spoken = key.bits && key.said;
        if(key.has_spoken) {
            bool bit = key.said[key.bits_done / 8] >> (key.bits_done % 8) & 1;
            if(!bit) {
                key.pulls_from = now;
                key.pulls_until = now + (key.is_fast ? MICROSECONDS(3) : MICROSECONDS(30));
            }
            bit_is_done();
        }
    } else if(!pulled && key.was_pulled) {
        uint32_t length = now - key.pulled_at;
        // The shortest reset, less what a real key does not notice.
        bool long_reset = length >= MICROSECONDS(470);
        if(long_reset || (key.is_fast && length >= MICROSECONDS(48))) {
            if(long_reset) key.is_fast = false;
            key.pulls_from = now + (key.is_fast ? MICROSECONDS(3) : MICROSECONDS(30));
            key.pulls_until = key.pulls_from + (key.is_fast ? MICROSECONDS(12) : MICROSECONDS(120));
            hear(8, key.is_fast ? on_memory_command : on_rom_command);
            // A reset in overdrive starts with the ROM again, as any other.
            key.then = on_rom_command;
        } else if(!key.has_spoken && key.bits && !key.said) {
            bool bit = length < (key.is_fast ? MICROSECONDS(3) : MICROSECONDS(30));
            key.heard[key.bits_done / 8] |= bit << (key.bits_done % 8);
            bit_is_done();
        }
    }
    key.was_pulled = pulled;
    return now >= key.pulls_from && now < key.pulls_until;
}

void next_key(Words* words) {
    const char* name = next_name(words);
    size_t i = 0;
    while(i < sizeof(kinds) / sizeof(*kinds) && strcmp(kinds[i].name, name) != 0) i++;
    if(i == sizeof(kinds) / sizeof(*kinds)) refuse("there is no key %s", name);
    key.kind = kinds[i].kind;
    key.memory_size = kinds[i].memory_size;
    key.has_overdrive = kinds[i].has_overdrive;
    if(next_hex(words, key.rom, ROM_SIZE) != ROM_SIZE) refuse("a ROM has %d bytes", ROM_SIZE);
    if(more_words(words)) {
        size_t size = next_hex(words, key.memory, sizeof(key.memory));
        if(size > key.memory_size) refuse("%s has a memory of %zu bytes", name, key.memory_size);
    }
    wire_connect(key_on_the_wire, NULL);
}

void put_key(const char* name) {
    open_object(name);
    put_hex("rom", key.rom, ROM_SIZE);
    // What is behind the last byte that is not zero says nothing.
    size_t size = key.memory_size;
    while(size && !key.memory[size - 1]) size--;
    if(size) put_hex("memory", key.memory, size);
    close_object();
}

// The reader. It does not wait for anybody, so all that it does is known before it starts.
#define EDGES_CAPACITY   200000
#define SAMPLES_CAPACITY 100000

typedef struct {
    uint32_t low;
    uint32_t high_until_sample;
    uint32_t rest;
} Slot;

typedef struct {
    Slot reset, one, zero, read;
} Speed;

static const Speed standard = {{480, 70, 410}, {6, 0, 64}, {60, 0, 10}, {6, 9, 55}};
static const Speed overdrive = {{70, 9, 40}, {1, 0, 8}, {8, 0, 3}, {1, 1, 7}};

static struct {
    uint32_t edges[EDGES_CAPACITY];
    size_t edges_count, edge;
    uint32_t samples[SAMPLES_CAPACITY];
    bool heard[SAMPLES_CAPACITY];
    size_t samples_count, sample;
    uint32_t end;
    bool pulls;
} reader;

static bool reader_on_the_wire(void* context, uint32_t now, bool pulled) {
    (void)context;
    while(reader.edge < reader.edges_count && reader.edges[reader.edge] <= now) {
        reader.edge++;
        reader.pulls = !reader.pulls;
    }
    if(reader.sample < reader.samples_count && reader.samples[reader.sample] <= now) {
        reader.heard[reader.sample++] = !pulled && !reader.pulls;
    }
    return reader.pulls;
}

static void plan(const Slot* slot, bool sample) {
    if(reader.edges_count + 2 > EDGES_CAPACITY || reader.samples_count == SAMPLES_CAPACITY) {
        refuse("that is too much for one reader");
    }
    reader.edges[reader.edges_count++] = reader.end;
    reader.end += MICROSECONDS(slot->low);
    reader.edges[reader.edges_count++] = reader.end;
    reader.end += MICROSECONDS(slot->high_until_sample);
    if(sample) reader.samples[reader.samples_count++] = reader.end;
    reader.end += MICROSECONDS(slot->rest);
}

static void plan_byte(const Speed* speed, uint8_t byte) {
    for(size_t i = 0; i < 8; i++) {
        plan(byte >> i & 1 ? &speed->one : &speed->zero, false);
    }
}

static uint8_t next_heard_byte(size_t* sample) {
    uint8_t byte = 0;
    for(size_t i = 0; i < 8; i++) {
        byte |= reader.heard[(*sample)++] << i;
    }
    return byte;
}

// `reset`, `write HEX`, `read COUNT`, `search ROM` for one that is there, `wait MICROSECONDS`, `fast` and `slow`.
void put_reader_talk(Words* words) {
    typedef struct {
        char what[8];
        size_t size;
    } Step;
    static Step steps[64];
    size_t count = 0;
    const Speed* speed = &standard;
    reader.end = MICROSECONDS(1000);

    while(more_words(words)) {
        if(count == sizeof(steps) / sizeof(*steps)) refuse("that is too much for one reader");
        const char* what = next_name(words);
        Step* step = &steps[count++];
        snprintf(step->what, sizeof(step->what), "%s", what);
        if(strcmp(what, "reset") == 0) {
            plan(&speed->reset, true);
        } else if(strcmp(what, "write") == 0) {
            uint8_t bytes[256];
            step->size = next_hex(words, bytes, sizeof(bytes));
            for(size_t i = 0; i < step->size; i++) {
                plan_byte(speed, bytes[i]);
            }
        } else if(strcmp(what, "read") == 0) {
            step->size = next_number_between(words, 1, MEMORY_CAPACITY);
            for(size_t i = 0; i < step->size * 8; i++) {
                plan(&speed->read, true);
            }
        } else if(strcmp(what, "search") == 0) {
            uint8_t rom[ROM_SIZE];
            if(next_hex(words, rom, ROM_SIZE) != ROM_SIZE) refuse("a ROM has %d bytes", ROM_SIZE);
            plan_byte(speed, 0xF0);
            for(size_t i = 0; i < ROM_SIZE * 8; i++) {
                plan(&speed->read, true);
                plan(&speed->read, true);
                plan(rom[i / 8] >> (i % 8) & 1 ? &speed->one : &speed->zero, false);
            }
        } else if(strcmp(what, "wait") == 0) {
            reader.end += MICROSECONDS(next_number_between(words, 0, 1000000));
        } else if(strcmp(what, "fast") == 0) {
            speed = &overdrive;
        } else if(strcmp(what, "slow") == 0) {
            speed = &standard;
        } else {
            refuse("a reader does not know %s", what);
        }
    }

    wire_connect(reader_on_the_wire, NULL);
    wire_wait_ticks(reader.end + MICROSECONDS(1000));

    size_t sample = 0;
    open_list("reader");
    for(Step* step = steps; step < steps + count; step++) {
        static char line[MEMORY_CAPACITY * 2 + 1];
        if(strcmp(step->what, "reset") == 0) {
            put_text(NULL, reader.heard[sample++] ? "nobody" : "somebody");
        } else if(strcmp(step->what, "read") == 0) {
            for(size_t i = 0; i < step->size; i++) {
                sprintf(&line[i * 2], "%02X", next_heard_byte(&sample));
            }
            put_text(NULL, line);
        } else if(strcmp(step->what, "search") == 0) {
            // What the key said of each bit, and of its opposite.
            uint8_t rom[ROM_SIZE] = {0}, opposite[ROM_SIZE] = {0};
            for(size_t i = 0; i < ROM_SIZE * 8; i++) {
                rom[i / 8] |= reader.heard[sample++] << (i % 8);
                opposite[i / 8] |= reader.heard[sample++] << (i % 8);
            }
            for(size_t i = 0; i < ROM_SIZE; i++) {
                sprintf(&line[i * 2], "%02X", rom[i]);
                sprintf(&line[ROM_SIZE * 2 + 1 + i * 2], "%02X", opposite[i]);
            }
            line[ROM_SIZE * 2] = ' ';
            put_text(NULL, line);
        }
    }
    close_list();
}
