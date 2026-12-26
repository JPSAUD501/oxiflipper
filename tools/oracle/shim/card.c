// SPDX-License-Identifier: GPL-3.0-only
// Momentum's storage service, over files that live in memory.
#include <furi.h>
#include <inttypes.h>
#include <storage/storage.h>

#include "../src/oracle.h"

#define FILES_CAPACITY 320

typedef struct {
    char* path;
    uint8_t* bytes;
    size_t size;
    size_t room;
} Entry;

struct File {
    Entry* entry;
    size_t position;
    bool can_write;
    FS_Error error;
};

static Entry entries[FILES_CAPACITY];

static Entry* find(const char* path) {
    for(size_t i = 0; i < FILES_CAPACITY; i++) {
        if(entries[i].path && strcmp(entries[i].path, path) == 0) return &entries[i];
    }
    return NULL;
}

static Entry* create(const char* path) {
    for(size_t i = 0; i < FILES_CAPACITY; i++) {
        if(!entries[i].path) {
            entries[i] = (Entry){.path = strdup(path)};
            return &entries[i];
        }
    }
    refuse("the card of the oracle is full");
}

static void set_size(Entry* entry, size_t size) {
    if(size > entry->room) {
        entry->room = size * 2;
        entry->bytes = realloc(entry->bytes, entry->room);
    }
    if(size > entry->size) memset(entry->bytes + entry->size, 0, size - entry->size);
    entry->size = size;
}

void card_put(const char* path, const void* bytes, size_t size) {
    Entry* entry = find(path);
    if(!entry) entry = create(path);
    set_size(entry, size);
    memcpy(entry->bytes, bytes, size);
}

const uint8_t* card_get(const char* path, size_t* size) {
    const Entry* entry = find(path);
    if(!entry) return NULL;
    *size = entry->size;
    // An empty file is there too.
    return entry->bytes ? entry->bytes : (const uint8_t*)"";
}

File* storage_file_alloc(Storage* storage) {
    UNUSED(storage);
    return calloc(1, sizeof(File));
}

void storage_file_free(File* file) {
    free(file);
}

bool storage_file_open(
    File* file,
    const char* path,
    FS_AccessMode access_mode,
    FS_OpenMode open_mode) {
    Entry* entry = find(path);
    if(!entry && open_mode == FSOM_OPEN_EXISTING) {
        file->error = FSE_NOT_EXIST;
        return false;
    }
    if(entry && open_mode == FSOM_CREATE_NEW) {
        file->error = FSE_EXIST;
        return false;
    }
    if(!entry) entry = create(path);
    if(open_mode == FSOM_CREATE_ALWAYS) set_size(entry, 0);

    *file = (File){
        .entry = entry,
        .position = open_mode == FSOM_OPEN_APPEND ? entry->size : 0,
        .can_write = access_mode & FSAM_WRITE,
        .error = FSE_OK,
    };
    return true;
}

bool storage_file_close(File* file) {
    bool was_open = file->entry;
    file->entry = NULL;
    file->error = was_open ? FSE_OK : FSE_INVALID_PARAMETER;
    return was_open;
}

bool storage_file_is_open(File* file) {
    return file->entry;
}

size_t storage_file_read(File* file, void* bytes, size_t size) {
    if(!file->entry) return 0;
    size_t count = MIN(size, file->entry->size - file->position);
    if(count) memcpy(bytes, file->entry->bytes + file->position, count);
    file->position += count;
    return count;
}

size_t storage_file_write(File* file, const void* bytes, size_t size) {
    if(!file->entry || !file->can_write) {
        file->error = FSE_DENIED;
        return 0;
    }
    size_t end = file->position + size;
    if(end > file->entry->size) set_size(file->entry, end);
    if(size) memcpy(file->entry->bytes + file->position, bytes, size);
    file->position = end;
    return size;
}

bool storage_file_seek(File* file, uint32_t offset, bool from_start) {
    if(!file->entry) return false;
    size_t position = from_start ? offset : file->position + offset;
    // As FatFs does: a file that can be written grows, and one that cannot stops at its end.
    if(position > file->entry->size) {
        if(file->can_write) {
            set_size(file->entry, position);
        } else {
            position = file->entry->size;
        }
    }
    file->position = position;
    return true;
}

uint64_t storage_file_tell(File* file) {
    return file->position;
}

bool storage_file_truncate(File* file) {
    if(!file->entry || !file->can_write) return false;
    set_size(file->entry, file->position);
    return true;
}

uint64_t storage_file_size(File* file) {
    return file->entry ? file->entry->size : 0;
}

bool storage_file_sync(File* file) {
    return file->entry;
}

bool storage_file_eof(File* file) {
    return !file->entry || file->position >= file->entry->size;
}

FS_Error storage_file_get_error(File* file) {
    return file->error;
}

const char* storage_file_get_error_desc(File* file) {
    return file->error == FSE_OK ? "OK" : "error";
}

bool storage_file_exists(Storage* storage, const char* path) {
    UNUSED(storage);
    return find(path);
}

int card_state = FSE_OK;

FS_Error storage_sd_status(Storage* storage) {
    UNUSED(storage);
    return card_state;
}

// A folder is there when something is in it.
FS_Error storage_common_stat(Storage* storage, const char* path, FileInfo* info) {
    UNUSED(storage);
    const Entry* entry = find(path);
    bool is_folder = false;
    for(size_t i = 0; i < FILES_CAPACITY && !entry && !is_folder; i++) {
        size_t size = strlen(path);
        is_folder = entries[i].path && strncmp(entries[i].path, path, size) == 0 && entries[i].path[size] == '/';
    }
    if(!entry && !is_folder) return FSE_NOT_EXIST;
    if(info) *info = (FileInfo){.flags = is_folder ? FSF_DIRECTORY : 0, .size = entry ? entry->size : 0};
    return FSE_OK;
}

bool storage_common_exists(Storage* storage, const char* path) {
    return storage_file_exists(storage, path);
}

FS_Error storage_common_remove(Storage* storage, const char* path) {
    UNUSED(storage);
    Entry* entry = find(path);
    if(!entry) return FSE_NOT_EXIST;
    free(entry->path);
    free(entry->bytes);
    *entry = (Entry){0};
    return FSE_OK;
}

bool storage_simply_remove(Storage* storage, const char* path) {
    FS_Error error = storage_common_remove(storage, path);
    return error == FSE_OK || error == FSE_NOT_EXIST;
}

bool file_info_is_dir(const FileInfo* info) {
    return info->flags & FSF_DIRECTORY;
}

bool storage_dir_open(File* file, const char* path) {
    UNUSED(file);
    refuse("the card of the oracle has no list of %s", path);
}

bool storage_dir_read(File* file, FileInfo* info, char* name, uint16_t size) {
    UNUSED(file);
    UNUSED(info);
    UNUSED(name);
    UNUSED(size);
    refuse("no folder is open");
}

bool storage_simply_mkdir(Storage* storage, const char* path) {
    UNUSED(storage);
    UNUSED(path);
    return true;
}

void storage_get_next_filename(
    Storage* storage,
    const char* folder,
    const char* name,
    const char* extension,
    FuriString* free_name,
    uint8_t longest) {
    UNUSED(storage);
    UNUSED(longest);
    char path[512];
    furi_string_set(free_name, name);
    for(uint32_t i = 1;; i++) {
        snprintf(path, sizeof(path), "%s/%s%s", folder, furi_string_get_cstr(free_name), extension);
        if(!find(path)) return;
        furi_string_printf(free_name, "%s%" PRIu32, name, i);
    }
}
