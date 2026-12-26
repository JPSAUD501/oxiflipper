// SPDX-License-Identifier: GPL-3.0-only
//
// Sends packets to Free-DAP: dap TURN ALWAYS_DATA BUSY IS_MISSING LENGTHS PACKET... The first four are what the chip is
// like, and LENGTHS has how many bits the instructions of each chip on JTAG have. All packets are hex.

#include <stdlib.h>
#include "dap.c.inc"

void dap_app_target_reset(void) {}
void dap_app_vendor_cmd(uint8_t command) {
    if(command == 1) puts("restart: 1");
}

int main(int count, char** words) {
    chip_reset();
    chip.turn = atoi(words[1]);
    chip.always_data = atoi(words[2]);
    chip.busy = atoi(words[3]);
    chip.is_missing = atoi(words[4]);
    for(char* digit = words[5]; *digit; digit++) chain.lengths[chain.count++] = *digit - '0';
    dap_init();
    for(int i = 6; i < count; i++) {
        uint8_t request[64] = {0}, answer[64] = {0};
        int length = strlen(words[i]) / 2;
        for(int at = 0; at < length; at++) sscanf(words[i] + at * 2, "%2hhx", &request[at]);
        printf("request: %s\n", words[i]);
        wire_length = 0;
        int answered = dap_process_request(request, length, answer, sizeof(answer));
        wire[wire_length] = 0;
        if(wire_length) printf("wire: %s\n", wire);
        printf("answer: ");
        for(int at = 0; at < answered; at++) printf("%02x", answer[at]);
        printf("\n");
    }
}
