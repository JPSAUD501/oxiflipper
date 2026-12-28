// SPDX-License-Identifier: GPL-3.0-only
// What Momentum's apps find ready in `lib`, and that has nothing to do with a radio or a screen.
#include "oracle.h"

#include <furi.h>
#include <bit_lib/bit_lib.h>
#include <mbedtls/md5.h>
#include <notification/notification_messages_notes.h>
#include <storage/storage.h>
#include <toolbox/args.h>
#include <toolbox/colors.h>
#include <toolbox/compress.h>
#include <toolbox/crc32_calc.h>
#include <toolbox/md5_calc.h>
#include <toolbox/name_generator.h>
#include <toolbox/tar/tar_archive.h>
#include <toolbox/varint.h>

#define ROOM   (1 << 20)
#define FOLDER "/ext/unpacked"

static uint8_t room[ROOM];

static void answer_sums(Words* words) {
    Word bytes = next_word(words);
    card_put("/ext/file", bytes.bytes, bytes.size);
    File* file = storage_file_alloc(NULL);
    FuriString* letters = furi_string_alloc();
    if(!md5_string_calc_file(file, "/ext/file", letters, NULL)) refuse("there is no file");
    put_text("md5", furi_string_get_cstr(letters));
    storage_file_open(file, "/ext/file", FSAM_READ, FSOM_OPEN_EXISTING);
    put_number("crc32", crc32_calc_file(file, NULL, NULL));
}

// ---------------------------------------------------------------------------------------------------------------------
// What is packed

static CompressConfigHeatshrink next_sizes(Words* words) {
    CompressConfigHeatshrink sizes = {.input_buffer_sz = 256};
    sizes.window_sz2 = next_number_between(words, 4, 15);
    sizes.lookahead_sz2 = next_number_between(words, 3, sizes.window_sz2 - 1);
    return sizes;
}

static void answer_squeeze(Words* words) {
    CompressConfigHeatshrink sizes = next_sizes(words);
    Word plain = next_word(words);
    size_t size;
    Compress* compress = compress_alloc(CompressTypeHeatshrink, &sizes);
    if(!compress_encode(compress, (uint8_t*)plain.bytes, plain.size, room, ROOM, &size)) refuse("it does not fit");
    put_hex("file", room, size);
}

typedef struct {
    Word file;
    size_t at;
} Source;

static int32_t read_source(void* context, uint8_t* buffer, size_t size) {
    Source* source = context;
    size_t count = MIN(size, source->file.size - source->at);
    memcpy(buffer, source->file.bytes + source->at, count);
    source->at += count;
    return count;
}

static CompressType next_type(Words* words, CompressConfigHeatshrink* sizes, CompressConfigGzip* gzip) {
    const char* type = next_name(words);
    if(strcmp(type, "gzip") == 0) {
        *gzip = (CompressConfigGzip){.dict_sz = 32 * 1024, .input_buffer_sz = 512};
        return CompressTypeGzip;
    }
    if(strcmp(type, "heatshrink") != 0) refuse("nothing is packed as %s", type);
    *sizes = next_sizes(words);
    return CompressTypeHeatshrink;
}

static void answer_stream(Words* words) {
    CompressConfigHeatshrink sizes;
    CompressConfigGzip gzip;
    CompressType type = next_type(words, &sizes, &gzip);
    Source source = {.file = next_word(words)};
    const void* config = type == CompressTypeGzip ? (const void*)&gzip : &sizes;
    CompressStreamDecoder* stream = compress_stream_decoder_alloc(type, config, read_source, &source);
    if(!stream) refuse("it is not packed so");
    open_list("steps");
    while(more_words(words)) {
        const char* step = next_name(words);
        bool is_done;
        open_object(NULL);
        if(strcmp(step, "read") == 0) {
            size_t size = next_number_between(words, 0, ROOM);
            is_done = compress_stream_decoder_read(stream, room, size);
            if(is_done) put_hex("bytes", room, size);
        } else if(strcmp(step, "seek") == 0) {
            is_done = compress_stream_decoder_seek(stream, next_number_between(words, 0, INT32_MAX));
        } else if(strcmp(step, "rewind") == 0) {
            source.at = 0;
            is_done = compress_stream_decoder_rewind(stream);
        } else {
            refuse("a packed stream cannot %s", step);
        }
        put_bool("done", is_done);
        put_number("at", compress_stream_decoder_tell(stream));
        close_object();
    }
    close_list();
}

// ---------------------------------------------------------------------------------------------------------------------
// Archives

static void answer_tar(Words* words) {
    TarArchive* tar = tar_archive_alloc(furi_record_open(RECORD_STORAGE));
    tar_archive_open(tar, "/ext/new.tar", TarOpenModeWrite);
    bool is_done = true;
    while(more_words(words) && is_done) {
        const char* step = next_name(words);
        const char* name = next_word(words).bytes;
        if(strcmp(step, "folder") == 0) {
            is_done = tar_archive_dir_add_element(tar, name);
        } else if(strcmp(step, "file") == 0) {
            Word bytes = next_word(words);
            is_done = tar_archive_store_data(tar, name, (const uint8_t*)bytes.bytes, bytes.size);
        } else {
            refuse("an archive has no %s", step);
        }
    }
    is_done = is_done && tar_archive_finalize(tar);
    put_bool("done", is_done);
    size_t size;
    const uint8_t* file = card_get("/ext/new.tar", &size);
    if(is_done) put_hex("file", file, size);
}

static bool put_name(const char* name, bool is_folder, void* context) {
    UNUSED(context);
    open_object(NULL);
    put_text("name", name);
    put_bool("folder", is_folder);
    close_object();
    return true;
}

