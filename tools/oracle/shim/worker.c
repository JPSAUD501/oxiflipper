// SPDX-License-Identifier: GPL-3.0-only
#include "worker.h"

#include <furi.h>
#include <ucontext.h>

#include "../src/oracle.h"
#include "wire.h"

#define PLANS_CAPACITY  16384
#define ASIDES_CAPACITY 1024
#define ASIDE_STACK     (64 << 10)

typedef struct {
    uint32_t at;
    Event event;
    void* context;
    uint32_t value;
} Plan;

#define STACK_SIZE (256 * 1024)

struct FuriThread {
    FuriThreadCallback callback;
    void* context;
    uint32_t flags;
    // From its start to its end, unless worker_run runs it.
    bool takes_turns;
    uint32_t wakes_at;
    ucontext_t place;
    uint8_t stack[STACK_SIZE];
};

static Plan plans[PLANS_CAPACITY];
static size_t plans_count;
static size_t plans_done;
static uint32_t now;
static uint32_t flags_at_the_end;
static bool is_over;
static FuriThread* thread;
// Where whoever waits for the thread is.
static ucontext_t waiting_place;
static bool in_thread;

// A second thread, for whoever has to wait while the worker goes on. It only runs when something is given to it, or when
// what it waits for came.
static struct {
    ucontext_t here;
    ucontext_t worker;
    char* stack;
    bool runs;
    FuriSemaphore* waits_for;
    uint32_t until;
    struct {
        Event event;
        void* context;
        uint32_t value;
    } given[ASIDES_CAPACITY];
    size_t count;
    size_t done;
} aside;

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
    thread->takes_turns = false;
    thread->callback(thread->context);
}

static void do_aside(void) {
    while(true) {
        while(aside.done < aside.count) {
            size_t i = aside.done++;
            aside.given[i].event(aside.given[i].context, aside.given[i].value);
        }
        swapcontext(&aside.here, &aside.worker);
    }
}

static void go_aside(void) {
    aside.runs = true;
    swapcontext(&aside.worker, &aside.here);
    aside.runs = false;
}

void worker_aside(Event event, void* context, uint32_t value) {
    if(aside.count == ASIDES_CAPACITY) refuse("more than %d things aside", ASIDES_CAPACITY);
    aside.given[aside.count].event = event;
    aside.given[aside.count].context = context;
    aside.given[aside.count++].value = value;
    if(aside.waits_for) return;
    if(!aside.stack) {
        aside.stack = malloc(ASIDE_STACK);
        getcontext(&aside.here);
        aside.here.uc_stack.ss_sp = aside.stack;
        aside.here.uc_stack.ss_size = ASIDE_STACK;
        makecontext(&aside.here, do_aside, 0);
    }
    go_aside();
}

void worker_end_aside(void) {
    aside.count = 0;
    aside.done = 0;
    aside.waits_for = NULL;
    aside.stack = NULL;
}

void worker_end(void* context, uint32_t value) {
    UNUSED(context);
    UNUSED(value);
    is_over = true;
}

