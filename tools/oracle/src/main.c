// SPDX-License-Identifier: GPL-3.0-only
// Reads one request per line and writes one line of JSON for each.
//
// Each request runs in a child process of its own. So a crash of Momentum ends that request and not the program, and no
// request can see what another one left in memory.
#include "oracle.h"

#include <inttypes.h>
#include <math.h>
#include <signal.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

#define SECONDS_BEFORE_IT_HANGS 20
#define MARKS_CAPACITY          32

typedef struct {
    const char* file;
    int line;
} Mark;

typedef struct {
    const char* key;
    Mark items[MARKS_CAPACITY];
    size_t count;
} Marks;

static char* answer;
static size_t answer_size;
static FILE* out;
static bool needs_comma;

static Marks asserts = {.key = "asserts"};
static Marks undefined = {.key = "undefined"};

static void mark(Marks* marks, const char* file, int line) {
    for(size_t i = 0; i < marks->count; i++) {
        if(marks->items[i].line == line && strcmp(marks->items[i].file, file) == 0) return;
    }
    if(marks->count < MARKS_CAPACITY) marks->items[marks->count++] = (Mark){file, line};
}

static void put_marks(const Marks* marks) {
    if(!marks->count) return;
    open_list(marks->key);
    for(size_t i = 0; i < marks->count; i++) {
        char place[256];
        snprintf(place, sizeof(place), "%s:%d", marks->items[i].file, marks->items[i].line);
        put_text(NULL, place);
    }
    close_list();
}

static void start_answer(void) {
    out = open_memstream(&answer, &answer_size);
    needs_comma = false;
    open_object(NULL);
}

static _Noreturn void send_answer(void) {
    put_marks(&asserts);
    put_marks(&undefined);
    close_object();
    fclose(out);
    puts(answer);
    fflush(stdout);
    _exit(0);
}

void refuse(const char* format, ...) {
    char message[512];
    va_list args;
    va_start(args, format);
    vsnprintf(message, sizeof(message), format, args);
    va_end(args);

    start_answer();
    put_text("refused", message);
    send_answer();
}

// What Momentum's furi_check and furi_crash come to.
_Noreturn void oracle_crash(const char* what, const char* file, int line) {
    char place[256];
    snprintf(place, sizeof(place), "%s:%d", file, line);

    start_answer();
    put_text("crash", what ? what : "furi_crash");
    put_text("at", place);
    send_answer();
}

void oracle_assert(const char* file, int line) {
    mark(&asserts, file, line);
}

// The compiler calls these where C does not say what comes out. There the PC and the Flipper can differ: a shift by 32
// gives 0 on ARM and leaves the value as it is on x86. An answer with such a mark is not to be trusted.
typedef struct {
    const char* file;
    uint32_t line;
    uint32_t column;
} Place;

void __ubsan_handle_shift_out_of_bounds(const Place* place, uintptr_t left, uintptr_t right) {
    (void)left;
    (void)right;
    mark(&undefined, place->file, place->line);
}

void __ubsan_handle_divrem_overflow(const Place* place, uintptr_t left, uintptr_t right) {
    (void)left;
    (void)right;
    mark(&undefined, place->file, place->line);
}

void __ubsan_handle_float_cast_overflow(const Place* place, uintptr_t from) {
    (void)from;
    mark(&undefined, place->file, place->line);
}

void __ubsan_handle_out_of_bounds(const Place* place, uintptr_t index) {
    (void)index;
    mark(&undefined, place->file, place->line);
}

static void write_quoted(const void* bytes, size_t size) {
    const uint8_t* text = bytes;
    fputc('"', out);
    for(size_t i = 0; i < size; i++) {
        switch(text[i]) {
        case '"':
            fputs("\\\"", out);
            break;
        case '\\':
            fputs("\\\\", out);
            break;
        case '\n':
            fputs("\\n", out);
            break;
        case '\r':
            fputs("\\r", out);
            break;
        case '\t':
            fputs("\\t", out);
            break;
        default:
            // One byte is one character here, whatever the encoding was.
            if(text[i] < 0x20 || text[i] >= 0x7F) {
                fprintf(out, "\\u%04x", text[i]);
            } else {
                fputc(text[i], out);
            }
        }
    }
    fputc('"', out);
}

