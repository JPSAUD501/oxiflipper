// SPDX-License-Identifier: GPL-3.0-only
// newlib has this where glibc has endian.h.
#pragma once

#include <byteswap.h>
#include <endian.h>

#define __bswap32 bswap_32
