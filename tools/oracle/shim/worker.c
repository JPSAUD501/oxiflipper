// SPDX-License-Identifier: GPL-3.0-only
#include "worker.h"

#include <furi.h>

#include "../src/oracle.h"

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
static bool is_over;
static FuriThread* thread;

// One is enough: nothing here has two at the same time.
struct FuriTimer {
    FuriTimerCallback callback;
    void* context;
    uint32_t ends;
};

static FuriTimer timer = {.ends = UINT32_MAX};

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

void worker_end(void* context, uint32_t value) {
    UNUSED(context);
    UNUSED(value);
    is_over = true;
}

static bool next_event(uint32_t until) {
    if(is_over) return false;
    uint32_t next_plan = plans_done < plans_count ? plans[plans_done].at : UINT32_MAX;
    if(timer.ends != UINT32_MAX && timer.ends <= MIN(until, next_plan)) {
        now = MAX(now, timer.ends);
        timer.ends = UINT32_MAX;
        timer.callback(timer.context);
        return true;
    }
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
}

FuriTimer* furi_timer_alloc(FuriTimerCallback callback, FuriTimerType type, void* context) {
    furi_check(type == FuriTimerTypeOnce && !timer.callback);
    timer.callback = callback;
    timer.context = context;
    return &timer;
}

void furi_timer_free(FuriTimer* freed) {
    freed->callback = NULL;
}

FuriStatus furi_timer_start(FuriTimer* started, uint32_t ticks) {
    started->ends = now + ticks;
    return FuriStatusOk;
}

FuriStatus furi_timer_stop(FuriTimer* stopped) {
    stopped->ends = UINT32_MAX;
    return FuriStatusOk;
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

struct FuriMutex {
    FuriMutexType type;
    size_t times_taken;
};

FuriMutex* furi_mutex_alloc(FuriMutexType type) {
    FuriMutex* mutex = calloc(1, sizeof(FuriMutex));
    mutex->type = type;
    return mutex;
}

void furi_mutex_free(FuriMutex* mutex) {
    free(mutex);
}

FuriStatus furi_mutex_acquire(FuriMutex* mutex, uint32_t timeout) {
    // On the Flipper it would wait for ever, because nobody else is here to let it go.
    bool is_free = !mutex->times_taken || mutex->type == FuriMutexTypeRecursive;
    furi_check(is_free || timeout != FuriWaitForever, "a mutex that is never let go");
    if(!is_free) return FuriStatusErrorTimeout;
    mutex->times_taken++;
    return FuriStatusOk;
}

FuriStatus furi_mutex_release(FuriMutex* mutex) {
    if(!mutex->times_taken) return FuriStatusErrorResource;
    mutex->times_taken--;
    return FuriStatusOk;
}

struct FuriMessageQueue {
    size_t capacity;
    size_t size;
    size_t count;
    uint8_t* messages;
};

FuriMessageQueue* furi_message_queue_alloc(uint32_t capacity, uint32_t size) {
    furi_check(size <= sizeof(flags_at_the_end));
    FuriMessageQueue* queue = calloc(1, sizeof(FuriMessageQueue));
    *queue = (FuriMessageQueue){.capacity = capacity, .size = size, .messages = calloc(capacity, size)};
    return queue;
}

void furi_message_queue_free(FuriMessageQueue* queue) {
    free(queue->messages);
    free(queue);
}

FuriStatus furi_message_queue_put(FuriMessageQueue* queue, const void* message, uint32_t timeout) {
    UNUSED(timeout);
    if(queue->count == queue->capacity) return FuriStatusErrorResource;
    memcpy(&queue->messages[queue->count++ * queue->size], message, queue->size);
    return FuriStatusOk;
}

FuriStatus furi_message_queue_get(FuriMessageQueue* queue, void* message, uint32_t timeout) {
    furi_check(timeout == FuriWaitForever);
    while(!queue->count) {
        if(next_event(UINT32_MAX)) continue;
        memcpy(message, &flags_at_the_end, queue->size);
        return FuriStatusOk;
    }
    memcpy(message, queue->messages, queue->size);
    queue->count--;
    memmove(queue->messages, &queue->messages[queue->size], queue->count * queue->size);
    return FuriStatusOk;
}
