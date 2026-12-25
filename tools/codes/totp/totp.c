// SPDX-License-Identifier: GPL-3.0-only

// Asks the codes and the encryption of Momentum's Authenticator, one question in each line, with all bytes in hex:
//
//   count ALGORITHM DIGITS COUNTER SECRET          the code of a counter
//   time ALGORITHM DIGITS SECONDS ZONE TIME SECRET the code at a time
//   base32 TEXT                                    the secret in a text
//   lock SCHEME SLOT PIN SALT SECRET               what the file keeps to know the PIN again, and the locked secret
//
// The secure keys are a stand-in: byte 0 of each one is the number of its slot, and byte N is N. Like the chip, it
// takes and gives numbers of 32 bits.

#include <errno.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "firmware.h"
#include "lib/base32/base32.h"
#include "services/crypto/crypto_v1.h"
#include "services/crypto/crypto_v2.h"
#include "services/crypto/crypto_v3.h"
#include "services/totp/totp.h"
#include "types/token_info.h"
#include "code.h"

const char* LOGGING_TAG = "totp";
const uint8_t device_id[8] = {0x80, 0xE1, 0x26, 0x00, 0x12, 0x34, 0x56, 0x78};

static uint8_t noise[16], start[16], key_slot;

void furi_hal_random_fill_buf(uint8_t* into, uint32_t count) {
    memcpy(into, noise, count);
}

bool furi_hal_crypto_enclave_load_key(uint8_t slot, const uint8_t* iv) {
    key_slot = slot;
    memcpy(start, iv, sizeof(start));
    return true;
}

bool furi_hal_crypto_enclave_unload_key(uint8_t slot) {
    return slot == key_slot;
}

static bool run(const char* way, const uint8_t* in, uint8_t* out, size_t count) {
    char command[512], *end = command;
    end += sprintf(end, "openssl enc -aes-256-cbc -nopad -in in.bin -out out.bin %s -K %02x", way, key_slot);
    for(int at = 1; at < 32; at++) end += sprintf(end, "%02x", at);
    end += sprintf(end, " -iv ");
    for(int at = 0; at < 16; at++) end += sprintf(end, "%02x", start[at ^ 3]);
    FILE* plain = fopen("in.bin", "wb");
    for(size_t at = 0; at < count; at++) fputc(in[at ^ 3], plain);
    fclose(plain);
    if(system(command) != 0) return false;
    FILE* done = fopen("out.bin", "rb");
    for(size_t at = 0; at < count; at++) out[at ^ 3] = fgetc(done);
    fclose(done);
    return true;
}

bool furi_hal_crypto_encrypt(const uint8_t* in, uint8_t* out, size_t count) {
    return run("-e", in, out, count);
}

bool furi_hal_crypto_decrypt(const uint8_t* in, uint8_t* out, size_t count) {
    return run("-d", in, out, count);
}

static size_t bytes(const char* text, uint8_t* into) {
    size_t count = 0;
    if(strcmp(text, "-") == 0) return 0;
    for(; text[2 * count]; count++) sscanf(text + 2 * count, "%2hhx", into + count);
    return count;
}

static void print(const uint8_t* bytes, size_t count) {
    if(count == 0) printf("-");
    for(size_t at = 0; at < count; at++) printf("%s%02X", at ? " " : "", bytes[at]);
}

static void lock(int scheme, const uint8_t* pin, uint8_t pin_length, const uint8_t* secret, size_t length) {
    CryptoSettings settings = {.crypto_key_slot = key_slot, .crypto_version = scheme};
    size_t count = 0;
    uint8_t* locked = NULL;
    if(scheme == 1) {
        totp_crypto_seed_iv_v1(&settings, pin, pin_length);
        locked = totp_crypto_encrypt_v1(secret, length, &settings, &count);
        if(!totp_crypto_verify_key_v1(&settings)) abort();
    } else if(scheme == 2) {
        totp_crypto_seed_iv_v2(&settings, pin, pin_length);
        locked = totp_crypto_encrypt_v2(secret, length, &settings, &count);
        if(!totp_crypto_verify_key_v2(&settings)) abort();
    } else {
        totp_crypto_seed_iv_v3(&settings, pin, pin_length);
        locked = totp_crypto_encrypt_v3(secret, length, &settings, &count);
        if(!totp_crypto_verify_key_v3(&settings)) abort();
    }
    print(settings.crypto_verify_data, settings.crypto_verify_data_length);
    printf("|");
    print(locked, count);
    printf("\n");
}

int main() {
    char line[2048], what[16];
    while(fgets(line, sizeof(line), stdin)) {
        line[strcspn(line, "\n")] = 0;
        int used = 0;
        sscanf(line, "%15s %n", what, &used);
        char* rest = line + used;
        static char text[1024], more[64], salt[64];
        uint8_t secret[512];
        int algorithm, digits, seconds, scheme, slot;
        unsigned long long counter;
        float zone;
        char code[16];
        if(strcmp(what, "count") == 0) {
            sscanf(rest, "%d %d %llu %s", &algorithm, &digits, &counter, text);
            size_t length = bytes(text, secret);
            int_token_to_str(
                hotp_at(get_totp_algo_impl(algorithm), secret, length, counter), code, digits, algorithm);
            puts(code);
        } else if(strcmp(what, "time") == 0) {
            sscanf(rest, "%d %d %d %f %llu %s", &algorithm, &digits, &seconds, &zone, &counter, text);
            size_t length = bytes(text, secret);
            int_token_to_str(
                totp_at(get_totp_algo_impl(algorithm), secret, length, counter, zone, seconds),
                code,
                digits,
                algorithm);
            puts(code);
        } else if(strcmp(what, "base32") == 0) {
            print(secret, base32_decode((const uint8_t*)rest, secret, strlen(rest) * 0.625f));
            puts("");
        } else {
            uint8_t pin[16];
            sscanf(rest, "%d %d %s %s %s", &scheme, &slot, more, salt, text);
            key_slot = slot;
            bytes(salt, noise);
            uint8_t pin_length = bytes(more, pin);
            lock(scheme, pin, pin_length, secret, bytes(text, secret));
        }
    }
}
