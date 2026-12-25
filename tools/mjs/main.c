// SPDX-License-Identifier: GPL-3.0-only
// Runs one script on mJS, as Momentum builds it, and prints what the script did. It only uses mJS's public headers.
#include <stdarg.h>

#include "host.h"
#include "mjs_array_buf_public.h"
#include "mjs_array_public.h"
#include "mjs_core_public.h"
#include "mjs_exec_public.h"
#include "mjs_object_public.h"
#include "mjs_primitive_public.h"
#include "mjs_string_public.h"
#include "mjs_util_public.h"
#include "strint.h"

int vsnprintf_(char* buffer, size_t count, const char* format, va_list va);

// Momentum gives every printf of the firmware to printf_tiny, and numbers look like it writes them.
int __wrap_vsnprintf(char* buffer, size_t count, const char* format, va_list va) {
    return vsnprintf_(buffer, count, format, va);
}

int __wrap_snprintf(char* buffer, size_t count, const char* format, ...) {
    va_list va;
    va_start(va, format);
    int length = vsnprintf_(buffer, count, format, va);
    va_end(va);
    return length;
}

void _putchar(char character) {
    putchar(character);
}

// As in newlib: only base 10 has a sign.
char* itoa(int value, char* text, int base) {
    char digits[33];
    int length = 0;
    int negative = base == 10 && value < 0;
    unsigned rest = negative ? -(unsigned)value : (unsigned)value;
    if(base < 2 || base > 36) {
        *text = 0;
        return NULL;
    }
    do {
        digits[length++] = "0123456789abcdefghijklmnopqrstuvwxyz"[rest % base];
        rest /= base;
    } while(rest);
    char* end = text;
    if(negative) *end++ = '-';
    while(length) *end++ = digits[--length];
    *end = 0;
    return text;
}

char* read_file(const char* path, size_t* size) {
    FILE* file = fopen(path, "rb");
    if(!file) return NULL;
    char* text = NULL;
    size_t length = 0;
    for(;;) {
        text = realloc(text, length + 4097);
        size_t got = fread(text + length, 1, 4096, file);
        if(!got) break;
        length += got;
    }
    fclose(file);
    text[length] = 0;
    *size = length;
    return text;
}

void write_arguments(struct mjs* mjs, const char* prefix) {
    fputs(prefix, stdout);
    for(int i = 0; i < mjs_nargs(mjs); i++) {
        char* text = NULL;
        size_t length = 0;
        int owned = 0;
        mjs_val_t argument = mjs_arg(mjs, i);
        mjs_err_t error = mjs_to_string(mjs, &argument, &text, &length, &owned);
        if(error != MJS_OK) {
            fputs("err ", stdout);
            fputs(mjs_strerror(mjs, error), stdout);
        } else {
            fputs(text, stdout);
        }
        putchar(' ');
        if(owned) free(text);
    }
    putchar('\n');
    mjs_return(mjs, MJS_UNDEFINED);
}

static void js_print(struct mjs* mjs) {
    write_arguments(mjs, "");
}

static void js_log(struct mjs* mjs) {
    write_arguments(mjs, "[log] ");
}

static void js_warn(struct mjs* mjs) {
    write_arguments(mjs, "[warn] ");
}

static void js_error(struct mjs* mjs) {
    write_arguments(mjs, "[error] ");
}

static void js_debug(struct mjs* mjs) {
    write_arguments(mjs, "[debug] ");
}

static void sort_keys(struct mjs* mjs, mjs_val_t* keys, int count) {
    for(int i = 1; i < count; i++) {
        for(int j = i; j > 0; j--) {
            if(strcmp(mjs_get_cstring(mjs, &keys[j - 1]), mjs_get_cstring(mjs, &keys[j])) <= 0) break;
            mjs_val_t key = keys[j];
            keys[j] = keys[j - 1];
            keys[j - 1] = key;
        }
    }
}

void show(struct mjs* mjs, mjs_val_t value, int depth) {
    const char* name = name_of(value);
    if(name) {
        fprintf(stdout, "<%s>", name);
    } else if(mjs_is_number(value)) {
        double number = mjs_get_double(mjs, value);
        uint64_t bits;
        memcpy(&bits, &number, sizeof(bits));
        if(number != number) {
            fputs("nan", stdout);
        } else {
            fprintf(stdout, "%.17g", number);
        }
    } else if(mjs_is_string(value)) {
        size_t length = 0;
        const char* text = mjs_get_string(mjs, &value, &length);
        putchar('"');
        for(size_t i = 0; i < length; i++) {
            unsigned char byte = text[i];
            if(byte < 32 || byte > 126 || byte == '"' || byte == '\\') {
                fprintf(stdout, "\\x%02x", byte);
            } else {
                putchar(byte);
            }
        }
        putchar('"');
    } else if(mjs_is_boolean(value)) {
        fputs(mjs_get_bool(mjs, value) ? "true" : "false", stdout);
    } else if(mjs_is_array_buf(value)) {
        size_t length = 0;
        char* bytes = mjs_array_buf_get_ptr(mjs, value, &length);
        fputs("buffer(", stdout);
        for(size_t i = 0; i < length; i++) fprintf(stdout, "%02x", (unsigned char)bytes[i]);
        putchar(')');
    } else if(mjs_is_data_view(value)) {
        fputs("view:", stdout);
        show(mjs, mjs_dataview_get_buf(mjs, value), depth);
    } else if(mjs_is_array(value)) {
        if(depth > 4) {
            fputs("[...]", stdout);
            return;
        }
        putchar('[');
        unsigned long length = mjs_array_length(mjs, value);
        for(unsigned long i = 0; i < length; i++) {
            if(i) fputs(", ", stdout);
            show(mjs, mjs_array_get(mjs, value, i), depth + 1);
        }
        putchar(']');
    } else if(mjs_is_object(value)) {
        if(depth > 4) {
            fputs("{...}", stdout);
            return;
        }
        putchar('{');
        mjs_val_t iterator = MJS_UNDEFINED;
        mjs_val_t key, *keys = NULL;
        int count = 0;
        while((key = mjs_next(mjs, value, &iterator)) != MJS_UNDEFINED) {
            keys = realloc(keys, (count + 1) * sizeof(key));
            keys[count++] = key;
        }
        if(is_session) sort_keys(mjs, keys, count);
        for(int i = 0; i < count; i++) {
            if(i) fputs(", ", stdout);
            show(mjs, keys[i], depth);
            fputs(": ", stdout);
            show(mjs, mjs_get_v(mjs, value, keys[i]), depth + 1);
        }
        free(keys);
        putchar('}');
    } else {
        fputs(mjs_typeof(value), stdout);
    }
}

