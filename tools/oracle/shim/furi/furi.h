// SPDX-License-Identifier: GPL-3.0-only
// Stands in for furi/furi.h: the same headers, without the hardware.
#pragma once

#include <math.h>
#include <stdlib.h>
#include <string.h>

#include "core/check.h"
#include "core/memmgr.h"
#include <core/common_defines.h>
#include <core/event_flag.h>
#include <core/event_loop.h>
#include <core/event_loop_timer.h>
#include <core/kernel.h>
#include <core/log.h>
#include <core/message_queue.h>
#include <core/mutex.h>
#include <core/pubsub.h>
#include <core/record.h>
#include <core/semaphore.h>
#include <core/stream_buffer.h>
#include <core/string.h>
#include <core/thread.h>
#include <core/timer.h>
