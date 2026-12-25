// SPDX-License-Identifier: GPL-3.0-only
// A made-up Flipper for the scripts of Momentum, as crates/script/tests/shell/world.rs is for our engine. The two have the
// same modules and write down the same things. The README has the format of a session.
#include <math.h>

#include "host.h"
#include "mjs_array_buf_public.h"
#include "mjs_array_public.h"
#include "mjs_exec_public.h"
#include "mjs_object_public.h"
#include "mjs_primitive_public.h"
#include "mjs_string_public.h"
#include "mjs_util_public.h"

#define MOST 256
#define FOLDER "/ext/apps/Scripts"

struct class {
    const char* name;
    // A script makes any number of these, and they have a name of their own.
    bool is_made;
    const char* members[24];
};

static const struct class classes[] = {
    {"", false, {"delay", "require", "checkSdkCompatibility", "checkSdkFeatures", "doesSdkSupport",
                 "sdkCompatibilityStatus", "isSdkCompatible"}},
    {"gui", true, {0}},
    {"contract", true, {0}},
    {"subscription", true, {"cancel"}},
    {"viewDispatcher", true, {"switchTo", "sendTo"}},
    {"factory", true, {"make", "makeWith"}},
    {"view", true, {"set", "addChild", "resetChildren", "setChildren"}},
    {"icon", true, {0}},
    {"file", true, {"read", "write", "close", "isOpen", "seekRelative", "seekAbsolute", "tell", "truncate", "size", "eof",
                    "copyTo"}},
    {"pin", true, {"init", "write", "read", "readAnalog", "interrupt", "isPwmSupported", "pwmWrite", "isPwmRunning",
                   "pwmStop"}},
    {"event_loop", false, {"subscribe", "run", "stop", "timer"}},
    {"gui/icon", false, {"getBuiltin", "loadFxbm"}},
    {"gui/file_picker", false, {"pickFile"}},
    {"flipper", false, {"getModel", "getName", "getBatteryCharge"}},
    {"math", false, {"floor", "abs", "acos", "acosh", "asin", "asinh", "atan", "atan2", "atanh", "cbrt", "ceil", "clz32",
                     "cos", "exp", "max", "min", "pow", "random", "sign", "sin", "sqrt", "trunc"}},
    {"notification", false, {"success", "error", "blink"}},
    {"serial", false, {"setup", "end", "write", "read", "readln", "readAny", "readBytes", "expect"}},
    {"i2c", false, {"isDeviceReady", "write", "read", "writeRead"}},
    {"spi", false, {"acquire", "release", "isAcquired", "write", "read", "writeRead"}},
    {"subghz", false, {"setup", "end", "setRx", "setIdle", "getRssi", "getState", "getFrequency", "setFrequency",
                       "isExternal", "transmitFile"}},
    {"blebeacon", false, {"isActive", "setConfig", "setData", "start", "stop", "keepAlive"}},
    {"badusb", false, {"setup", "quit", "isConnected", "press", "hold", "release", "print", "println", "altPrint",
                       "altPrintln"}},
    {"gpio", false, {"get"}},
    {"storage", false, {"fileExists", "directoryExists", "openFile", "remove", "rmrf", "makeDirectory", "rename",
                        "copy"}},
    {"usbdisk", false, {"createImage", "start", "stop", "detach", "attach", "wasEjected"}},
};

// What happens to a view that a script can listen to.
static const char* const views[][2] = {
    {"loading"}, {"submenu", "chosen"}, {"empty_screen"}, {"text_input", "input"}, {"byte_input", "input"},
    {"text_box"}, {"dialog", "input"}, {"button_menu", "input"}, {"button_panel", "input"}, {"menu", "chosen"},
    {"number_input", "input"}, {"popup", "timeout"}, {"vi_list", "valueUpdate"}, {"widget", "button"},
};

// A module, or something that a script made.
struct made {
    mjs_val_t object;
    const struct class* class;
    char* name;
    // A timer.
    bool is_timer, is_periodic;
    unsigned time;
    // A subscription.
    bool is_subscribed, is_waiting;
    unsigned next;
    struct made* contract;
    mjs_val_t callback, *arguments;
    int count;
    // An open file.
    char* path;
    size_t place;
};

struct file {
    char* path;
    char* bytes;
    size_t length;
};

struct answer {
    char* function;
    unsigned takes;
    char* value;
};

