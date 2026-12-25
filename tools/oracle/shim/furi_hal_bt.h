// SPDX-License-Identifier: GPL-3.0-only
// The part of the real one that Momentum's own code calls here. What it asks of the radio goes to the stack in stack.c.
#pragma once

#include <extra_beacon.h>
#include <furi_ble/profile_interface.h>
#include <gap.h>

void furi_hal_bt_start_advertising(void);
void furi_hal_bt_stop_advertising(void);
bool furi_hal_bt_is_active(void);
bool furi_hal_bt_clear_white_list(void);

void furi_hal_bt_get_key_storage_buff(uint8_t** bytes, uint16_t* size);
void furi_hal_bt_nvm_sram_sem_acquire(void);
void furi_hal_bt_nvm_sram_sem_release(void);

bool furi_hal_bt_extra_beacon_set_data(const uint8_t* data, uint8_t size);
bool furi_hal_bt_extra_beacon_set_config(const GapExtraBeaconConfig* config);
bool furi_hal_bt_extra_beacon_start(void);
bool furi_hal_bt_extra_beacon_stop(void);
bool furi_hal_bt_extra_beacon_is_active(void);

/** The number of the chip. The real one is in the memory of the factory. */
uint32_t LL_FLASH_GetUDN(void);
