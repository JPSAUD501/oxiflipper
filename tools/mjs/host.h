// SPDX-License-Identifier: GPL-3.0-only
// What main.c and world.c have in common.
#pragma once

#include "furi.h"
#include "mjs_core_public.h"

#define COUNT_OF(list) (sizeof(list) / sizeof(*(list)))

// main.c
char* read_file(const char* path, size_t* size);
void show(struct mjs* mjs, mjs_val_t value, int depth);
void write_arguments(struct mjs* mjs, const char* prefix);

// world.c
// The fields of an object are then in the order of their names: a session is about what a script does.
extern bool is_session;
// What an object of the made-up world is called, or nothing.
const char* name_of(mjs_val_t value);
// Gives mJS the world that a session describes, and says which script it starts with.
const char* start_session(struct mjs* mjs, const char* path);