static bool next_event(uint32_t until) {
    if(is_over) return false;
    uint32_t next_plan = plans_done < plans_count ? plans[plans_done].at : UINT32_MAX;
    if(aside.waits_for && aside.until <= until && aside.until < next_plan) {
        now = MAX(now, aside.until);
        go_aside();
        return true;
    }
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

// A thread that nobody planned for goes on while the others wait, and stops where it waits itself.
static bool next_turn(uint32_t until) {
    if(!thread || !thread->takes_turns || thread->wakes_at > until) return false;
    now = MAX(now, thread->wakes_at);
    in_thread = true;
    swapcontext(&waiting_place, &thread->place);
    in_thread = false;
    return true;
}

static void run_thread(void) {
    thread->callback(thread->context);
    thread->takes_turns = false;
}

uint32_t furi_get_tick(void) {
    // Zero is how the worker writes "do not count this time".
    return now + 1;
}

// The Flipper has a thousand in a second too.
uint32_t furi_ms_to_ticks(uint32_t milliseconds) {
    return milliseconds;
}

void furi_delay_ms(uint32_t milliseconds) {
    uint32_t end = now + milliseconds;
    if(in_thread) {
        thread->wakes_at = end;
        swapcontext(&thread->place, &waiting_place);
        return;
    }
    while(next_event(end) || next_turn(end)) {
    }
    now = end;
    wire_wait_ticks(milliseconds * 1000 * WIRE_TICKS_IN_A_MICROSECOND);
}

struct FuriStreamBuffer {
    size_t capacity;
    size_t size;
    uint8_t bytes[];
};

FuriStreamBuffer* furi_stream_buffer_alloc(size_t size, size_t trigger_level) {
    UNUSED(trigger_level);
    FuriStreamBuffer* buffer = calloc(1, sizeof(FuriStreamBuffer) + size);
    buffer->capacity = size;
    return buffer;
}

void furi_stream_buffer_free(FuriStreamBuffer* stream_buffer) {
    free(stream_buffer);
}

FuriStatus furi_stream_buffer_reset(FuriStreamBuffer* stream_buffer) {
    stream_buffer->size = 0;
    return FuriStatusOk;
}

size_t furi_stream_buffer_spaces_available(FuriStreamBuffer* stream_buffer) {
    return stream_buffer->capacity - stream_buffer->size;
}

size_t furi_stream_buffer_bytes_available(FuriStreamBuffer* stream_buffer) {
    return stream_buffer->size;
}

size_t furi_stream_buffer_send(
    FuriStreamBuffer* stream_buffer,
    const void* data,
    size_t length,
    uint32_t timeout) {
    while(furi_stream_buffer_spaces_available(stream_buffer) < length && timeout--) {
        furi_delay_ms(1);
    }
    size_t sent = MIN(length, furi_stream_buffer_spaces_available(stream_buffer));
    memcpy(&stream_buffer->bytes[stream_buffer->size], data, sent);
    stream_buffer->size += sent;
    return sent;
}

size_t furi_stream_buffer_receive(
    FuriStreamBuffer* stream_buffer,
    void* data,
    size_t length,
    uint32_t timeout) {
    if(!stream_buffer->size && timeout) furi_delay_ms(timeout);
    size_t received = MIN(length, stream_buffer->size);
    memcpy(data, stream_buffer->bytes, received);
    stream_buffer->size -= received;
    memmove(stream_buffer->bytes, &stream_buffer->bytes[received], stream_buffer->size);
    return received;
}

// Only one thing runs at a time.
__FuriCriticalInfo __furi_critical_enter(void) {
    return (__FuriCriticalInfo){0};
}

void __furi_critical_exit(__FuriCriticalInfo info) {
    UNUSED(info);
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

// The worker shares the time with nobody.
void furi_thread_set_priority(FuriThread* of, FuriThreadPriority priority) {
    UNUSED(of);
    UNUSED(priority);
}

// It runs in worker_run, when all that will happen is known, or while somebody waits.
void furi_thread_start(FuriThread* started) {
    started->takes_turns = true;
    started->wakes_at = now;
    getcontext(&started->place);
    started->place.uc_stack.ss_sp = started->stack;
    started->place.uc_stack.ss_size = sizeof(started->stack);
    started->place.uc_link = &waiting_place;
    makecontext(&started->place, run_thread, 0);
}

bool furi_thread_join(FuriThread* ended) {
    while(ended->takes_turns) {
        furi_delay_ms(1);
    }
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
    if(!semaphore->count && aside.runs) {
        aside.waits_for = semaphore;
        aside.until = now + timeout;
        swapcontext(&aside.here, &aside.worker);
        aside.waits_for = NULL;
    } else if(!semaphore->count) {
        // The worker waits alone: nobody else is there to release it.
        now += timeout;
    }
    if(!semaphore->count) return FuriStatusErrorTimeout;
    semaphore->count--;
    return FuriStatusOk;
}

FuriStatus furi_semaphore_release(FuriSemaphore* semaphore) {
    if(semaphore->count) return FuriStatusErrorResource;
    semaphore->count = 1;
    if(aside.waits_for == semaphore) go_aside();
    return FuriStatusOk;
}

void furi_semaphore_free(FuriSemaphore* semaphore) {
    free(semaphore);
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