struct event {
    unsigned time;
    char* name;
    char* value;
};

static struct made made[4 * MOST];
static struct file files[MOST];
static struct answer answers[MOST];
static struct event events[MOST];
static int made_count, file_count, answer_count, event_count, next_event;
static unsigned now, stop = UINT32_MAX;
static bool is_loop_over;
static struct made* dispatcher;
bool is_session;

static void end(const char* how) {
    fprintf(stdout, "= %s\n", how);
    exit(0);
}

static void pass(unsigned time) {
    now += time;
    if(now >= stop) end("(stopped)");
}

const char* name_of(mjs_val_t value) {
    for(int i = 0; i < made_count; i++) {
        if(made[i].object == value) return made[i].name;
    }
    return NULL;
}

// The values of a session.

static bool take(const char** rest, const char* word) {
    size_t length = strlen(word);
    if(strncmp(*rest, word, length)) return false;
    *rest += length;
    return true;
}

static char hex(const char** rest) {
    char digits[3] = {(*rest)[0], (*rest)[1], 0};
    *rest += 2;
    return strtoul(digits, NULL, 16);
}

static char* quoted(const char** rest, size_t* length) {
    char* text = malloc(strlen(*rest) + 1);
    *length = 0;
    while(!take(rest, "\"")) {
        furi_check(**rest);
        if(take(rest, "\\x")) {
            text[(*length)++] = hex(rest);
        } else if(take(rest, "\\n")) {
            text[(*length)++] = '\n';
        } else {
            take(rest, "\\");
            text[(*length)++] = *(*rest)++;
        }
    }
    text[*length] = 0;
    return text;
}

static mjs_val_t parse(struct mjs* mjs, const char** rest) {
    size_t length = 0;
    if(take(rest, "undefined")) return MJS_UNDEFINED;
    if(take(rest, "null")) return MJS_NULL;
    if(take(rest, "true")) return mjs_mk_boolean(mjs, 1);
    if(take(rest, "false")) return mjs_mk_boolean(mjs, 0);
    if(take(rest, "buffer(")) {
        char* bytes = malloc(strlen(*rest));
        while(!take(rest, ")")) bytes[length++] = hex(rest);
        return mjs_mk_array_buf(mjs, bytes, length);
    }
    if(take(rest, "\"")) {
        char* text = quoted(rest, &length);
        return mjs_mk_string(mjs, text, length, 1);
    }
    if(take(rest, "[")) {
        mjs_val_t list = mjs_mk_array(mjs);
        while(!take(rest, "]")) {
            mjs_array_push(mjs, list, parse(mjs, rest));
            take(rest, ", ");
        }
        return list;
    }
    if(take(rest, "{")) {
        mjs_val_t object = mjs_mk_object(mjs);
        while(!take(rest, "}")) {
            furi_check(take(rest, "\""));
            char* name = quoted(rest, &length);
            furi_check(take(rest, ": "));
            mjs_set(mjs, object, name, ~0, parse(mjs, rest));
            take(rest, ", ");
        }
        return object;
    }
    char* after;
    double number = strtod(*rest, &after);
    furi_check(after != *rest);
    *rest = after;
    return mjs_mk_number(mjs, number);
}

static mjs_val_t value_of(struct mjs* mjs, const char* text) {
    mjs_val_t value = parse(mjs, &text);
    furi_check(!*text);
    return value;
}

// Files.

static struct file* find_file(const char* path) {
    for(int i = 0; i < file_count; i++) {
        if(files[i].path && !strcmp(files[i].path, path)) return &files[i];
    }
    return NULL;
}

static struct file* add_file(const char* path, char* bytes, size_t length) {
    furi_check(file_count < MOST);
    files[file_count] = (struct file){strdup(path), bytes, length};
    return &files[file_count++];
}

// mJS reads every script through this.
char* cs_read_file(const char* path, size_t* size) {
    struct file* file = find_file(path);
    if(!file) return is_session ? NULL : read_file(path, size);
    char* text = malloc(file->length + 1);
    memcpy(text, file->bytes, file->length);
    text[file->length] = 0;
    *size = file->length;
    return text;
}

// What a script makes.

static void call(struct mjs* mjs, int member);

