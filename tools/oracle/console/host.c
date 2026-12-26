// SPDX-License-Identifier: GPL-3.0-only
// The threads of Momentum that talk through a cable: the shell, the command that it runs, and the session of the
// messages. They take turns, and each goes on until it waits, so an answer is always the same. The clock only goes on
// while all of them wait.
#include "host.h"

#include <furi.h>
#include <toolbox/pipe.h>
#include <ucontext.h>

#include "../src/oracle.h"

#define THREADS_CAPACITY 8
#define STACK_SIZE       (1u << 20)

struct FuriThread {
    const char* name;
    FuriThreadCallback callback;
    void* context;
    FuriThreadStateCallback state_callback;
    void* state_context;
    FuriThreadStdoutWriteCallback write;
    void* write_context;
    FuriThreadStdinReadCallback read;
    void* read_context;
    uint32_t flags;
    ucontext_t place;
    bool runs;
    // What it waits for, and until when.
    bool (*ready)(void* what);
    void* what;
    uint32_t until;
};

static FuriThread* threads[THREADS_CAPACITY];
static FuriThread* current;
static ucontext_t scheduler;
// It is on for an hour already.
static uint32_t now = 3724000;

static struct {
    FuriTimerPendigCallback callback;
    void* context;
    uint32_t argument;
} pending;

struct PipeSide {
    uint8_t* bytes;
    size_t count;
    bool is_broken;
    FuriEventLoop* loop;
    void* context;
    PipeSideDataArrivedCallback arrived;
    PipeSideBrokenCallback broken;
};

static PipeSide pipe;
static uint8_t* said;
static size_t said_count;

// The scheduler.

bool host_wait(bool (*ready)(void* what), void* what, uint32_t timeout) {
    if(ready(what)) return true;
    if(!timeout) return false;
    furi_check(current, "nobody can wait here");
    current->ready = ready;
    current->what = what;
    current->until = timeout == FuriWaitForever ? UINT32_MAX : now + timeout;
    swapcontext(&current->place, &scheduler);
    current->ready = NULL;
    return ready(what);
}

void host_end_thread(void) {
    FuriThread* thread = current;
    thread->runs = false;
    if(thread->state_callback) {
        thread->state_callback(thread, FuriThreadStateStopped, thread->state_context);
    }
    setcontext(&scheduler);
    furi_crash("a thread that is over goes on");
}

static void enter_thread(void) {
    current->callback(current->context);
    host_end_thread();
}

// Lets every thread go on until all of them wait and nothing happens before this time.
static void settle(uint32_t until) {
    while(true) {
        bool went_on = false;
        uint32_t next = UINT32_MAX;
        for(size_t i = 0; i < THREADS_CAPACITY; i++) {
            FuriThread* thread = threads[i];
            if(!thread || !thread->runs) continue;
            if(!thread->ready || thread->ready(thread->what) || thread->until <= now) {
                current = thread;
                swapcontext(&scheduler, &thread->place);
                current = NULL;
                went_on = true;
            } else {
                next = MIN(next, thread->until);
            }
        }
        if(pending.callback) {
            FuriTimerPendigCallback callback = pending.callback;
            pending.callback = NULL;
            callback(pending.context, pending.argument);
            went_on = true;
        }
        if(went_on) continue;
        if(next > until) break;
        now = next;
    }
    now = until;
}

static void put_said(void) {
    put_bytes_as_text(NULL, said ? said : (uint8_t*)"", said_count);
    said_count = 0;
}

void host_talk(Words* words) {
    settle(now + TIME_FOR_A_STEP);
    put_said();
    while(more_words(words)) {
        Word word = next_word(words);
        pipe.bytes = realloc(pipe.bytes, pipe.count + word.size + 1);
        memcpy(pipe.bytes + pipe.count, word.bytes, word.size);
        pipe.count += word.size;
        settle(now + TIME_FOR_A_STEP);
        put_said();
    }
    pipe.is_broken = true;
    settle(now + TIME_FOR_A_STEP);
    for(size_t i = 0; i < THREADS_CAPACITY; i++) {
        furi_check(!threads[i] || !threads[i]->runs, "a thread goes on without a cable");
    }
}

// Threads.

FuriThread* furi_thread_alloc_ex(
    const char* name,
    uint32_t stack_size,
    FuriThreadCallback callback,
    void* context) {
    UNUSED(stack_size);
    for(size_t i = 0; i < THREADS_CAPACITY; i++) {
        if(threads[i]) continue;
        threads[i] = malloc(sizeof(FuriThread));
        threads[i]->name = name;
        threads[i]->callback = callback;
        threads[i]->context = context;
        return threads[i];
    }
    furi_crash("too many threads");
}

