// SPDX-License-Identifier: GPL-3.0-only

// Asks the CODE-39 loader of Momentum's Barcode app. Its first argument is the file of the app with the letters, and
// each line is what a file has as data. The answer is nine digits for each letter in the code, a 1 for a wide bar or
// space, or "refused".

#include <ctype.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// Of what the app wants from the firmware, the loader only touches a few strings and a file that it reads by key.
typedef struct {
    char text[4096];
} FuriString;
static FuriString* furi_string_alloc(void) {
    return calloc(1, sizeof(FuriString));
}
#define furi_string_free free
static size_t furi_string_size(const FuriString* string) {
    return strlen(string->text);
}
static char furi_string_get_char(const FuriString* string, size_t at) {
    return string->text[at];
}
static void furi_string_push_back(FuriString* string, char letter) {
    strncat(string->text, &letter, 1);
}
static void furi_string_cat(FuriString* string, const FuriString* other) {
    strcat(string->text, other->text);
}
static void furi_string_set(FuriString* string, const FuriString* other) {
    strcpy(string->text, other->text);
}
static bool furi_string_start_with(const FuriString* string, const char* start) {
    return strncmp(string->text, start, strlen(start)) == 0;
}
static bool furi_string_end_with(const FuriString* string, const char* end) {
    size_t length = strlen(string->text);
    return length >= strlen(end) && strcmp(string->text + length - strlen(end), end) == 0;
}

typedef void Storage;
typedef FILE FlipperFormat;
static FILE* encodings;
#define furi_record_open(record) 0
#define furi_record_close(record)
#define flipper_format_file_alloc(storage) (rewind(encodings), encodings)
#define flipper_format_file_open_existing(file, path) true
#define flipper_format_rewind rewind
#define flipper_format_free(file)
#define FURI_LOG_E(...)
#define FURI_LOG_I(...)
static bool flipper_format_read_string(FlipperFormat* file, const char* key, FuriString* value) {
    char line[256];
    while (fgets(line, sizeof line, file)) {
        line[strcspn(line, "\r\n")] = 0;
        if (strncmp(line, key, strlen(key)) == 0 && strncmp(line + strlen(key), ": ", 2) == 0) {
            strcpy(value->text, line + strlen(key) + 2);
            return true;
        }
    }
    return false;
}

typedef enum { WrongNumberOfDigits, InvalidCharacters, MissingEncodingTable, OKCode } ErrorCode;
typedef struct {
    int min_digits;
} BarcodeTypeObj;
typedef struct {
    BarcodeTypeObj* type_obj;
    FuriString* raw_data;
    FuriString* correct_data;
    bool valid;
    ErrorCode reason;
} BarcodeData;
#include "code_39_loader.c"

int main(int count, char** names) {
    encodings = count == 2 ? fopen(names[1], "r") : NULL;
    if (!encodings) {
        return 1;
    }
    char line[1024];
    while (fgets(line, sizeof line, stdin)) {
        line[strcspn(line, "\n")] = 0;
        BarcodeTypeObj type = {1};
        BarcodeData data = {&type, furi_string_alloc(), furi_string_alloc(), true, OKCode};
        strcpy(data.raw_data->text, line);
        code_39_loader(&data);
        puts(data.valid ? data.correct_data->text : "refused");
        furi_string_free(data.raw_data);
        furi_string_free(data.correct_data);
    }
}
