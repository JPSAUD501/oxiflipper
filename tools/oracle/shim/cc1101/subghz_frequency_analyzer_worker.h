// SPDX-License-Identifier: GPL-3.0-only
// Stands in for the header of the frequency analyzer, which comes with the whole Sub-GHz app.
#pragma once

#include <furi.h>
#include <furi_hal_spi.h>
#include <furi_hal_subghz.h>

typedef struct SubGhzSetting SubGhzSetting;
typedef struct SubGhzTxRx SubGhzTxRx;

typedef struct {
    float frequency_analyzer_trigger;
} SubGhzLastSettings;

typedef struct {
    SubGhzTxRx* txrx;
    SubGhzLastSettings* last_settings;
} SubGhz;

SubGhzSetting* subghz_txrx_get_setting(SubGhzTxRx* txrx);
size_t subghz_setting_get_frequency_count(SubGhzSetting* setting);
uint32_t subghz_setting_get_frequency(SubGhzSetting* setting, size_t index);

typedef struct SubGhzFrequencyAnalyzerWorker SubGhzFrequencyAnalyzerWorker;
typedef void (*SubGhzFrequencyAnalyzerWorkerPairCallback)(void* context, uint32_t frequency, float rssi, bool signal);

typedef struct {
    uint32_t frequency_coarse;
    float rssi_coarse;
    uint32_t frequency_fine;
    float rssi_fine;
} FrequencyRSSI;

SubGhzFrequencyAnalyzerWorker* subghz_frequency_analyzer_worker_alloc(void* context);
void subghz_frequency_analyzer_worker_start(SubGhzFrequencyAnalyzerWorker* instance);