void furi_thread_start(FuriThread* thread) {
    getcontext(&thread->place);
    thread->place.uc_stack.ss_sp = malloc(STACK_SIZE);
    thread->place.uc_stack.ss_size = STACK_SIZE;
    makecontext(&thread->place, enter_thread, 0);
    thread->runs = true;
}

static bool is_over(void* thread) {
    return !((FuriThread*)thread)->runs;
}

bool furi_thread_join(FuriThread* thread) {
    return host_wait(is_over, thread, FuriWaitForever);
}

void furi_thread_free(FuriThread* thread) {
    for(size_t i = 0; i < THREADS_CAPACITY; i++) {
        if(threads[i] == thread) threads[i] = NULL;
    }
}

FuriThreadId furi_thread_get_id(FuriThread* thread) {
    return thread;
}

FuriThreadId furi_thread_get_current_id(void) {
    return current;
}

FuriThreadState furi_thread_get_state(FuriThread* thread) {
    return thread->runs ? FuriThreadStateRunning : FuriThreadStateStopped;
}

const char* furi_thread_get_appid(FuriThreadId thread) {
    UNUSED(thread);
    return "cli";
}

void furi_thread_set_state_callback(FuriThread* thread, FuriThreadStateCallback callback) {
    thread->state_callback = callback;
}

void furi_thread_set_state_context(FuriThread* thread, void* context) {
    thread->state_context = context;
}

uint32_t furi_thread_flags_set(FuriThreadId id, uint32_t flags) {
    FuriThread* thread = id;
    return thread->flags |= flags;
}

typedef struct {
    uint32_t* flags;
    uint32_t wanted;
} Flags;

static bool has_flags(void* what) {
    const Flags* flags = what;
    return *flags->flags & flags->wanted;
}

static uint32_t wait_for_flags(uint32_t* flags, uint32_t wanted, uint32_t options, uint32_t timeout) {
    Flags what = {flags, wanted};
    if(!host_wait(has_flags, &what, timeout)) return FuriFlagErrorTimeout;
    uint32_t set = *flags;
    if(!(options & FuriFlagNoClear)) *flags &= ~wanted;
    return set;
}

uint32_t furi_thread_flags_wait(uint32_t flags, uint32_t options, uint32_t timeout) {
    return wait_for_flags(&current->flags, flags, options, timeout);
}

static bool never(void* what) {
    UNUSED(what);
    return false;
}

void furi_delay_ms(uint32_t milliseconds) {
    host_wait(never, NULL, milliseconds);
}

uint32_t furi_ms_to_ticks(uint32_t milliseconds) {
    return milliseconds;
}

uint32_t furi_kernel_get_tick_frequency(void) {
    return 1000;
}

bool furi_kernel_is_running(void) {
    return true;
}

uint32_t furi_get_tick(void) {
    return now;
}

void furi_timer_pending_callback(FuriTimerPendigCallback callback, void* context, uint32_t argument) {
    furi_check(!pending.callback);
    pending.callback = callback;
    pending.context = context;
    pending.argument = argument;
}

// What a thread reads and writes.

void furi_thread_set_stdout_callback(FuriThreadStdoutWriteCallback callback, void* context) {
    current->write = callback;
    current->write_context = context;
}

void furi_thread_set_stdin_callback(FuriThreadStdinReadCallback callback, void* context) {
    current->read = callback;
    current->read_context = context;
}

size_t furi_thread_stdout_write(const char* data, size_t size) {
    if(current->write) current->write(data, size, current->write_context);
    return size;
}

int32_t furi_thread_stdout_flush(void) {
    return 0;
}

size_t furi_thread_stdin_read(char* buffer, size_t size, FuriWait timeout) {
    return current->read ? current->read(buffer, size, timeout, current->read_context) : 0;
}

void furi_thread_stdin_unread(char* buffer, size_t size) {
    UNUSED(buffer);
    UNUSED(size);
    furi_crash("nobody puts a letter back");
}

// Flags, semaphores and locks. A lock is always free, because nobody waits while it has one.

struct FuriEventFlag {
    uint32_t flags;
};

FuriEventFlag* furi_event_flag_alloc(void) {
    return malloc(sizeof(FuriEventFlag));
}

void furi_event_flag_free(FuriEventFlag* flag) {
    free(flag);
}