#define EACH(X)                                                                                                         \
    X(0) X(1) X(2) X(3) X(4) X(5) X(6) X(7) X(8) X(9) X(10) X(11) X(12) X(13) X(14) X(15) X(16) X(17) X(18) X(19) X(20) \
    X(21) X(22) X(23)
#define MEMBER(n)                               \
    static void member_##n(struct mjs* mjs) {   \
        call(mjs, n);                           \
    }
#define PLACE(n) member_##n,
EACH(MEMBER)
static void (*const members[])(struct mjs*) = {EACH(PLACE)};

static const struct class* class_of(const char* name) {
    for(size_t i = 0; i < COUNT_OF(classes); i++) {
        if(!strcmp(classes[i].name, name)) return &classes[i];
    }
    return NULL;
}

static void add_members(struct mjs* mjs, mjs_val_t object, const struct class* class) {
    for(size_t i = 0; i < COUNT_OF(class->members) && class->members[i]; i++) {
        mjs_set(mjs, object, class->members[i], ~0, MJS_MK_FN(members[i]));
    }
}

static struct made* make_named(struct mjs* mjs, const char* class, const char* name) {
    furi_check(made_count < (int)COUNT_OF(made));
    struct made* new = &made[made_count];
    *new = (struct made){.object = mjs_mk_object(mjs), .class = class_of(class), .name = strdup(name)};
    made_count++;
    mjs_own(mjs, &new->object);
    add_members(mjs, new->object, new->class);
    return new;
}

static struct made* make(struct mjs* mjs, const char* class, const char* name) {
    int count = 0;
    for(int i = 0; i < made_count; i++) {
        const char* rest = made[i].name;
        if(take(&rest, name) && *rest && strspn(rest, "0123456789") == strlen(rest)) count++;
    }
    char whole[64];
    snprintf(whole, sizeof(whole), "%s%d", name, count);
    return make_named(mjs, class, whole);
}

static const char* text_argument(struct mjs* mjs, int index) {
    // mJS keeps a short text in the value, so the text lives as long as this does.
    static mjs_val_t values[4];
    values[index] = mjs_arg(mjs, index);
    const char* text = mjs_get_cstring(mjs, &values[index]);
    return text ? text : "";
}

static mjs_val_t require(struct mjs* mjs) {
    const char* name = text_argument(mjs, 0);
    if(!take(&name, "@flipperdevices/fz-sdk/")) take(&name, "@next-flip/fz-sdk-mntm/");
    for(int i = 0; i < made_count; i++) {
        if((!made[i].class->is_made || !strcmp(made[i].class->name, "gui") || !strcmp(made[i].class->name, "factory")) &&
           !strcmp(made[i].name, name)) {
            return made[i].object;
        }
    }
    if(!strcmp(name, "gui")) {
        struct made* gui = make_named(mjs, "gui", "gui");
        dispatcher = make_named(mjs, "viewDispatcher", "viewDispatcher");
        mjs_set(mjs, dispatcher->object, "navigation", ~0, make_named(mjs, "contract", "navigation")->object);
        mjs_set(mjs, dispatcher->object, "currentView", ~0, MJS_NULL);
        mjs_set(mjs, gui->object, "viewDispatcher", ~0, dispatcher->object);
        return gui->object;
    }
    const char* view = name;
    if(take(&view, "gui/")) {
        for(size_t i = 0; i < COUNT_OF(views); i++) {
            if(!strcmp(views[i][0], view)) return make_named(mjs, "factory", name)->object;
        }
    }
    const struct class* class = class_of(name);
    if(!class || class->is_made) {
        mjs_prepend_errorf(mjs, MJS_BAD_ARGS_ERROR, "no such module");
        return MJS_UNDEFINED;
    }
    struct made* module = make_named(mjs, name, name);
    if(!strcmp(name, "math")) mjs_set(mjs, module->object, "PI", ~0, mjs_mk_number(mjs, (double)M_PIl));
    return module->object;
}

static mjs_val_t make_view(struct mjs* mjs, struct made* factory) {
    const char* kind = factory->name + strlen("gui/");
    struct made* view = make(mjs, "view", kind);
    for(size_t i = 0; i < COUNT_OF(views); i++) {
        if(strcmp(views[i][0], kind) || !views[i][1]) continue;
        char name[64];
        snprintf(name, sizeof(name), "%s.%s", view->name, views[i][1]);
        mjs_set(mjs, view->object, views[i][1], ~0, make_named(mjs, "contract", name)->object);
    }
    return view->object;
}

