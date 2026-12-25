// SPDX-License-Identifier: GPL-3.0-only
// What the requests about the sub-GHz radio share. Its keys and its receiver are ready before any of them starts.
#pragma once

#include <flipper_format/flipper_format_i.h>
#include <subghz/receiver.h>
#include <subghz/transmitter.h>

#include "oracle.h"

/** The app writes this into the file before it sends, and takes it out before it saves (subghz_txrx_tx_start and
    subghz_save_protocol_to_file). A file without it is sent far fewer times. */
#define REPEAT_OF_THE_APP 200

extern SubGhzEnvironment* environment;

/** The radio's settings and place, as they go into a file. */
SubGhzRadioPreset* preset(void);
void put_file(const char* key, FlipperFormat* file);
/** One message that was heard, which came to its end with this pulse. */
void put_heard(SubGhzProtocolDecoderBase* decoder, size_t pulse);
SubGhzProtocolDecoderBase* decoder_of(const char* name);
/** The next word is a `.sub` file. Gives the name of its protocol too. */
FlipperFormat* next_file(Words* words, FuriString* protocol);
/** What a person reads after opening a file. The app does this before it sends, too, and that changes what is sent: it is
    how the library learns which button the remote has. */
void open_file(FlipperFormat* file, SubGhzProtocolDecoderBase* decoder);

void subghz_use(Words* words);
void subghz_play(Words* words);
void subghz_capture(Words* words);
void subghz_binraw(Words* words);
