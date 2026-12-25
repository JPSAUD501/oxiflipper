// SPDX-License-Identifier: GPL-3.0-only
// Stands in for the icons of the firmware, which its build makes from pictures. Two are enough: one that stands still and
// one that moves.
#pragma once

#include <gui/icon.h>
#include <stddef.h>

// What plays when a person opens the letter. No request goes that far.
extern const Icon A_Levelup_128x64;

typedef struct {
    const Icon* icon;
    const char* path;
} IconPath;

extern const IconPath ICON_PATHS[];
#define ICON_PATHS_COUNT 2

// Where the chip has its flash. An icon outside of it is not looked for in the pack.
#define FLASH_BASE 0x08000000u
#define FLASH_SIZE 0x00100000u
