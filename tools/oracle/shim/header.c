// SPDX-License-Identifier: GPL-3.0-only
#include "header.h"

#include <furi.h>
#include <furi_hal_power.h>
#include <furi_hal_serial.h>
#include <furi_hal_serial_control.h>
#include <power/power_service/power.h>
#include <rpc/rpc.h>

#include "../src/oracle.h"
#include "worker.h"

struct FuriHalSerialHandle {
    FuriHalSerialAsyncRxCallback callback;
    void* context;
    bool reports_errors;
    /** The one byte that came and was not read. */
    bool has_byte;
    uint8_t byte;
};

struct RpcSession {
    RpcSendBytesCallback send;
    void* context;
};

SessionManners session_manners = {.takes = SIZE_MAX};

static FuriHalSerialHandle port;
static RpcSession* session;

static void open_did(const char* what) {
    open_list(NULL);
    put_number(NULL, worker_now());
    put_text(NULL, what);
}

void header_did(const char* what) {
    open_did(what);
    close_list();
}

static void did_bytes(const char* what, const uint8_t* bytes, size_t size) {
    open_did(what);
    put_hex(NULL, bytes, size);
    close_list();
}

static void did_number(const char* what, uint32_t number) {
    open_did(what);
    put_number(NULL, number);
    close_list();
}

void header_hear(void* nothing, uint32_t byte) {
    UNUSED(nothing);
    if(!port.callback) return;
    port.byte = byte;
    port.has_byte = true;
    port.callback(&port, FuriHalSerialRxEventData, port.context);
}

void header_noise(void* nothing, uint32_t value) {
    UNUSED(nothing);
    UNUSED(value);
    if(port.callback && port.reports_errors) port.callback(&port, FuriHalSerialRxEventNoiseError, port.context);
}

FuriHalSerialHandle* furi_hal_serial_control_acquire(FuriHalSerialId id) {
    UNUSED(id);
    return &port;
}

void furi_hal_serial_control_release(FuriHalSerialHandle* handle) {
    UNUSED(handle);
}

void furi_hal_serial_init(FuriHalSerialHandle* handle, uint32_t baud) {
    UNUSED(handle);
    did_number("speed", baud);
}

void furi_hal_serial_deinit(FuriHalSerialHandle* handle) {
    UNUSED(handle);
}

// furi_hal_serial.c has the same limits.
bool furi_hal_serial_is_baud_rate_supported(FuriHalSerialHandle* handle, uint32_t baud) {
    UNUSED(handle);
    return baud >= 9600 && baud <= 4000000;
}

void furi_hal_serial_set_br(FuriHalSerialHandle* handle, uint32_t baud) {
    UNUSED(handle);
    did_number("speed", baud);
}

void furi_hal_serial_async_rx_start(
    FuriHalSerialHandle* handle,
    FuriHalSerialAsyncRxCallback callback,
    void* context,
    bool report_errors) {
    *handle = (FuriHalSerialHandle){.callback = callback, .context = context, .reports_errors = report_errors};
}

void furi_hal_serial_async_rx_stop(FuriHalSerialHandle* handle) {
    handle->callback = NULL;
}

bool furi_hal_serial_async_rx_available(FuriHalSerialHandle* handle) {
    return handle->has_byte;
}

uint8_t furi_hal_serial_async_rx(FuriHalSerialHandle* handle) {
    handle->has_byte = false;
    return handle->byte;
}

void furi_hal_serial_tx(FuriHalSerialHandle* handle, const uint8_t* bytes, size_t size) {
    UNUSED(handle);
    did_bytes("out", bytes, size);
}

void furi_hal_serial_tx_wait_complete(FuriHalSerialHandle* handle) {
    UNUSED(handle);
}

void furi_hal_power_insomnia_enter(void) {
}

void furi_hal_power_insomnia_exit(void) {
}

void power_enable_otg(Power* power, bool enable) {
    UNUSED(power);
    header_did(enable ? "5 V on" : "5 V off");
}

RpcSession* rpc_session_open(Rpc* rpc, RpcOwner owner) {
    UNUSED(rpc);
    UNUSED(owner);
    if(session_manners.refuses) return NULL;
    header_did("open");
    session = calloc(1, sizeof(RpcSession));
    return session;
}

void rpc_session_close(RpcSession* closed) {
    header_did("close");
    worker_end_aside();
    free(closed);
    session = NULL;
}

void rpc_session_set_context(RpcSession* of, void* context) {
    of->context = context;
}

void rpc_session_set_send_bytes_callback(RpcSession* of, RpcSendBytesCallback callback) {
    of->send = callback;
}

size_t rpc_session_feed(RpcSession* fed, const uint8_t* bytes, size_t size, uint32_t timeout) {
    UNUSED(fed);
    size_t taken = MIN(size, session_manners.takes);
    session_manners.takes -= taken;
    did_bytes("heard", bytes, taken);
    if(taken < size) furi_delay_ms(timeout);
    return taken;
}

static void say(void* context, uint32_t value) {
    UNUSED(value);
    Message* message = context;
    if(session) session->send(session->context, message->bytes, message->size);
}

void header_say(void* message, uint32_t value) {
    if(session) worker_aside(say, message, value);
}
