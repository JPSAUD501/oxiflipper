// SPDX-License-Identifier: GPL-3.0-only
//
// Free-DAP over the chips of chain.h. It has the choices of DAP Link's own dap_config.h, and in the place of the pins a
// line of text with what they do.

#include "chain.h"

#define DAP_CONFIG_ENABLE_JTAG
#define DAP_CONFIG_DEFAULT_PORT DAP_PORT_SWD
#define DAP_CONFIG_DEFAULT_CLOCK 4200000
#define DAP_CONFIG_PACKET_SIZE 64
#define DAP_CONFIG_PACKET_COUNT 1
#define DAP_CONFIG_JTAG_DEV_COUNT 8
#define DAP_CONFIG_VENDOR_STR "Flipper Zero"
#define DAP_CONFIG_PRODUCT_STR "Generic CMSIS-DAP Adapter"
#define DAP_CONFIG_SER_NUM_STR "DAP_Test"
#define DAP_CONFIG_CMSIS_DAP_VER_STR "2.0.0"
#define DAP_CONFIG_RESET_TARGET_FN dap_app_target_reset
#define DAP_CONFIG_VENDOR_FN dap_app_vendor_cmd
#define DAP_CONFIG_PERFORMANCE_ATTR
// So that a delay is as long as it is in microseconds, and the clock never has one.
#define DAP_CONFIG_DELAY_CONSTANT 500
#define DAP_CONFIG_FAST_CLOCK 0

void dap_app_target_reset(void);
void dap_app_vendor_cmd(uint8_t);

static int is_jtag, clock_level = 1, data_level = 1, is_data_out = 1, tdi_level = 1, reset_level = 1;
static char wire[1 << 20];
static int wire_length;

static int line(void) {
    if(is_data_out) return data_level;
    return chip.out < 0 ? 1 : chip.out;
}

// What it does is in the comment of dap.golden, which record.py writes.
static void DAP_CONFIG_SWCLK_TCK_set(void) {
    if(clock_level) return;
    clock_level = 1;
    if(is_jtag) {
        wire[wire_length++] = '0' + (line() | tdi_level << 1 | chain_out() << 2);
        chain_edge(line(), tdi_level);
    } else {
        wire[wire_length++] = is_data_out ? '0' + data_level : line() ? 'h' : 'l';
        chip_edge(line());
    }
}
static void DAP_CONFIG_SWCLK_TCK_clr(void) { clock_level = 0; }
static void DAP_CONFIG_SWCLK_TCK_write(int value) { clock_level = !!value; }
static void DAP_CONFIG_SWDIO_TMS_write(int value) { data_level = !!value; }
static void DAP_CONFIG_TDI_write(int value) { tdi_level = !!value; }
static void DAP_CONFIG_nTRST_write(int value) {}
static void DAP_CONFIG_nRESET_write(int value) { reset_level = !!value; }
static int DAP_CONFIG_SWCLK_TCK_read(void) { return clock_level; }
static int DAP_CONFIG_SWDIO_TMS_read(void) { return line(); }
static int DAP_CONFIG_TDO_read(void) { return is_jtag ? chain_out() : 0; }
static int DAP_CONFIG_TDI_read(void) { return tdi_level; }
static int DAP_CONFIG_nTRST_read(void) { return 0; }
static int DAP_CONFIG_nRESET_read(void) { return reset_level; }
static void DAP_CONFIG_SWDIO_TMS_in(void) { is_data_out = 0; }
static void DAP_CONFIG_SWDIO_TMS_out(void) { is_data_out = 1; }
static void DAP_CONFIG_SETUP(void) {}

static void connect(int port) {
    is_jtag = port == 2;
    clock_level = data_level = is_data_out = tdi_level = reset_level = 1;
    printf("connect: %d\n", port);
}
static void DAP_CONFIG_CONNECT_SWD(void) { connect(1); }
static void DAP_CONFIG_CONNECT_JTAG(void) { connect(2); }
static void DAP_CONFIG_DISCONNECT(void) { connect(0); }
static void DAP_CONFIG_LED(int which, int is_on) { printf("light: %d %d\n", which, is_on); }
static void DAP_CONFIG_DELAY(uint32_t wait) {
    if(wait) printf("wait: %u\n", wait);
}
