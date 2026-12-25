// SPDX-License-Identifier: GPL-3.0-only

// Asks Momentum's FlipBIP. Each line is a question, and its answers are fields as crates/golden reads them, up to an
// empty line. What a question takes is over the function that answers it, with bytes in hexadecimal and "-" for none.
//
// flipbip.py cuts the two functions out of the app that work out a wallet, and gives them as wallet_rules.c.

#include <ctype.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <bip32.h>
#include <bip39.h>
#include <curves.h>
#include <ecdsa.h>
#include <memzero.h>
#include <sha3.h>

#include "flipbip_coins.h"
#include "helpers/flipbip_file.h"
#include "helpers/flipbip_string.h"
#include "storage/storage.h"

// The card: a few files in memory.
static File files[16];

static File* file_at(const char* path) {
    for(File* file = files; file < files + 16; file++) {
        if(file->path[0] == 0) strcpy(file->path, path);
        if(strcmp(file->path, path) == 0) return file;
    }
    exit(1);
}
File* storage_file_alloc(Storage* storage) {
    return calloc(1, sizeof(File));
}
void storage_file_free(File* file) {
    free(file);
}
bool storage_file_open(File* file, const char* path, int access, int mode) {
    File* there = file_at(path);
    if(access == FSAM_READ && !there->is_there) return false;
    if(access == FSAM_WRITE) {
        // FSOM_OPEN_ALWAYS keeps what is past the end of what is written.
        there->is_there = true;
    }
    file->there = there;
    file->at = 0;
    return true;
}
bool storage_file_close(File* file) {
    return true;
}
size_t storage_file_read(File* file, void* into, size_t count) {
    size_t left = file->there->size - file->at;
    if(count > left) count = left;
    memcpy(into, file->there->bytes + file->at, count);
    file->at += count;
    return count;
}
size_t storage_file_write(File* file, const void* from, size_t count) {
    memcpy(file->there->bytes + file->at, from, count);
    file->at += count;
    if(file->at > file->there->size) file->there->size = file->at;
    return count;
}
bool storage_file_eof(File* file) {
    return file->at >= file->there->size;
}
bool storage_file_exists(Storage* storage, const char* path) {
    return file_at(path)->is_there;
}
int storage_common_stat(Storage* storage, const char* path, FileInfo* info) {
    return file_at(path)->is_there ? FSE_OK : FSE_NOT_EXIST;
}
bool storage_simply_remove(Storage* storage, const char* path) {
    File* there = file_at(path);
    there->is_there = false;
    there->size = 0;
    return true;
}
bool storage_simply_mkdir(Storage* storage, const char* path) {
    return true;
}

// The random numbers are those of the question.
static uint8_t given_random[128];
void furi_hal_random_fill_buf(uint8_t* into, uint32_t count) {
    if(count > sizeof(given_random)) exit(1);
    memcpy(into, given_random, count);
}
/// The curve hides its steps with these, and comes to the same end with any.
uint32_t furi_hal_random_get(void) {
    return 1234567;
}

#define FOLDER "/ext/apps_data/flipbip/"

static void show(const char* key, const uint8_t* bytes, size_t count) {
    printf("%s: ", key);
    for(size_t at = 0; at < count; at++)
        printf("%02x", bytes[at]);
    printf("\n");
}

/// As crates/golden quotes it.
static void show_file(const char* key, const char* path) {
    const File* file = file_at(path);
    printf("%s: \"", key);
    for(size_t at = 0; at < file->size; at++) {
        uint8_t letter = file->bytes[at];
        if(letter == '\n')
            printf("\\n");
        else
            printf(letter >= ' ' && letter <= '~' ? "%c" : "\\x%02X", letter);
    }
    printf("\"\n");
}

static size_t bytes_of(const char* text, uint8_t* into) {
    if(strcmp(text, "-") == 0) return 0;
    flipbip_xtob(text, into, strlen(text) / 2);
    return strlen(text) / 2;
}

#include "wallet_rules.c"

