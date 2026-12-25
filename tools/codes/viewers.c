// SPDX-License-Identifier: GPL-3.0-only

// What Momentum's viewers work out, with the lines of their source that viewers.py puts in the .inc files. It answers
// one line for each line it gets:
//
//     scroll SIZE PERCENT   the first byte that HEX Viewer shows after that
//     marks TEXT            how the text of a Widget begins, a paragraph in hex: its font, its side, and what is left
//     turn BYTES            the bytes of a picture, as Image Viewer gives them to the canvas

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define MIN(a, b) ((a) < (b) ? (a) : (b))
#define MAX(a, b) ((a) > (b) ? (a) : (b))

#include "hex_viewer.inc"

typedef enum { FontPrimary, FontSecondary, FontKeyboard } Font;
typedef enum { AlignLeft, AlignRight, AlignTop, AlignBottom, AlignCenter } Align;
typedef struct {
    const char* text;
} FuriString;
typedef struct {
    Font font;
    Align horizontal;
} TextScrollLineArray;

static char furi_string_get_char(const FuriString* string, size_t at) {
    return string->text[at];
}
static void furi_string_right(FuriString* string, size_t at) {
    string->text += MIN(at, strlen(string->text));
}

#include "marks.inc"
#include "turn.inc"

typedef struct {
    uint32_t file_size, file_offset;
} Model;
typedef struct {
    char percent_buf[8];
    Model* model;
} HexViewer;

static uint32_t scroll(uint32_t size, const char* typed) {
    Model model = {size, 0};
    HexViewer viewer = {"", &model}, *app = &viewer;
    strncpy(viewer.percent_buf, typed, sizeof(viewer.percent_buf) - 1);
#include "scroll.inc"
    return model.file_offset;
}

static size_t from_hex(const char* hex, char* bytes) {
    size_t count = strlen(hex) / 2;
    for(size_t at = 0; at < count; at++) {
        unsigned byte;
        sscanf(hex + 2 * at, "%2x", &byte);
        bytes[at] = byte;
    }
    bytes[count] = 0;
    return count;
}

int main(void) {
    static char what[16], first[8192], second[16], bytes[4097];
    while(scanf("%15s %8191s", what, first) == 2) {
        if(!strcmp(what, "scroll")) {
            scanf("%15s", second);
            printf("%u\n", scroll(strtoul(first, NULL, 10), second));
        } else if(!strcmp(what, "marks")) {
            from_hex(first, bytes);
            FuriString text = {bytes};
            TextScrollLineArray line = {FontSecondary, AlignLeft};
            while(widget_element_text_scroll_process_ctrl_symbols(&line, &text)) {
            }
            const char* fonts[] = {"bold", "plain", "even"};
            const char* sides[] = {"left", "right", "", "", "center"};
            printf("%s %s %zu\n", fonts[line.font], sides[line.horizontal], (size_t)(text.text - bytes));
        } else {
            size_t count = from_hex(first, bytes);
            for(size_t at = 0; at < count; at++) {
                printf("%02X", reverse_bits(bytes[at]));
            }
            printf("\n");
        }
    }
}
