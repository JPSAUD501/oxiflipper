// SPDX-License-Identifier: GPL-3.0-only
// Stands in for furi/core/memmgr.h, which would bring in the real check.h.
#pragma once

#include <stddef.h>
#include <stdlib.h>
#include <string.h>
#include "check.h"

size_t memmgr_get_free_heap(void);
size_t memmgr_heap_get_max_free_block(void);
