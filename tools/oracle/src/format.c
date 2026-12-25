// SPDX-License-Identifier: GPL-3.0-only
// Flipper Format: a file, and then any number of steps on it. Each step is called as the function of flipper_format.h,
// without its prefix. A list of values is one word: "1 2 3", or hex without spaces.
#include "oracle.h"

#include <flipper_format/flipper_format.h>
#include <string.h>

#define PATH            "/ext/file"
#define VALUES_CAPACITY 256

typedef enum {
    Text,
    Hex,
    Hex64,
    Uint32,
    Int32,
    Float,
    Bool,
} Type;

static const struct {
    const char* name;
    Type type;
} types[] = {
    {"string", Text},
    {"hex", Hex},
    {"hex_uint64", Hex64},
    {"uint32", Uint32},
    {"int32", Int32},
    {"float", Float},
    {"bool", Bool},
};

typedef struct {
    union {
        const char* text;
        uint8_t hex[VALUES_CAPACITY];
        uint64_t hex64[VALUES_CAPACITY];
        uint32_t uint32[VALUES_CAPACITY];
        int32_t int32[VALUES_CAPACITY];
        float floats[VALUES_CAPACITY];
        bool bools[VALUES_CAPACITY];
    };
    size_t count;
} Values;

static Type type_named(const char* name) {
    for(size_t i = 0; i < COUNT_OF(types); i++) {
        if(strcmp(types[i].name, name) == 0) return types[i].type;
    }
    refuse("there is no type %s", name);
}

static void next_values(Words* words, Type type, Values* values) {
    if(type == Text) {
        values->text = next_name(words);
        values->count = 1;
        return;
    }
    if(type == Hex) {
        values->count = next_hex(words, values->hex, VALUES_CAPACITY);
        return;
    }
    Words list = {next_word(words).bytes};
    values->count = 0;
    while(more_words(&list)) {
        if(values->count == VALUES_CAPACITY) refuse("too many values");
        size_t i = values->count++;
        switch(type) {
        case Hex64:
            values->hex64[i] = strtoull(next_name(&list), NULL, 16);
            break;
        case Uint32:
            values->uint32[i] = next_number_between(&list, 0, UINT32_MAX);
            break;
        case Int32:
            values->int32[i] = next_number_between(&list, INT32_MIN, INT32_MAX);
            break;
        case Float:
            values->floats[i] = strtof(next_name(&list), NULL);
            break;
        case Bool:
            values->bools[i] = strcmp(next_name(&list), "true") == 0;
            break;
        case Text:
        case Hex:
            break;
        }
    }
}

static bool read(FlipperFormat* format, const char* key, Type type, uint16_t count) {
    Values values = {0};
    bool found = false;
    switch(type) {
    case Text: {
        FuriString* text = furi_string_alloc();
        if(flipper_format_read_string(format, key, text)) {
            put_bytes_as_text(NULL, furi_string_get_cstr(text), furi_string_size(text));
            return true;
        }
        return false;
    }
    case Hex:
        found = flipper_format_read_hex(format, key, values.hex, count);
        break;
    case Hex64:
        found = flipper_format_read_hex_uint64(format, key, values.hex64, count);
        break;
    case Uint32:
        found = flipper_format_read_uint32(format, key, values.uint32, count);
        break;
    case Int32:
        found = flipper_format_read_int32(format, key, values.int32, count);
        break;
    case Float:
        found = flipper_format_read_float(format, key, values.floats, count);
        break;
    case Bool:
        found = flipper_format_read_bool(format, key, values.bools, count);
        break;
    }
    if(!found) return false;

    if(type == Hex) {
        put_hex(NULL, values.hex, count);
        return true;
    }
    open_list(NULL);
    for(size_t i = 0; i < count; i++) {
        switch(type) {
        case Hex64: {
            char text[17];
            snprintf(text, sizeof(text), "%016llX", values.hex64[i]);
            put_text(NULL, text);
        } break;
        case Uint32:
            put_number(NULL, values.uint32[i]);
            break;
        case Int32:
            put_number(NULL, values.int32[i]);
            break;
        case Float:
            put_double(NULL, (double)values.floats[i]);
            break;
        case Bool:
            put_bool(NULL, values.bools[i]);
            break;
        case Text:
        case Hex:
            break;
        }
    }
    close_list();
    return true;
}

static bool write(FlipperFormat* format, const char* key, Type type, const Values* values) {
    switch(type) {
    case Text:
        return flipper_format_write_string_cstr(format, key, values->text);
    case Hex:
        return flipper_format_write_hex(format, key, values->hex, values->count);
    case Hex64:
        return flipper_format_write_hex_uint64(format, key, values->hex64, values->count);
    case Uint32:
        return flipper_format_write_uint32(format, key, values->uint32, values->count);
    case Int32:
        return flipper_format_write_int32(format, key, values->int32, values->count);
    case Float:
        return flipper_format_write_float(format, key, values->floats, values->count);
    case Bool:
        return flipper_format_write_bool(format, key, values->bools, values->count);
    }
    return false;
}

