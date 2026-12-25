// SPDX-License-Identifier: GPL-3.0-only

// Asks the ciphers, hashes and encodings of Momentum's FlipCrypt. Each line is a method, "to" or "from", its key or its
// one or two numbers, and the text, with a tab between them. The answer is what the app shows, in hex, because a text
// that was decoded may have anything in it.
//
// What the app does around each of them, in main.c, is done here in the same way.

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "ciphers/aes.h"
#include "ciphers/affine.h"
#include "ciphers/atbash.h"
#include "ciphers/baconian.h"
#include "ciphers/beaufort.h"
#include "ciphers/caesar.h"
#include "ciphers/playfair.h"
#include "ciphers/polybius.h"
#include "ciphers/porta.h"
#include "ciphers/railfence.h"
#include "ciphers/rc4.h"
#include "ciphers/rot13.h"
#include "ciphers/scytale.h"
#include "ciphers/vigenere.h"
#include "encoders/base32.h"
#include "encoders/base58.h"
#include "encoders/base64.h"
#include "hashes/blake2.h"
#include "hashes/fnv.h"
#include "hashes/md2.h"
#include "hashes/md5.h"
#include "hashes/murmur3.h"
#include "hashes/sha1.h"
#include "hashes/sha2.h"
#include "hashes/siphash.h"
#include "hashes/xxhash.h"

static char out[4096];

static char* small_hex(const uint8_t* bytes, size_t count) {
    for (size_t i = 0; i < count; i++) {
        snprintf(&out[i * 2], 3, "%02x", bytes[i]);
    }
    return out;
}

static char* hash(const char* method, const char* key, const char* text) {
    size_t length = strlen(text);
    const uint8_t* bytes = (const uint8_t*)text;
    uint8_t sum[64];
    if (!strcmp(method, "blake2s")) {
        Blake2sContext context;
        blake2s_init(&context);
        blake2s_update(&context, bytes, length);
        blake2s_finalize(&context, sum);
        blake2s_to_hex(sum, out);
        return out;
    }
    if (!strcmp(method, "fnv-1a")) {
        snprintf(out, sizeof out, "0x%08lx", (unsigned long)fnv_32a_str((char*)text, FNV1_32A_INIT));
        return out;
    }
    if (!strcmp(method, "md2")) {
        MD2_CTX context;
        md2_init(&context);
        md2_update(&context, bytes, length);
        md2_final(&context, sum);
        return small_hex(sum, 16);
    }
    if (!strcmp(method, "md5")) {
        MD5Context context;
        md5_init(&context);
        md5_update(&context, bytes, length);
        md5_finalize(&context, sum);
        md5_to_hex(sum, out);
        return out;
    }
    if (!strcmp(method, "murmurhash3")) {
        return MurmurHash3_x86_32(text, length, 0);
    }
    if (!strcmp(method, "siphash")) {
        siphash(text, length, key, sum, 8);
        return small_hex(sum, 8);
    }
    if (!strcmp(method, "sha-1")) {
        Sha1Context context;
        sha1_init(&context);
        sha1_update(&context, bytes, length);
        sha1_finalize(&context, sum);
        sha1_to_hex(sum, out);
        return out;
    }
    if (!strcmp(method, "sha-224")) {
        sha224(bytes, length, sum);
        return small_hex(sum, 28);
    }
    if (!strcmp(method, "sha-256")) {
        sha256(bytes, length, sum);
        return small_hex(sum, 32);
    }
    if (!strcmp(method, "sha-384")) {
        sha384(bytes, length, sum);
        return small_hex(sum, 48);
    }
    if (!strcmp(method, "sha-512")) {
        sha512(bytes, length, sum);
        return small_hex(sum, 64);
    }
    if (!strcmp(method, "xxhash64")) {
        snprintf(out, sizeof out, "%016llX", (unsigned long long)XXH64(text, length, 0));
        return out;
    }
    return NULL;
}