static void start_value(const char* key) {
    if(needs_comma) fputc(',', out);
    needs_comma = true;
    if(key) {
        write_quoted(key, strlen(key));
        fputc(':', out);
    }
}

void open_object(const char* key) {
    start_value(key);
    fputc('{', out);
    needs_comma = false;
}

void close_object(void) {
    fputc('}', out);
    needs_comma = true;
}

void open_list(const char* key) {
    start_value(key);
    fputc('[', out);
    needs_comma = false;
}

void close_list(void) {
    fputc(']', out);
    needs_comma = true;
}

void put_number(const char* key, int64_t value) {
    start_value(key);
    fprintf(out, "%" PRId64, value);
}

void put_double(const char* key, double value) {
    start_value(key);
    // JSON has no word for what is not a number.
    if(isfinite(value)) {
        fprintf(out, "%.9g", value);
    } else {
        fputs("null", out);
    }
}

void put_bool(const char* key, bool value) {
    start_value(key);
    fputs(value ? "true" : "false", out);
}

void put_text(const char* key, const char* value) {
    put_bytes_as_text(key, value, strlen(value));
}

void put_bytes_as_text(const char* key, const void* bytes, size_t size) {
    start_value(key);
    write_quoted(bytes, size);
}

void put_hex(const char* key, const void* bytes, size_t size) {
    start_value(key);
    fputc('"', out);
    for(size_t i = 0; i < size; i++) {
        fprintf(out, "%02X", ((const uint8_t*)bytes)[i]);
    }
    fputc('"', out);
}

void put_words(const char* key, const uint32_t* items, size_t count) {
    open_list(key);
    for(size_t i = 0; i < count; i++) {
        put_number(NULL, items[i]);
    }
    close_list();
}

void put_pulses(const char* key, const Pulses* pulses) {
    open_list(key);
    for(size_t i = 0; i < pulses->count; i++) {
        put_number(NULL, pulses->items[i]);
    }
    close_list();
}

bool more_words(Words* words) {
    while(*words->rest == ' ') {
        words->rest++;
    }
    return *words->rest != 0;
}

static Word read_file(const char* path) {
    FILE* file = fopen(path, "rb");
    if(!file) refuse("cannot open %s", path);
    fseek(file, 0, SEEK_END);
    size_t size = ftell(file);
    rewind(file);
    char* bytes = calloc(1, size + 1);
    if(fread(bytes, 1, size, file) != size) refuse("cannot read %s", path);
    fclose(file);
    return (Word){bytes, size};
}

static int hex_digit(char c) {
    if(c >= '0' && c <= '9') return c - '0';
    if(c >= 'a' && c <= 'f') return c - 'a' + 10;
    if(c >= 'A' && c <= 'F') return c - 'A' + 10;
    refuse("'%c' is not a hex digit", c);
}

static char escaped(char** from) {
    char c = *(*from)++;
    switch(c) {
    case 'n':
        return '\n';
    case 'r':
        return '\r';
    case 't':
        return '\t';
    case '"':
    case '\\':
        return c;
    case 'x': {
        int high = hex_digit(*(*from)++);
        int low = hex_digit(*(*from)++);
        return high << 4 | low;
    }
    default:
        refuse("there is no escape \\%c", c);
    }
}

static Word read_quoted(Words* words) {
    char* from = words->rest + 1;
    char* to = from;
    Word word = {from, 0};
    while(*from != '"') {
        if(!*from) refuse("a quote has no end");
        char c = *from++;
        *to++ = c == '\\' ? escaped(&from) : c;
    }
    words->rest = from + 1;
    word.size = to - word.bytes;
    *to = 0;
    return word;
}

Word next_word(Words* words) {
    if(!more_words(words)) refuse("the request ends too early");
    if(*words->rest == '"') return read_quoted(words);

    Word word = {words->rest, strcspn(words->rest, " ")};
    words->rest += word.size;
    if(*words->rest) *words->rest++ = 0;
    return *word.bytes == '@' ? read_file(word.bytes + 1) : word;
}

const char* next_name(Words* words) {
    return next_word(words).bytes;
}

int64_t next_number(Words* words) {
    Word word = next_word(words);
    char* end;
    int64_t number = strtoll(word.bytes, &end, 0);
    if(!word.size || *end) refuse("%s is not a number", word.bytes);
    return number;
}

