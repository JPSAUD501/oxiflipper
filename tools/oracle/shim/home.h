// SPDX-License-Identifier: GPL-3.0-only
// The home screen of Momentum without the rest of it: a clock, a dolphin, a battery and a display that writes down what
// is drawn. The Makefile puts this before each file of the home screen, because the worker of Bad KB and U2F has
// functions of the same names that do something else.
#pragma once

#define furi_timer_alloc           home_timer_alloc
#define furi_timer_free            home_timer_free
#define furi_timer_start           home_timer_start
#define furi_timer_stop            home_timer_stop
#define furi_timer_get_expire_time home_timer_get_expire_time
#define furi_get_tick              home_now
#define furi_record_open           home_record_open
#define furi_log_print_format      home_log