static bool update(FlipperFormat* format, const char* key, Type type, const Values* values) {
    switch(type) {
    case Text:
        return flipper_format_update_string_cstr(format, key, values->text);
    case Hex:
        return flipper_format_update_hex(format, key, values->hex, values->count);
    case Hex64:
        refuse("there is no update of hex_uint64");
    case Uint32:
        return flipper_format_update_uint32(format, key, values->uint32, values->count);
    case Int32:
        return flipper_format_update_int32(format, key, values->int32, values->count);
    case Float:
        return flipper_format_update_float(format, key, values->floats, values->count);
    case Bool:
        return flipper_format_update_bool(format, key, values->bools, values->count);
    }
    return false;
}

static bool insert(FlipperFormat* format, const char* key, Type type, const Values* values) {
    switch(type) {
    case Text:
        return flipper_format_insert_or_update_string_cstr(format, key, values->text);
    case Hex:
        return flipper_format_insert_or_update_hex(format, key, values->hex, values->count);
    case Hex64:
        refuse("there is no insert of hex_uint64");
    case Uint32:
        return flipper_format_insert_or_update_uint32(format, key, values->uint32, values->count);
    case Int32:
        return flipper_format_insert_or_update_int32(format, key, values->int32, values->count);
    case Float:
        return flipper_format_insert_or_update_float(format, key, values->floats, values->count);
    case Bool:
        return flipper_format_insert_or_update_bool(format, key, values->bools, values->count);
    }
    return false;
}

// The type of a step such as read_uint32, or NULL when it is another kind of step.
static const char* after(const char* step, const char* prefix) {
    size_t size = strlen(prefix);
    return strncmp(step, prefix, size) == 0 ? step + size : NULL;
}

static void take_step(FlipperFormat* format, const char* step, Words* words) {
    typedef bool (*Change)(FlipperFormat*, const char*, Type, const Values*);
    static const struct {
        const char* prefix;
        Change change;
    } changes[] = {
        {"insert_or_update_", insert},
        {"update_", update},
        {"write_", write},
    };

    if(strcmp(step, "read_header") == 0) {
        FuriString* filetype = furi_string_alloc();
        uint32_t version = 0;
        if(!flipper_format_read_header(format, filetype, &version)) {
            put_bool(NULL, false);
            return;
        }
        open_list(NULL);
        put_bytes_as_text(NULL, furi_string_get_cstr(filetype), furi_string_size(filetype));
        put_number(NULL, version);
        close_list();
    } else if(strcmp(step, "write_header") == 0) {
        const char* filetype = next_name(words);
        uint32_t version = next_number_between(words, 0, UINT32_MAX);
        put_bool(NULL, flipper_format_write_header_cstr(format, filetype, version));
    } else if(strcmp(step, "write_comment") == 0) {
        put_bool(NULL, flipper_format_write_comment_cstr(format, next_name(words)));
    } else if(strcmp(step, "write_empty_line") == 0) {
        put_bool(NULL, flipper_format_write_empty_line(format));
    } else if(strcmp(step, "get_value_count") == 0) {
        uint32_t count = 0;
        if(flipper_format_get_value_count(format, next_name(words), &count)) {
            put_number(NULL, count);
        } else {
            put_bool(NULL, false);
        }
    } else if(strcmp(step, "key_exist") == 0) {
        put_bool(NULL, flipper_format_key_exist(format, next_name(words)));
    } else if(strcmp(step, "delete_key") == 0) {
        put_bool(NULL, flipper_format_delete_key(format, next_name(words)));
    } else if(strcmp(step, "rewind") == 0) {
        put_bool(NULL, flipper_format_rewind(format));
    } else if(strcmp(step, "seek_to_end") == 0) {
        put_bool(NULL, flipper_format_seek_to_end(format));
    } else if(strcmp(step, "strict") == 0) {
        flipper_format_set_strict_mode(format, true);
        put_bool(NULL, true);
    } else if(after(step, "read_")) {
        Type type = type_named(after(step, "read_"));
        const char* key = next_name(words);
        uint16_t count = type == Text ? 1 : next_number_between(words, 0, VALUES_CAPACITY);
        if(!read(format, key, type, count)) put_bool(NULL, false);
    } else {
        for(size_t i = 0; i < COUNT_OF(changes); i++) {
            const char* name = after(step, changes[i].prefix);
            if(!name) continue;
            Type type = type_named(name);
            const char* key = next_name(words);
            Values values = {0};
            next_values(words, type, &values);
            put_bool(NULL, changes[i].change(format, key, type, &values));
            return;
        }
        refuse("there is no step %s", step);
    }
}

// The two ways that Momentum opens a file share nothing below the first call, so both can be asked.
void answer_format(Words* words) {
    const char* way = next_name(words);
    Word text = next_word(words);
    card_put(PATH, text.bytes, text.size);

    Storage* storage = furi_record_open(RECORD_STORAGE);
    FlipperFormat* format;
    if(strcmp(way, "file") == 0) {
        format = flipper_format_file_alloc(storage);
        furi_check(flipper_format_file_open_existing(format, PATH));
    } else if(strcmp(way, "buffered") == 0) {
        format = flipper_format_buffered_file_alloc(storage);
        furi_check(flipper_format_buffered_file_open_existing(format, PATH));
    } else {
        refuse("a file is opened as file or buffered, not %s", way);
    }

    open_list("answers");
    while(more_words(words)) {
        take_step(format, next_name(words), words);
    }
    close_list();

    flipper_format_free(format);
    size_t size;
    const uint8_t* bytes = card_get(PATH, &size);
    put_bytes_as_text("text", bytes, size);
}