static void put_unpacked(const char* key, const char* path) {
    size_t size;
    const uint8_t* bytes = card_get(path, &size);
    if(bytes) put_hex(key, bytes, size);
}

// The archive by its name, and then the files whose bytes are wanted.
static void answer_untar(Words* words) {
    const char* path = next_word(words).bytes;
    Word file = next_word(words);
    card_put(path, file.bytes, file.size);
    TarArchive* tar = tar_archive_alloc(furi_record_open(RECORD_STORAGE));
    if(!tar_archive_open(tar, path, tar_archive_get_mode_for_path(path))) refuse("it does not open");
    put_number("count", tar_archive_get_entries_count(tar));
    open_list("entries");
    tar_archive_set_file_callback(tar, put_name, NULL);
    bool is_done = tar_archive_unpack_to(tar, FOLDER, NULL);
    close_list();
    put_bool("done", is_done);
    open_list("files");
    while(more_words(words)) {
        const char* name = next_word(words).bytes;
        char unpacked[512];
        snprintf(unpacked, sizeof(unpacked), FOLDER "/%s", name);
        open_object(NULL);
        put_unpacked("bytes", unpacked);
        // The same one by itself.
        if(tar_archive_unpack_file(tar, name, "/ext/one")) put_unpacked("one", "/ext/one");
        close_object();
    }
    close_list();
}

// ---------------------------------------------------------------------------------------------------------------------
// Numbers and texts

static void answer_varint(Words* words) {
    int64_t value = next_number_between(words, INT32_MIN, UINT32_MAX);
    uint8_t bytes[5];
    if(value >= 0) put_hex("plain", bytes, varint_uint32_pack(value, bytes));
    if(value >= 0) put_number("plain_length", varint_uint32_length(value));
    if(value > INT32_MAX) return;
    put_hex("signed", bytes, varint_int32_pack(value, bytes));
    put_number("signed_length", varint_int32_length(value));
}

static void answer_unvarint(Words* words) {
    uint8_t bytes[16] = {0};
    size_t size = next_hex(words, bytes, 5);
    uint32_t plain;
    int32_t signed_one;
    put_number("length", varint_uint32_unpack(&plain, bytes, size));
    put_number("plain", plain);
    varint_int32_unpack(&signed_one, bytes, size);
    put_number("signed", signed_one);
}

static void answer_without(Words* words) {
    uint8_t bytes[32] = {0};
    next_hex(words, bytes, sizeof(bytes) - 1);
    size_t length = next_number_between(words, 0, 248);
    size_t count = bit_lib_remove_bit_every_nth(bytes, 0, length, next_number_between(words, 1, 255));
    put_number("count", count);
    // What is after them is left from before.
    if(count % 8) bytes[count / 8] &= 0xFF << (8 - count % 8);
    put_hex("bytes", bytes, (count + 7) / 8);
}

static void answer_color(Words* words) {
    RgbColor rgb = {0};
    rgb.r = next_number_between(words, 0, 255);
    rgb.g = next_number_between(words, 0, 255);
    rgb.b = next_number_between(words, 0, 255);
    HsvColor hsv = {0};
    rgb2hsv(&rgb, &hsv);
    put_number("h", hsv.h);
    put_number("s", hsv.s);
    put_number("v", hsv.v);
    // The same three numbers as a hue, a strength and a level.
    hsv = (HsvColor){.h = rgb.r, .s = rgb.g, .v = rgb.b};
    hsv2rgb(&hsv, &rgb);
    put_number("r", rgb.r);
    put_number("g", rgb.g);
    put_number("b", rgb.b);
}

static void answer_note(Words* words) {
    put_double("hertz", notification_messages_notes_frequency_from_name(next_word(words).bytes));
}

static void answer_duration(Words* words) {
    FuriString* text = furi_string_alloc_set(next_word(words).bytes);
    uint32_t milliseconds;
    if(args_read_duration(text, &milliseconds, NULL)) put_number("milliseconds", milliseconds);
}

static void answer_quoted(Words* words) {
    FuriString* text = furi_string_alloc_set(next_word(words).bytes);
    FuriString* word = furi_string_alloc();
    if(!args_read_probably_quoted_string_and_trim(text, word)) return;
    put_text("word", furi_string_get_cstr(word));
    put_text("rest", furi_string_get_cstr(text));
}

static void answer_name(Words* words) {
    const char* prefix = next_word(words).bytes;
    bool is_after = strcmp(next_name(words), "after") == 0;
    DateTime time = {0};
    time.year = next_number_between(words, 1970, 2105);
    time.month = next_number_between(words, 1, 12);
    time.day = next_number_between(words, 1, 31);
    time.hour = next_number_between(words, 0, 23);
    time.minute = next_number_between(words, 0, 59);
    time.second = next_number_between(words, 0, 59);
    char name[128];
    name_generator_make_detailed_datetime(name, sizeof(name), prefix, &time, is_after);
    put_text("name", name);
}

void answer_toolbox(Words* words) {
    static const struct {
        const char* name;
        void (*answer)(Words*);
    } requests[] = {
        {"sums", answer_sums},
        {"squeeze", answer_squeeze},
        {"stream", answer_stream},
        {"tar", answer_tar},
        {"untar", answer_untar},
        {"varint", answer_varint},
        {"unvarint", answer_unvarint},
        {"without", answer_without},
        {"color", answer_color},
        {"note", answer_note},
        {"duration", answer_duration},
        {"quoted", answer_quoted},
        {"name", answer_name},
    };
    const char* name = next_name(words);
    for(size_t i = 0; i < COUNT_OF(requests); i++) {
        if(strcmp(requests[i].name, name) == 0) {
            requests[i].answer(words);
            return;
        }
    }
    refuse("the toolbox has no %s", name);
}
