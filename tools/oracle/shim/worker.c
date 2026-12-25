// SPDX-License-Identifier: GPL-3.0-only
#include "worker.h"

#include <furi.h>

#include "../src/oracle.h"
#include "wire.h"

#define PLANS_CAPACITY 64

typedef struct {
    uint32_t at;
    Event event;
    void* context;
    uint32_t value;
} Plan;

struct FuriThread {
    FuriThreadCallback callback;
    void* context;
    uint32_t flags;
};

static Plan plans[PLANS_CAPACITY];
static size_t plans_count;
static size_t plans_done;
static uint32_t now;
static uint32_t flags_at_the_end;
static FuriThread* thread;

uint32_t worker_now(void) {
    return now;
}

void worker_plan(uint32_t at, Event event, void* context, uint32_t value) {
    if(plans_count == PLANS_CAPACITY) refuse("more than %d events", PLANS_CAPACITY);
    if(plans_count && at < plans[plans_count - 1].at) refuse("the events are not in order");
    plans[plans_count++] = (Plan){at, event, context, value};
}

void worker_run(uint32_t last_flags) {
    flags_at_the_end = last_flags;
    thread->callback(thread->context);
}

static bool next_event(uint32_t until) {
    if(plans_done == plans_count || plans[plans_done].at > until) return false;
    const Plan* plan = &plans[plans_done++];
    now = MAX(now, plan->at);
    plan->event(plan->context, plan->value);
    return true;
}

uint32_t furi_get_tick(void) {
    // Zero is how the worker writes "do not count this time".
    return now + 1;
}

void furi_delay_ms(uint32_t milliseconds) {
    uint32_t end = now + milliseconds;
    while(next_event(end)) {
    }
    now = end;
    wire_wait_ticks(milliseconds * 1000 * WIRE_TICKS_IN_A_MICROSECOND);
}

// Nothing here writes to one, so whoever waits for it waits to the end.
FuriStreamBuffer* furi_stream_buffer_alloc(size_t size, size_t trigger_level) {
    UNUSED(size);
    UNUSED(trigger_level);
    return calloc(1, 1);
}

void furi_stream_buffer_free(FuriStreamBuffer* stream_buffer) {
    free(stream_buffer);
}

size_t furi_stream_buffer_receive(
    FuriStreamBuffer* stream_buffer,
    void* data,
    size_t length,
    uint32_t timeout) {
    UNUSED(stream_buffer);
    UNUSED(data);
    UNUSED(length);
    furi_delay_ms(timeout);
    return 0;
}

// Only one thing runs at a time.
__FuriCriticalInfo __furi_critical_enter(void) {
    return (__FuriCriticalInfo){0};
}

void __furi_critical_exit(__FuriCriticalInfo info) {
    UNUSED(info);
}

FuriThread* furi_thread_alloc_ex(
    const char* name,
    uint32_t stack_size,
    FuriThreadCallback callback,
    void* context) {
    UNUSED(name);
    UNUSED(stack_size);
    thread = calloc(1, sizeof(FuriThread));
    thread->callback = callback;
    thread->context = context;
    return thread;
}

FuriThread* furi_thread_alloc(void) {
    return furi_thread_alloc_ex(NULL, 0, NULL, NULL);
}

void furi_thread_set_name(FuriThread* of, const char* name) {
    UNUSED(of);
    UNUSED(name);
}

void furi_thread_set_stack_size(FuriThread* of, size_t stack_size) {
    UNUSED(of);
    UNUSED(stack_size);
}

void furi_thread_set_context(FuriThread* of, void* context) {
    of->context = context;
}

void furi_thread_set_callback(FuriThread* of, FuriThreadCallback callback) {
    of->callback = callback;
}

// It runs in worker_run, when all that will happen is known.
void furi_thread_start(FuriThread* started) {
    UNUSED(started);
}

bool furi_thread_join(FuriThread* ended) {
    UNUSED(ended);
    return true;
}

void furi_thread_free(FuriThread* ended) {
    UNUSED(ended);
}

FuriThreadId furi_thread_get_id(FuriThread* of) {
    return of;
}

uint32_t furi_thread_flags_set(FuriThreadId to, uint32_t flags) {
    FuriThread* receiver = to;
    receiver->flags |= flags;
    return receiver->flags;
}

uint32_t furi_thread_flags_get(void) {
    return thread->flags;
}

uint32_t furi_thread_flags_clear(uint32_t flags) {
    uint32_t before = thread->flags;
    thread->flags &= ~flags;
    return before;
}

// As furi/core/thread.c does: any of the flags ends the wait, and all that are set come back.
uint32_t furi_thread_flags_wait(uint32_t flags, uint32_t options, uint32_t timeout) {
    uint32_t end = timeout == FuriWaitForever ? UINT32_MAX : now + timeout;
    while(!(thread->flags & flags)) {
        if(next_event(end)) continue;
        if(timeout == FuriWaitForever) {
            thread->flags |= flags_at_the_end;
        } else {
            now = end;
            return timeout ? FuriFlagErrorTimeout : FuriFlagErrorResource;
        }
    }
    uint32_t set = thread->flags;
    if(!(options & FuriFlagNoClear)) thread->flags &= ~flags;
    return set;
}

// Only one thread is here, so nobody waits for another one.
struct FuriSemaphore {
    uint32_t count;
};

FuriSemaphore* furi_semaphore_alloc(uint32_t max_count, uint32_t initial_count) {
    UNUSED(max_count);
    FuriSemaphore* semaphore = calloc(1, sizeof(FuriSemaphore));
    semaphore->count = initial_count;
    return semaphore;
}

FuriStatus furi_semaphore_acquire(FuriSemaphore* semaphore, uint32_t timeout) {
    if(!semaphore->count) {
        now += timeout;
        return FuriStatusErrorTimeout;
    }
    semaphore->count--;
    return FuriStatusOk;
}

FuriStatus furi_semaphore_release(FuriSemaphore* semaphore) {
    if(semaphore->count) return FuriStatusErrorResource;
    semaphore->count = 1;
    return FuriStatusOk;
}