static char* with_bytes(const char* method, bool to, char* key, char* text, size_t* count) {
    size_t length = strlen(text);
    bool is_aes = !strcmp(method, "aes-128");
    if (is_aes) {
        struct AES_ctx context;
        uint8_t start[16] = {0};
        AES_init_ctx_iv(&context, (uint8_t*)key, start);
        static uint8_t bytes[2048];
        if (to) {
            memcpy(bytes, text, length);
            AES_CTR_xcrypt_buffer(&context, bytes, length);
            aes_bytes_to_hex(bytes, length, out);
            *count = strlen(out);
            return out;
        }
        aes_hex_to_bytes(text, bytes, length);
        AES_CTR_xcrypt_buffer(&context, bytes, length / 2);
        *count = length / 2;
        return (char*)bytes;
    }
    if (!strcmp(method, "rc4")) {
        if (to) {
            char* shown = rc4_to_hex((char*)rc4_encrypt_and_decrypt(key, (uint8_t*)text, length), length);
            *count = strlen(shown);
            return shown;
        }
        uint8_t* bytes = rc4_hex_to_bytes(text, count);
        return (char*)rc4_encrypt_and_decrypt(key, bytes, *count);
    }
    char* shown = NULL;
    if (!strcmp(method, "base32")) {
        if (!to) {
            return (char*)base32_decode(text, count);
        }
        shown = base32_encode((uint8_t*)text, length);
    } else if (!strcmp(method, "base58")) {
        shown = to ? base58_encode(text) : base58_decode(text);
    } else if (!strcmp(method, "base64")) {
        if (!to) {
            return (char*)base64_decode(text, count);
        }
        shown = base64_encode((uint8_t*)text, length);
    }
    *count = shown ? strlen(shown) : 0;
    return shown;
}

static char* cipher(const char* method, bool to, char* key, char* text) {
    int one = 0, two = 0;
    sscanf(key, "%d %d", &one, &two);
    if (!strcmp(method, "affine")) {
        return (to ? encode_affine : decode_affine)(text, one, two);
    }
    if (!strcmp(method, "atbash")) {
        return atbash_encrypt_or_decrypt(text);
    }
    if (!strcmp(method, "baconian")) {
        return (to ? baconian_encrypt : baconian_decrypt)(text);
    }
    if (!strcmp(method, "beaufort")) {
        return beaufort_cipher_encrypt_and_decrypt(text, key);
    }
    if (!strcmp(method, "caesar")) {
        return (to ? encode_caesar : decode_caesar)(text, one);
    }
    if (!strcmp(method, "playfair")) {
        return (to ? playfair_encrypt : playfair_decrypt)(text, playfair_make_table(key));
    }
    if (!strcmp(method, "polybius")) {
        return (to ? encrypt_polybius : decrypt_polybius)(text);
    }
    if (!strcmp(method, "porta")) {
        return porta_encrypt_and_decrypt(text, key);
    }
    if (!strcmp(method, "rail-fence")) {
        return (to ? rail_fence_encrypt : rail_fence_decrypt)(text, one);
    }
    if (!strcmp(method, "rot13")) {
        return (to ? encrypt_rot13 : decrypt_rot13)(text);
    }
    if (!strcmp(method, "scytale")) {
        return (to ? scytale_encrypt : scytale_decrypt)(text, one);
    }
    if (!strcmp(method, "vigenere")) {
        return (to ? vigenere_encrypt : vigenere_decrypt)(text, key);
    }
    return NULL;
}

int main(void) {
    static char line[8192];
    while (fgets(line, sizeof line, stdin)) {
        line[strcspn(line, "\n")] = 0;
        char* rest = line;
        char* method = strsep(&rest, "\t");
        char* way = strsep(&rest, "\t");
        char* key = strsep(&rest, "\t");
        if (!rest) {
            return 1;
        }
        bool to = !strcmp(way, "to");
        size_t count = 0;
        char* shown = with_bytes(method, to, key, rest, &count);
        if (!shown) {
            shown = cipher(method, to, key, rest);
            shown = shown ? shown : hash(method, key, rest);
            if (!shown) {
                return 1;
            }
            count = strlen(shown);
        }
        for (size_t i = 0; i < count; i++) {
            printf("%02x", (uint8_t)shown[i]);
        }
        printf("\n");
    }
}
