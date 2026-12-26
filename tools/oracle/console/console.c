// SPDX-License-Identifier: GPL-3.0-only
// The command line of a Flipper at the end of a cable, with the messages behind `start_rpc_session`.
#include <cli/cli_main_commands.h>
#include <cli/cli_main_shell.h>
#include <flipper_application/flipper_application.h>
#include <furi.h>
#include <momentum/momentum.h>
#include <rpc/rpc_i.h>
#include <toolbox/cli/shell/cli_shell.h>

#include "device.h"
#include "host.h"

#define COMMANDS(each)                                                                                             \
    each(clear) each(date) each(input) each(led) each(power) each(src) each(sysctl) each(top) each(uptime)         \
    each(vibro) each(gpio) each(i2c) each(buzzer) each(crypto) each(loader) each(bt) each(onewire) each(ikey)      \
    each(rfid) each(ir) each(subghz) each(nfc)

#define DECLARE(name) const FlipperAppPluginDescriptor* cli_##name##_ep(void);
COMMANDS(DECLARE)

void cli_on_system_start(void);
void storage_on_system_start(void);
void rpc_on_system_start(void* p);
void updater_on_system_start(void);

// On a Flipper these come from files on the card. Here they are in the program, and all else about them is the same.
static void add_command(const FlipperAppPluginDescriptor* plugin) {
    const CliCommandDescriptor* command = plugin->entry_point;
    cli_registry_add_command_ex(
        furi_record_open(RECORD_CLI),
        command->name,
        command->flags,
        command->execute_callback,
        NULL,
        command->stack_depth);
}

// `console CARD WORDS...` puts the card in, sends each word when nothing more comes back, and at the end pulls the cable
// out. `said` has what comes after each word, and first what comes by itself.
void answer_console(Words* words) {
    furi_log_init();
    device_start(next_word(words));
    cli_on_system_start();
    storage_on_system_start();
    rpc_on_system_start(NULL);
    updater_on_system_start();
#define ADD(name) add_command(cli_##name##_ep());
    COMMANDS(ADD)

    CliShell* shell =
        cli_shell_alloc(cli_main_motd, NULL, host_pipe(), furi_record_open(RECORD_CLI), NULL);
    cli_shell_start(shell);
    open_list("said");
    host_talk(words);
    close_list();
    device_put_did();
}

// What other areas answer.

const ElfApiInterface* const firmware_api_interface = NULL;
MomentumSettings momentum_settings;

#define NO_MESSAGES(name)                 \
    void* name##_alloc(RpcSession* s) {   \
        UNUSED(s);                        \
        return NULL;                      \
    }                                     \
    void name##_free(void* context) {     \
        UNUSED(context);                  \
    }

NO_MESSAGES(rpc_system_app)
NO_MESSAGES(rpc_system_gui)
NO_MESSAGES(rpc_system_gpio)
NO_MESSAGES(rpc_desktop)