// wallet COIN PASSPHRASE PHRASE: all that the app works out for a phrase, after it saved and read it.
static void ask_wallet(int coin, const char* passphrase, const char* phrase) {
    memset(files, 0, sizeof(files));
    if(!mnemonic_check(phrase) || !flipbip_save_file_secure(phrase)) exit(1);
    FlipBipScene1Model model = {0};
    s_addr_node = malloc(sizeof(HDNode));
    if(flipbip_scene_1_model_init(&model, 256, coin, false, passphrase) != FlipBipStatusSuccess) exit(1);
    show("seed", model.seed, 64);
    printf("root private: %s\n", model.xprv_root);
    printf("account private: %s\naccount public: %s\n", model.xprv_account, model.xpub_account);
    printf("branch private: %s\nbranch public: %s\n", model.xprv_extended, model.xpub_extended);
    for(int at = 0; at < NUM_ADDRS; at++) {
        printf("address: %s\n", model.recv_addresses[at]);
        char path[64];
        sprintf(path, FOLDER "%s%02x.qrcode", COIN_TEXT_ARRAY[coin][COIN_TEXT_LABEL], at);
        show_file("code", path);
    }
}

// save RANDOM PHRASE: the two files of a phrase, when these are the random bytes.
static void ask_save(const char* random, const char* phrase) {
    memset(files, 0, sizeof(files));
    if(bytes_of(random, given_random) != sizeof(given_random)) exit(1);
    if(!flipbip_save_file_secure(phrase)) exit(1);
    show_file("key", FOLDER ".flipbip.key");
    show_file("data", FOLDER ".flipbip.dat");
}

// load KEY DATA: what the app reads from two files.
static void ask_load(const char* key, const char* data) {
    memset(files, 0, sizeof(files));
    File* file = file_at(FOLDER ".flipbip.key");
    file->is_there = true;
    file->size = bytes_of(key, file->bytes);
    file = file_at(FOLDER ".flipbip.dat");
    file->is_there = true;
    file->size = bytes_of(data, file->bytes);
    char phrase[1024] = {0};
    bool is_read = flipbip_load_file_secure(phrase) && mnemonic_check(phrase);
    printf("phrase: %s\n", is_read ? phrase : "refused");
}

// path SEED INDEX...: BIP32 from a seed on, with the keys as the coins that use its first versions write them.
static void ask_path(char* seed, char* rest) {
    uint8_t bytes[64];
    HDNode node;
    uint32_t from = 0;
    if(!hdnode_from_seed(bytes, bytes_of(seed, bytes), SECP256K1_NAME, &node)) exit(1);
    for(char* index = strtok(rest, " "); index; index = strtok(NULL, " ")) {
        from = hdnode_fingerprint(&node);
        if(!hdnode_private_ckd(&node, strtoul(index, NULL, 10))) exit(1);
    }
    char text[129] = {0};
    hdnode_fill_public_key(&node);
    hdnode_serialize_private(&node, from, 0x0488ade4, text, 128);
    printf("private: %s\n", text);
    hdnode_serialize_public(&node, from, 0x0488b21e, text, 128);
    printf("public: %s\n", text);
}

int main(void) {
    static char line[4096];
    while(fgets(line, sizeof(line), stdin)) {
        line[strcspn(line, "\n")] = 0;
        char* what = strtok(line, " ");
        if(strcmp(what, "wallet") == 0) {
            int coin = atoi(strtok(NULL, " "));
            uint8_t passphrase[512] = {0};
            bytes_of(strtok(NULL, " "), passphrase);
            ask_wallet(coin, (const char*)passphrase, strtok(NULL, ""));
        } else if(strcmp(what, "words") == 0) {
            // words ENTROPY: the phrase that is made of it.
            uint8_t entropy[32];
            size_t count = bytes_of(strtok(NULL, " "), entropy);
            printf("phrase: %s\n", mnemonic_from_data(entropy, count));
        } else if(strcmp(what, "check") == 0) {
            // check PHRASE: whether the app takes it.
            uint8_t phrase[1024] = {0};
            bytes_of(strtok(NULL, " "), phrase);
            printf("is taken: %s\n", mnemonic_check((const char*)phrase) ? "yes" : "no");
        } else if(strcmp(what, "save") == 0) {
            const char* random = strtok(NULL, " ");
            ask_save(random, strtok(NULL, ""));
        } else if(strcmp(what, "load") == 0) {
            const char* key = strtok(NULL, " ");
            ask_load(key, strtok(NULL, " "));
        } else if(strcmp(what, "path") == 0) {
            char* seed = strtok(NULL, " ");
            char* rest = strtok(NULL, "");
            ask_path(seed, rest ? rest : line + strlen(line));
        } else {
            return 1;
        }
        printf("\n");
        fflush(stdout);
    }
    return 0;
}