int64_t next_number_between(Words* words, int64_t least, int64_t most) {
    int64_t number = next_number(words);
    if(number < least || number > most) {
        refuse("%" PRId64 " is not between %" PRId64 " and %" PRId64, number, least, most);
    }
    return number;
}

size_t next_hex(Words* words, uint8_t* bytes, size_t capacity) {
    Word word = next_word(words);
    if(word.size % 2) refuse("%s has half a byte", word.bytes);
    if(word.size / 2 > capacity) refuse("%s has more than %zu bytes", word.bytes, capacity);
    for(size_t i = 0; i < word.size / 2; i++) {
        bytes[i] = hex_digit(word.bytes[2 * i]) << 4 | hex_digit(word.bytes[2 * i + 1]);
    }
    return word.size / 2;
}

static void push_pulse(Pulses* pulses, Pulse pulse) {
    // The room doubles each time the count reaches a power of two.
    if((pulses->count & (pulses->count - 1)) == 0) {
        size_t room = pulses->count ? pulses->count * 2 : 1;
        pulses->items = realloc(pulses->items, room * sizeof(Pulse));
    }
    pulses->items[pulses->count++] = pulse;
}

Pulses rest_as_pulses(Words* words) {
    Pulses pulses = {0};
    while(more_words(words)) {
        push_pulse(&pulses, next_number(words));
    }
    return pulses;
}

void add_pulse(Pulses* pulses, bool level, uint32_t duration) {
    if(!duration) return;
    Pulse pulse = level ? (Pulse)duration : -(Pulse)duration;
    Pulse* last = pulses->count ? &pulses->items[pulses->count - 1] : NULL;
    if(last && (*last > 0) == level) {
        *last += pulse;
    } else {
        push_pulse(pulses, pulse);
    }
}

static _Noreturn void serve(char* line) {
    static const struct {
        const char* name;
        void (*answer)(Words* words);
    } areas[] = {
        {"badusb", answer_badusb},
        {"expansion", answer_expansion},
        {"gps", answer_gps},
        {"bluetooth", answer_bluetooth},
        {"ccid", answer_ccid},
        {"console", answer_console},
        {"findmy", answer_findmy},
        {"infrared", answer_infrared},
        {"library", answer_library},
        {"format", answer_format},
        {"lfrfid", answer_lfrfid},
        {"lfrfid_tools", answer_lfrfid_tools},
        {"subghz", answer_subghz},
        {"subghz-engine", answer_subghz_engine},
        {"nfc", answer_nfc},
        {"nfc-base", answer_nfc_base},
        {"nfc-ultralight", answer_nfc_ultralight},
        {"nfc-felica", answer_nfc_felica},
        {"nfc-cards", answer_nfc_cards},
        {"nfc-chip", answer_nfc_chip},
        {"ibutton", answer_ibutton},
        {"nfc-desfire", answer_nfc_desfire},
        {"cc1101", answer_cc1101},
        {"u2f", answer_u2f},
        {"packs", answer_packs},
        {"old-settings", answer_old_settings},
        {"toolbox", answer_toolbox},
    };

    alarm(SECONDS_BEFORE_IT_HANGS);
    Words words = {line};
    const char* name = next_name(&words);
    for(size_t i = 0; i < sizeof(areas) / sizeof(areas[0]); i++) {
        if(strcmp(areas[i].name, name) == 0) {
            start_answer();
            areas[i].answer(&words);
            send_answer();
        }
    }
    refuse("there is no area %s", name);
}

int main(void) {
    char* line = NULL;
    size_t room = 0;
    ssize_t size;
    while((size = getline(&line, &room, stdin)) > 0) {
        if(line[size - 1] == '\n') line[size - 1] = 0;

        pid_t child = fork();
        if(child < 0) {
            perror("oracle: fork");
            return 1;
        }
        if(child == 0) serve(line);

        int status;
        waitpid(child, &status, 0);
        if(WIFSIGNALED(status)) {
            int cause = WTERMSIG(status);
            printf("{\"crash\":\"%s\"}\n", cause == SIGALRM ? "hang" : strsignal(cause));
            fflush(stdout);
        }
    }
    return 0;
}
