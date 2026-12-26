// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include <toolbox/pipe.h>

#include "../src/oracle.h"

/** How long everybody waits for an answer, in milliseconds. The clock is not real, so nobody really waits. */
#define TIME_FOR_A_STEP 1000

/** The side of the cable that Momentum has. */
PipeSide* host_pipe(void);
/** Sends each word and puts what came back until all threads wait again, and first what comes by itself. Then the
    cable is out. */
void host_talk(Words* words);
