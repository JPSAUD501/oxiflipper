// SPDX-License-Identifier: GPL-3.0-only
// Stands in for furi/core/check.h, whose crash is written in ARM assembly.
//
// `furi_check` and `furi_crash` end the request. `furi_assert` does nothing in the firmware that people run, so here it
// is written down and the code goes on, as it does on their device.
#pragma once

#include <m-core.h>
#include <core/common_defines.h>

FURI_NORETURN void oracle_crash(const char* what, const char* file, int line);
void oracle_assert(const char* file, int line);

#define ORACLE_CRASH_(message) oracle_crash(message, __FILE__, __LINE__)

#define furi_crash(...) \
    M_APPLY(ORACLE_CRASH_, M_IF_EMPTY(__VA_ARGS__)(("furi_crash"), (__VA_ARGS__)))
#define furi_halt(...) furi_crash(__VA_ARGS__)

#define ORACLE_CHECK_(condition, message) \
    do {                                  \
        if(!(condition)) {                \
            ORACLE_CRASH_(message);       \
        }                                 \
    } while(0)
#define furi_check(...) M_APPLY(ORACLE_CHECK_, M_DEFAULT_ARGS(2, ("furi_check"), __VA_ARGS__))

#define ORACLE_ASSERT_(condition, message)     \
    do {                                       \
        if(!(condition)) {                     \
            (void)(message);                   \
            oracle_assert(__FILE__, __LINE__); \
        }                                      \
    } while(0)
#define furi_assert(...) M_APPLY(ORACLE_ASSERT_, M_DEFAULT_ARGS(2, (""), __VA_ARGS__))

#define furi_break(condition) furi_assert(condition)