uint32_t furi_event_flag_set(FuriEventFlag* flag, uint32_t flags) {
    return flag->flags |= flags;
}

uint32_t furi_event_flag_wait(FuriEventFlag* flag, uint32_t flags, uint32_t options, uint32_t timeout) {
    return wait_for_flags(&flag->flags, flags, options, timeout);
}

struct FuriSemaphore {
    uint32_t count;
};

FuriSemaphore* furi_semaphore_alloc(uint32_t most, uint32_t count) {
    UNUSED(most);
    FuriSemaphore* semaphore = malloc(sizeof(FuriSemaphore));
    semaphore->count = count;
    return semaphore;
}

void furi_semaphore_free(FuriSemaphore* semaphore) {
    free(semaphore);
}

static bool has_count(void* semaphore) {
    return ((FuriSemaphore*)semaphore)->count > 0;
}

FuriStatus furi_semaphore_acquire(FuriSemaphore* semaphore, uint32_t timeout) {
    if(!host_wait(has_count, semaphore, timeout)) return FuriStatusErrorTimeout;
    semaphore->count--;
    return FuriStatusOk;
}

FuriStatus furi_semaphore_release(FuriSemaphore* semaphore) {
    semaphore->count++;
    return FuriStatusOk;
}

FuriMutex* furi_mutex_alloc(FuriMutexType type) {
    UNUSED(type);
    return malloc(1);
}

void furi_mutex_free(FuriMutex* mutex) {
    free(mutex);
}

FuriStatus furi_mutex_acquire(FuriMutex* mutex, uint32_t timeout) {
    UNUSED(mutex);
    UNUSED(timeout);
    return FuriStatusOk;
}

FuriStatus furi_mutex_release(FuriMutex* mutex) {
    UNUSED(mutex);
    return FuriStatusOk;
}

FuriThreadId furi_mutex_get_owner(FuriMutex* mutex) {
    UNUSED(mutex);
    return NULL;
}

struct FuriStreamBuffer {
    size_t size;
    size_t count;
    uint8_t bytes[];
};

FuriStreamBuffer* furi_stream_buffer_alloc(size_t size, size_t trigger_level) {
    UNUSED(trigger_level);
    FuriStreamBuffer* buffer = malloc(sizeof(FuriStreamBuffer) + size);
    buffer->size = size;
    return buffer;
}

void furi_stream_buffer_free(FuriStreamBuffer* buffer) {
    free(buffer);
}

static bool has_room(void* what) {
    const FuriStreamBuffer* buffer = what;
    return buffer->count < buffer->size;
}

static bool has_bytes(void* what) {
    return ((FuriStreamBuffer*)what)->count > 0;
}

size_t furi_stream_buffer_send(
    FuriStreamBuffer* buffer,
    const void* data,
    size_t length,
    uint32_t timeout) {
    size_t sent = 0;
    while(sent < length && host_wait(has_room, buffer, timeout)) {
        size_t part = MIN(length - sent, buffer->size - buffer->count);
        memcpy(buffer->bytes + buffer->count, (const uint8_t*)data + sent, part);
        buffer->count += part;
        sent += part;
    }
    return sent;
}

size_t furi_stream_buffer_receive(FuriStreamBuffer* buffer, void* data, size_t length, uint32_t timeout) {
    if(!host_wait(has_bytes, buffer, timeout)) return 0;
    size_t part = MIN(length, buffer->count);
    memcpy(data, buffer->bytes, part);
    buffer->count -= part;
    memmove(buffer->bytes, buffer->bytes + part, buffer->count);
    return part;
}

size_t furi_stream_buffer_spaces_available(FuriStreamBuffer* buffer) {
    return buffer->size - buffer->count;
}

bool furi_stream_buffer_is_empty(FuriStreamBuffer* buffer) {
    return !buffer->count;
}

FuriStatus furi_stream_buffer_reset(FuriStreamBuffer* buffer) {
    buffer->count = 0;
    return FuriStatusOk;
}

// The cable. One side is Momentum's, and what goes into it is what the request says.

PipeSide* host_pipe(void) {
    return &pipe;
}

PipeState pipe_state(PipeSide* side) {
    return side->is_broken ? PipeStateBroken : PipeStateOpen;
}

size_t pipe_bytes_available(PipeSide* side) {
    return side->count;
}

typedef struct {
    PipeSide* side;
    size_t length;
} Wanted;

static bool has_length(void* what) {
    const Wanted* wanted = what;
    return wanted->side->is_broken || wanted->side->count >= wanted->length;
}

