// SPDX-License-Identifier: GPL-3.0-only

// Asks the calculators of Momentum. calculators.py takes the part of each source that works numbers out, and builds
// this once for each of them. Every line of the input is a question, and every line of the output is its answer.
//
// What the firmware has and these parts only name is here in its place.

#include <limits.h>
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef void FuriMutex;
#define UNUSED(x) (void)(x)

#if defined CALCULATOR
// A formula. The answer is what TinyExpr gives, and then what the app shows of it. It has room for 19 letters,
// and a number that does not fit in an int has no meaning there, so neither is asked.
#include "tinyexpr.h"
#include "part.c"

static void answer(char* line) {
    static Calculator state;
    double value = te_interp(line, 0);
    printf("%.17g ", value);
    if(isfinite(value) && fabs(value) < INT_MAX && strlen(line) < sizeof(state.text)) {
        strcpy(state.text, line);
        calculate(&state);
        printf("\"%s\"\n", state.text);
    } else {
        puts("-");
    }
}

#elif defined PROGRAMMERCALC
// A mode by its number, and what is typed.
#include "part.c"

static void answer(char* line) {
    static Calculator state;
    state.mode = line[0] - '0';
    strcpy(state.text, line + 2);
    calculate(&state);
    const char* results[] = {
        "",
        state.decToBinResult,
        state.decToHexResult,
        state.decToCharResult,
        state.hexToBinResult,
        state.hexToDecResult,
        state.binToDecResult,
        state.binToHexResult};
    const char* result = results[state.mode];
    // One character may be any byte.
    if(state.mode == ModeDecToChar && strlen(result) < 2) {
        printf("%d\n", (unsigned char)result[0]);
    } else {
        puts(strncmp(result, "Error", 5) ? result : "Error");
    }
}

#elif defined MULTI_CONVERTER
// Two units by their numbers, and what is typed.
typedef int InputEvent;
#include "part.c"

static void answer(char* line) {
    static MultiConverterState state;
    int from, to;
    char typed[32];
    sscanf(line, "%d %d %31s", &from, &to, typed);
    state.unit_type_orig = from;
    state.unit_type_dest = to;
    // The app fills what is not typed yet with spaces.
    snprintf(state.buffer_orig, sizeof(state.buffer_orig), "%-9s", typed);
    multi_converter_get_unit(from).convert_function(&state);
    printf("%.9s\n", state.buffer_dest);
}

#elif defined RESISTORS
// How many bands, and each of them by the number of its color.
#include "part.c"

static void answer(char* line) {
    BandColour bands[6] = {0};
    int count = strtol(line, &line, 10);
    for(int i = 0; i < count; i++) bands[i] = strtol(line, &line, 10);
    char value[32], tolerance[32] = "-", coefficient[32] = "-";
    update_resistance_calculation(count, bands, value);
    if(has_tolerance(count)) update_resistance_tolerance(count, bands, tolerance);
    if(has_temp_coeff(count)) update_resistance_temp_coeff(count, bands, coefficient);
    printf("%s|%s|%s\n", value, tolerance, coefficient);
}

#elif defined VOLTCALC
// The voltage, the resistance and the current as they are typed, with 0 for what is not known. The app has 11 bytes
// for each of them and writes a longer result over the next one. Here there is room after them.
typedef struct {
    char V[400], R[400], I[400];
} App;
#define FURI_LOG_D(...)
// The app frees what it does not own.
#define strtod(text, end) strtod(text, (*(end) = NULL, NULL))
#include "part.c"

static void answer(char* line) {
    static App app;
    sscanf(line, "%399s %399s %399s", app.V, app.R, app.I);
    calculate_values(&app);
    printf("%s %s %s\n", app.V, app.R, app.I);
}
#endif

int main(void) {
    char line[1024];
    while(fgets(line, sizeof(line), stdin)) {
        line[strcspn(line, "\n")] = 0;
        answer(line);
    }
}
