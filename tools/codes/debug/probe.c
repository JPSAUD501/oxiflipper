// SPDX-License-Identifier: GPL-3.0-only
//
// Runs SWD Probe without its display:
//
//     probe script CARD PATH IS_YES HAS_FLOAT         a script, and what the chip and the card have after it
//     probe find CLOCK DATA                           which pins it finds, and what it reads there
//     probe list                                      what is inside the chip
//     probe names                                     its tables

#include "firmware.h"
#include "probe.c.inc"

static bool swd_message_process(AppFSM* ctx) { return true; }

static AppFSM app;

// Until it knows both pins.
static bool find(int clock, int data) {
    clock_pin = clock;
    data_pin = data;
    app_init(&app);
    for(int i = 0; i < 100; i++) {
        swd_main_loop(&app);
        if(app.detected_device && !has_multiple_bits(app.io_swc)) return true;
    }
    return false;
}

static void script(char** words) {
    static ScriptContext console;
    card = words[2];
    is_yes = atoi(words[4]);
    find(0, 1);
    while(!swd_ensure_powerup(&app)) {
    }
    if(!atoi(words[5])) chip.coprocessors = 0;
    app.mode_page = ModePageScript;
    app.commandline = app.script = &console;
    bool is_good = swd_execute_script(&app, words[3]);
    printf("good: %d\n", is_good);
    printf("clock: %u %u\n", app.swd_clock_delay, app.swd_idle_bits);
    for(uint32_t i = 0; i < SIZE / 4; i++) {
        if(chip.ram[i]) printf("ram: %08x %08x\n", RAM + i * 4, chip.ram[i]);
    }
    printf("core: %d %08x %08x\n", chip.is_halted, chip.halting, chip.registers[15]);
    if(written[0]) {
        printf("file: %s\n", written);
        FILE* file = fopen(on_card(written), "rb");
        for(int byte; (byte = fgetc(file)) != EOF;) printf("%s%02x", ftell(file) == 1 ? "bytes: " : "", byte);
        if(ftell(file)) printf("\n");
    }
}

int main(int count, char** words) {
    chip_reset();
    if(!strcmp(words[1], "script")) {
        script(words);
    } else if(!strcmp(words[1], "find")) {
        bool is_found = find(atoi(words[2]), atoi(words[3]));
        printf("pins: %d %d %d\n", is_found, app.io_num_swc, app.io_num_swd);
        printf("id: %08x\n", app.dp_regs.dpidr);
    } else if(!strcmp(words[1], "list")) {
        find(0, 1);
        while(!swd_ensure_powerup(&app)) {
        }
        swd_apscan_test(&app, 0);
        app.mode_page = ModePageCoresight;
        uint32_t base = app.apidr_info[0].base & 0xFFFFF000;
        printf("base: %08x\n", base);
        int count = adi_romtable_entry_count(&app, base);
        for(int i = -1; i < count; i++) {
            uint32_t part = i < 0 ? base : adi_romtable_get(&app, base, i);
            printf("part: %08x %d %s | %s\n", part, adi_is_romtable(&app, part), adi_romtable_type(&app, part),
                   adi_romtable_full(&app, part));
        }
    } else {
        for(size_t i = 0; i < ARRAY_SIZE(dap_part_nums); i++) {
            const struct dap_part_nums* part = &dap_part_nums[i];
            printf("part: %03x %03x %s | %s\n", part->designer_id, part->part_num, part->type, part->full);
        }
        for(uint32_t maker = 0; maker < 14 << 7; maker += 25) {
            const char* name = jep106_table_manufacturer(maker >> 7, maker & 0x7F);
            if(name[0] != '<') printf("maker: %03x %s\n", maker, name);
        }
    }
}