static mjs_val_t open_file(struct mjs* mjs) {
    const char* path = text_argument(mjs, 0);
    const char* mode = text_argument(mjs, 2);
    struct file* file = find_file(path);
    if(file && !strcmp(mode, "create_always")) file->length = 0;
    if(!file && !strcmp(mode, "open_existing")) return MJS_UNDEFINED;
    if(!file) file = add_file(path, NULL, 0);
    struct made* open = make(mjs, "file", "file");
    open->path = strdup(path);
    open->place = strcmp(mode, "open_append") ? 0 : file->length;
    return open->object;
}

static mjs_val_t write_file(struct mjs* mjs, struct made* open) {
    mjs_val_t argument = mjs_arg(mjs, 0);
    size_t length = 0;
    const char* bytes = mjs_is_string(argument) ? mjs_get_string(mjs, &argument, &length) :
                                                  mjs_array_buf_get_ptr(mjs, argument, &length);
    struct file* file = find_file(open->path);
    furi_check(file && bytes);
    file->length = open->place + length;
    file->bytes = realloc(file->bytes, file->length + 1);
    memcpy(file->bytes + open->place, bytes, length);
    open->place = file->length;
    return mjs_mk_number(mjs, length);
}

static mjs_val_t read_open_file(struct mjs* mjs, struct made* open) {
    struct file* file = find_file(open->path);
    furi_check(file);
    size_t count = mjs_get_int(mjs, mjs_arg(mjs, 1));
    if(count > file->length - open->place) count = file->length - open->place;
    const char* bytes = file->bytes + open->place;
    open->place += count;
    if(!strcmp(text_argument(mjs, 0), "ascii")) return mjs_mk_string(mjs, bytes, count, 1);
    char* copy = malloc(count + 1);
    memcpy(copy, bytes, count);
    return mjs_mk_array_buf(mjs, copy, count);
}

// The event loop.

static mjs_val_t subscribe(struct mjs* mjs) {
    mjs_val_t object = mjs_arg(mjs, 0);
    struct made* contract = NULL;
    for(int i = 0; i < made_count; i++) {
        if(made[i].object == object && !strcmp(made[i].class->name, "contract")) contract = &made[i];
    }
    if(!contract) {
        mjs_prepend_errorf(mjs, MJS_BAD_ARGS_ERROR, "not an event");
        return MJS_UNDEFINED;
    }
    struct made* subscription = make(mjs, "subscription", "subscription");
    subscription->contract = contract;
    subscription->is_subscribed = true;
    subscription->is_waiting = contract->is_timer;
    subscription->next = now + contract->time;
    subscription->callback = mjs_arg(mjs, 1);
    mjs_own(mjs, &subscription->callback);
    subscription->count = mjs_nargs(mjs);
    subscription->arguments = calloc(subscription->count, sizeof(mjs_val_t));
    subscription->arguments[0] = subscription->object;
    for(int i = 2; i < subscription->count; i++) {
        subscription->arguments[i] = mjs_arg(mjs, i);
        mjs_own(mjs, &subscription->arguments[i]);
    }
    return subscription->object;
}

// Gives false when the function came to an error.
static bool call_back(struct mjs* mjs, struct made* subscription, mjs_val_t item) {
    mjs_val_t arguments[32], result = MJS_UNDEFINED;
    furi_check(subscription->count <= (int)COUNT_OF(arguments));
    memcpy(arguments, subscription->arguments, subscription->count * sizeof(mjs_val_t));
    arguments[1] = item;
    if(mjs_apply(mjs, &result, subscription->callback, MJS_UNDEFINED, subscription->count, arguments) != MJS_OK) {
        return false;
    }
    if(!mjs_is_array(result) || (int)mjs_array_length(mjs, result) != subscription->count - 2) return true;
    for(int i = 2; i < subscription->count; i++) subscription->arguments[i] = mjs_array_get(mjs, result, i - 2);
    return true;
}