// Not Momentum's: shows a value whole, with the bytes of a text and what is inside an object.
static void js_show(struct mjs* mjs) {
    for(int i = 0; i < mjs_nargs(mjs); i++) {
        if(i) putchar(' ');
        show(mjs, mjs_arg(mjs, i), 0);
    }
    putchar('\n');
    mjs_return(mjs, MJS_UNDEFINED);
}

static void js_delay(struct mjs* mjs) {
    if(mjs_nargs(mjs) != 1 || !mjs_is_number(mjs_arg(mjs, 0))) {
        mjs_prepend_errorf(mjs, MJS_BAD_ARGS_ERROR, "");
    }
    mjs_return(mjs, MJS_UNDEFINED);
}

static void js_parse_int(struct mjs* mjs) {
    mjs_val_t text = mjs_arg(mjs, 0);
    mjs_val_t base = mjs_arg(mjs, 1);
    int32_t number = 0;
    if(!mjs_is_string(text) || (mjs_nargs(mjs) > 1 && !mjs_is_number(base))) {
        mjs_prepend_errorf(mjs, MJS_BAD_ARGS_ERROR, "");
    } else if(
        strint_to_int32(
            mjs_get_cstring(mjs, &text), NULL, &number, mjs_nargs(mjs) > 1 ? mjs_get_int32(mjs, base) : 10) !=
        StrintParseNoError) {
        number = 0;
    }
    mjs_return(mjs, mjs_mk_number(mjs, number));
}

static void js_require(struct mjs* mjs) {
    mjs_val_t name = mjs_arg(mjs, 0);
    size_t length = 0;
    const char* text = mjs_get_string(mjs, &name, &length);
    if(!length || !text) {
        mjs_prepend_errorf(mjs, MJS_BAD_ARGS_ERROR, "String argument is expected");
    } else {
        mjs_prepend_errorf(mjs, MJS_BAD_ARGS_ERROR, "\"%s\" module load fail", text);
    }
    mjs_return(mjs, MJS_UNDEFINED);
}

// The names that a script finds when it runs by itself.
static const char* start_script(struct mjs* mjs, const char* path) {
    mjs_val_t global = mjs_get_global(mjs);
    mjs_val_t console = mjs_mk_object(mjs);
    mjs_set(mjs, global, "__filename", ~0, mjs_mk_string(mjs, path, ~0, 1));
    mjs_set(mjs, global, "__dirname", ~0, mjs_mk_string(mjs, ".", ~0, 1));
    mjs_set(mjs, global, "print", ~0, MJS_MK_FN(js_print));
    mjs_set(mjs, global, "delay", ~0, MJS_MK_FN(js_delay));
    mjs_set(mjs, global, "require", ~0, MJS_MK_FN(js_require));
    mjs_set(mjs, global, "show", ~0, MJS_MK_FN(js_show));
    mjs_set(mjs, global, "console", ~0, console);
    mjs_set(mjs, console, "log", ~0, MJS_MK_FN(js_log));
    mjs_set(mjs, console, "warn", ~0, MJS_MK_FN(js_warn));
    mjs_set(mjs, console, "error", ~0, MJS_MK_FN(js_error));
    mjs_set(mjs, console, "debug", ~0, MJS_MK_FN(js_debug));
    return path;
}

int main(int count, char** arguments) {
    if(count < 2) return 64;
    struct mjs* mjs = mjs_create(NULL);
    mjs_set(mjs, mjs_get_global(mjs), "parseInt", ~0, MJS_MK_FN(js_parse_int));
    is_session = !strcmp(arguments[1], "session") && count > 2;
    const char* path = is_session ? start_session(mjs, arguments[2]) : start_script(mjs, arguments[1]);

    mjs_val_t result = MJS_UNDEFINED;
    mjs_err_t error = mjs_exec_file(mjs, path, &result);
    if(error != MJS_OK) {
        fprintf(stdout, "= %s\n", mjs_strerror(mjs, error));
        const char* trace = mjs_get_stack_trace(mjs);
        if(trace) fputs(trace, stdout);
        putchar('\n');
    } else {
        fputs("= ", stdout);
        show(mjs, result, 0);
        putchar('\n');
    }
    return 0;
}