static size_t receive(PipeSide* side, void* data, size_t length, uint32_t timeout) {
    Wanted wanted = {side, length};
    host_wait(has_length, &wanted, timeout);
    size_t part = MIN(length, side->count);
    memcpy(data, side->bytes, part);
    side->count -= part;
    memmove(side->bytes, side->bytes + part, side->count);
    return part;
}

size_t pipe_receive(PipeSide* side, void* data, size_t length) {
    return receive(side, data, length, FuriWaitForever);
}

size_t pipe_send(PipeSide* side, const void* data, size_t length) {
    if(side->is_broken) return 0;
    said = realloc(said, said_count + length + 1);
    memcpy(said + said_count, data, length);
    said_count += length;
    return length;
}

static void write_to_pipe(const char* data, size_t size, void* side) {
    pipe_send(side, data, size);
}

static size_t read_from_pipe(char* buffer, size_t size, FuriWait timeout, void* side) {
    return receive(side, buffer, size, timeout);
}

void pipe_install_as_stdio(PipeSide* side) {
    furi_thread_set_stdout_callback(write_to_pipe, side);
    furi_thread_set_stdin_callback(read_from_pipe, side);
}

void pipe_attach_to_event_loop(PipeSide* side, FuriEventLoop* loop) {
    side->loop = loop;
}

void pipe_detach_from_event_loop(PipeSide* side) {
    side->loop = NULL;
}

void pipe_set_callback_context(PipeSide* side, void* context) {
    side->context = context;
}

void pipe_set_data_arrived_callback(
    PipeSide* side,
    PipeSideDataArrivedCallback callback,
    FuriEventLoopEvent event) {
    UNUSED(event);
    side->arrived = callback;
}

void pipe_set_broken_callback(PipeSide* side, PipeSideBrokenCallback callback, FuriEventLoopEvent event) {
    UNUSED(event);
    side->broken = callback;
}

// The loop of the shell, which has the cable and one timer.

struct FuriEventLoopTimer {
    FuriEventLoopTimerCallback callback;
    void* context;
    uint32_t ends;
};

struct FuriEventLoop {
    bool is_stopped;
    FuriEventLoopTimer timer;
};

FuriEventLoop* furi_event_loop_alloc(void) {
    FuriEventLoop* loop = malloc(sizeof(FuriEventLoop));
    loop->timer.ends = UINT32_MAX;
    return loop;
}

void furi_event_loop_free(FuriEventLoop* loop) {
    free(loop);
}

void furi_event_loop_stop(FuriEventLoop* loop) {
    loop->is_stopped = true;
}

static bool has_something(void* what) {
    UNUSED(what);
    return pipe.count || pipe.is_broken;
}

void furi_event_loop_run(FuriEventLoop* loop) {
    loop->is_stopped = false;
    while(!loop->is_stopped) {
        uint32_t ends = loop->timer.ends;
        if(ends <= now) {
            loop->timer.ends = UINT32_MAX;
            loop->timer.callback(loop->timer.context);
        } else if(!host_wait(has_something, NULL, ends == UINT32_MAX ? FuriWaitForever : ends - now)) {
            continue;
        } else if(pipe.count) {
            pipe.arrived(&pipe, pipe.context);
        } else {
            pipe.broken(&pipe, pipe.context);
        }
    }
}

FuriEventLoopTimer* furi_event_loop_timer_alloc(
    FuriEventLoop* loop,
    FuriEventLoopTimerCallback callback,
    FuriEventLoopTimerType type,
    void* context) {
    furi_check(type == FuriEventLoopTimerTypeOnce && !loop->timer.callback);
    loop->timer.callback = callback;
    loop->timer.context = context;
    return &loop->timer;
}

void furi_event_loop_timer_free(FuriEventLoopTimer* timer) {
    timer->callback = NULL;
}

void furi_event_loop_timer_start(FuriEventLoopTimer* timer, uint32_t interval) {
    timer->ends = now + interval;
}

// The card stays where it is, and nobody has to hear about it.
void furi_event_loop_subscribe_event_flag(
    FuriEventLoop* loop,
    FuriEventFlag* flag,
    FuriEventLoopEvent event,
    FuriEventLoopEventCallback callback,
    void* context) {
    UNUSED(loop);
    UNUSED(flag);
    UNUSED(event);
    UNUSED(callback);
    UNUSED(context);
}

void furi_event_loop_unsubscribe(FuriEventLoop* loop, FuriEventLoopObject* object) {
    UNUSED(loop);
    UNUSED(object);
}