static void run_loop(struct mjs* mjs) {
    is_loop_over = false;
    while(!is_loop_over) {
        struct made *timer = NULL, *heard = NULL;
        for(int i = 0; i < made_count; i++) {
            if(!made[i].is_subscribed || !made[i].is_waiting) continue;
            if(!timer || made[i].next < timer->next) timer = &made[i];
        }
        mjs_val_t item = MJS_UNDEFINED;
        // What comes from outside is first when both are due.
        if(next_event < event_count && (!timer || events[next_event].time <= timer->next)) {
            struct event* event = &events[next_event];
            if(event->time > now) pass(event->time - now);
            next_event++;
            for(int i = 0; i < made_count && !heard; i++) {
                if(made[i].is_subscribed && !strcmp(made[i].contract->name, event->name)) heard = &made[i];
            }
            item = value_of(mjs, event->value);
            fprintf(stdout, "%u ! %s ", now, event->name);
            show(mjs, item, 0);
            fprintf(stdout, "%s\n", heard ? "" : ", and nobody hears it");
        } else if(timer) {
            if(timer->next > now) pass(timer->next - now);
            heard = timer;
            timer->is_waiting = timer->contract->is_periodic;
            timer->next += timer->contract->time;
        } else {
            // The person can still stop it.
            if(stop != UINT32_MAX) end("(stopped)");
            end("(waits)");
        }
        if(heard && !call_back(mjs, heard, item)) break;
    }
}

// What a script calls.

// What works for real. Gives false when the list has the answer.
static bool act(struct mjs* mjs, struct made* this, const char* name, mjs_val_t* value, unsigned* takes) {
    if(!strcmp(name, "delay")) {
        *takes = mjs_get_int(mjs, mjs_arg(mjs, 0));
    } else if(!strcmp(name, "require")) {
        *value = require(mjs);
    } else if(!strcmp(name, "math.floor")) {
        *value = mjs_mk_number(mjs, floor(mjs_get_double(mjs, mjs_arg(mjs, 0))));
    } else if(!strcmp(name, "event_loop.timer")) {
        struct made* timer = make(mjs, "contract", "timer");
        timer->is_timer = true;
        timer->is_periodic = !strcmp(text_argument(mjs, 0), "periodic");
        timer->time = mjs_get_int(mjs, mjs_arg(mjs, 1));
        *value = timer->object;
    } else if(!strcmp(name, "event_loop.subscribe")) {
        *value = subscribe(mjs);
    } else if(!strcmp(name, "event_loop.stop")) {
        is_loop_over = true;
    } else if(!strcmp(name, "subscription.cancel")) {
        this->is_subscribed = false;
    } else if(!strcmp(name, "viewDispatcher.switchTo")) {
        mjs_set(mjs, dispatcher->object, "currentView", ~0, mjs_arg(mjs, 0));
    } else if(!strcmp(name, "factory.make") || !strcmp(name, "factory.makeWith")) {
        *value = make_view(mjs, this);
    } else if(!strcmp(name, "gui/icon.getBuiltin") || !strcmp(name, "gui/icon.loadFxbm")) {
        *value = make(mjs, "icon", "icon")->object;
    } else if(!strcmp(name, "gpio.get")) {
        *value = make(mjs, "pin", "pin")->object;
    } else if(!strcmp(name, "pin.interrupt")) {
        *value = make(mjs, "contract", "interrupt")->object;
    } else if(!strcmp(name, "storage.fileExists")) {
        *value = mjs_mk_boolean(mjs, find_file(text_argument(mjs, 0)) != NULL);
    } else if(!strcmp(name, "storage.openFile")) {
        *value = open_file(mjs);
    } else if(!strcmp(name, "storage.remove")) {
        struct file* file = find_file(text_argument(mjs, 0));
        *value = mjs_mk_boolean(mjs, file != NULL);
        if(file) file->path = NULL;
    } else if(!strcmp(name, "file.write")) {
        *value = write_file(mjs, this);
    } else if(!strcmp(name, "file.read")) {
        *value = read_open_file(mjs, this);
    } else {
        return false;
    }
    return true;
}

// The next answer of the list. The last one stays.
static void answer(struct mjs* mjs, const char* name, mjs_val_t* value, unsigned* takes) {
    struct answer* first = NULL;
    for(int i = 0; i < answer_count; i++) {
        if(!answers[i].function || strcmp(answers[i].function, name)) continue;
        if(first) {
            first->function = NULL;
            return;
        }
        first = &answers[i];
        *value = value_of(mjs, first->value);
        *takes = first->takes;
    }
}

