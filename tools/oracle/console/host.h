// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include <toolbox/pipe.h>

#include "../src/oracle.h"

/** How long everybody waits for an answer, in milliseconds. The clock is not real, so nobody really waits. */
#define TIME_FOR_A_STEP 1000

/** Lets the others go on until this is so, or for so many milliseconds. Says if it is so. */
bool host_wait(bool (*ready)(void* what), void* what, uint32_t timeout);
/** Ends the thread that calls it, for what does not come back there. */
FURI_NORETURN void host_end_thread(void);
/** The side of the cable that Momentum has. */
PipeSide* host_pipe(void);
/** Sends each word and puts what came back until all threads wait again, and first what comes by itself. Then the
    cable is out. */
void host_talk(Words* words);
