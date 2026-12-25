// SPDX-License-Identifier: GPL-3.0-only
// Bad KB's script and U2F include the keys and use nothing of them. The home screen takes an event apart, so this has what
// it names. The real one comes with all of the chip.
#pragma once

#include <stdint.h>

typedef enum {
    InputKeyUp,
    InputKeyDown,
    InputKeyRight,
    InputKeyLeft,
    InputKeyOk,
    InputKeyBack,
} InputKey;

typedef enum {
    InputTypePress,
    InputTypeRelease,
    InputTypeShort,
    InputTypeLong,
    InputTypeRepeat,
} InputType;

typedef struct {
    uint32_t sequence;
    InputKey key;
    InputType type;
} InputEvent;

typedef struct {
    uint8_t value;
} AsciiEvent;