static void call(struct mjs* mjs, int member) {
    mjs_val_t object = mjs_get_this(mjs);
    struct made* this = NULL;
    for(int i = 0; i < made_count; i++) {
        if(made[i].object == object) this = &made[i];
    }
    const struct class* class = this ? this->class : &classes[0];
    char name[64];
    snprintf(name, sizeof(name), "%s%s%s", class->name, this ? "." : "", class->members[member]);
    fprintf(stdout, "%u %s%s%s(", now, this ? this->name : "", this ? "." : "", class->members[member]);
    for(int i = 0; i < mjs_nargs(mjs); i++) {
        if(i) fputs(", ", stdout);
        show(mjs, mjs_arg(mjs, i), 0);
    }
    putchar(')');
    mjs_val_t value = MJS_UNDEFINED;
    unsigned takes = 0;
    if(!strcmp(name, "event_loop.run")) {
        putchar('\n');
        run_loop(mjs);
        mjs_return(mjs, MJS_UNDEFINED);
        return;
    }
    if(!act(mjs, this, name, &value, &takes)) answer(mjs, name, &value, &takes);
    if(value != MJS_UNDEFINED) {
        fputs(" = ", stdout);
        show(mjs, value, 0);
    }
    putchar('\n');
    if(takes) pass(takes);
    mjs_return(mjs, value);
}

static void print(struct mjs* mjs, const char* how) {
    char prefix[32];
    snprintf(prefix, sizeof(prefix), "%u %s ", now, how);
    write_arguments(mjs, prefix);
}

static void js_print(struct mjs* mjs) {
    print(mjs, ">");
}

static void js_log(struct mjs* mjs) {
    print(mjs, "[log]");
}

static void js_warn(struct mjs* mjs) {
    print(mjs, "[warn]");
}

static void js_error(struct mjs* mjs) {
    print(mjs, "[error]");
}

static void js_debug(struct mjs* mjs) {
    print(mjs, "[debug]");
}

// Reads a session, and gives the path of its script.
static const char* read_session(char* text) {
    const char* script = NULL;
    for(char* line = strtok(text, "\n"); line; line = strtok(NULL, "\n")) {
        char first[256], second[256];
        unsigned time;
        int value = 0;
        size_t length;
        if(sscanf(line, "script %255s", first) == 1) {
            char* bytes = read_file(first, &length);
            furi_check(bytes);
            const char* name = strrchr(first, '/');
            snprintf(second, sizeof(second), FOLDER "%s", name);
            struct file* file = add_file(second, bytes, length);
            if(!script) script = file->path;
        } else if(sscanf(line, "file %255s \"%n", first, &value) == 1 && value) {
            const char* rest = line + value;
            char* bytes = quoted(&rest, &length);
            add_file(first, bytes, length);
        } else if(sscanf(line, "answer %255s %u %n", first, &time, &value) == 2) {
            furi_check(answer_count < MOST);
            answers[answer_count++] = (struct answer){strdup(first), time, line + value};
        } else if(sscanf(line, "event %u %255s %n", &time, first, &value) == 2) {
            furi_check(event_count < MOST);
            events[event_count++] = (struct event){time, strdup(first), line + value};
        } else if(sscanf(line, "stop %u", &time) == 1) {
            stop = time;
        } else {
            furi_check(*line == '#');
        }
    }
    furi_check(script);
    return script;
}

const char* start_session(struct mjs* mjs, const char* path) {
    size_t length;
    char* text = read_file(path, &length);
    furi_check(text);
    const char* script = read_session(text);
    mjs_val_t global = mjs_get_global(mjs);
    mjs_val_t console = mjs_mk_object(mjs);
    add_members(mjs, global, &classes[0]);
    mjs_set(mjs, global, "__filename", ~0, mjs_mk_string(mjs, script, ~0, 1));
    mjs_set(mjs, global, "__dirname", ~0, mjs_mk_string(mjs, FOLDER, ~0, 1));
    mjs_set(mjs, global, "print", ~0, MJS_MK_FN(js_print));
    mjs_set(mjs, global, "console", ~0, console);
    mjs_set(mjs, console, "log", ~0, MJS_MK_FN(js_log));
    mjs_set(mjs, console, "warn", ~0, MJS_MK_FN(js_warn));
    mjs_set(mjs, console, "error", ~0, MJS_MK_FN(js_error));
    mjs_set(mjs, console, "debug", ~0, MJS_MK_FN(js_debug));
    return script;
}
