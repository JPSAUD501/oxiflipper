// SPDX-License-Identifier: GPL-3.0-only

// Runs an app of Momentum's whole, from the outside: files, keys and time go in, and what it draws, plays and saves comes
// out. Nothing here knows what is inside the app. It takes one instruction from each line, until there is no more:
//
//   file PATH "TEXT"    puts a file on the card, before the app starts
//   wait N              N turns in which no key says anything
//   press KEY           what a key says, one in a turn. So do long, repeat, release and short
//   picture             writes down all that is drawn in the next turn
//   show PATH           writes down a file, if it is there
//
// A turn is one time that the app looks for a key, and each answer begins with the turn that it is from. `at` has the discs
// that the app draws before anything else in a turn, in the order in which they come: the middle and the size of each, as
// the numbers are before the app rounds them to dots.

#include <iostream>
#include <map>
#include <sstream>
#include <string>
#include <vector>

extern "C" int32_t APP(void* context);

struct FuriString {
    std::string text;
};
struct File {
    const std::string* bytes;
};
struct DirWalk {
    std::vector<std::string> paths;
    size_t next;
};

static std::map<std::string, std::string> card;
static uint32_t now, looks, turn, waiting;
static bool is_changed, is_pictured;
static ViewPortDrawCallback draw;
static void* draw_context;

static std::string quote(const std::string& text) {
    std::string quoted = "\"";
    for (unsigned char letter : text) {
        char escaped[5];
        if (letter == '\n') {
            quoted += "\\n";
        } else if (letter == '"' || letter == '\\') {
            (quoted += '\\') += letter;
        } else if (letter >= ' ' && letter <= '~') {
            quoted += letter;
        } else {
            snprintf(escaped, sizeof escaped, "\\x%02X", letter);
            quoted += escaped;
        }
    }
    return quoted + '"';
}

static std::string unquote(const std::string& text) {
    std::string bytes;
    for (size_t at = 1; at + 1 < text.size(); at++) {
        if (text[at] != '\\') {
            bytes += text[at];
        } else if (text[++at] == 'x') {
            bytes += char(std::stoi(text.substr(at + 1, 2), nullptr, 16));
            at += 2;
        } else {
            bytes += text[at] == 'n' ? '\n' : text[at];
        }
    }
    return bytes;
}

static std::vector<float> rounded;
static std::string positions;
static bool are_first;

static void drawn(const char* format, ...) {
    if (is_pictured) {
        va_list values;
        va_start(values, format);
        printf("%u drawn ", turn);
        vprintf(format, values);
        printf("\n");
        va_end(values);
    }
}

static int notify(const char* how, const NotificationSequence* sequence) {
    int wait = 0;
    printf("%u %s", turn, how);
    for (size_t at = 0; (*sequence)[at]; at++) {
        printf(" %s", (*sequence)[at]->name);
        wait += (*sequence)[at]->wait;
    }
    printf("\n");
    return wait;
}

extern "C" {
// Time goes on while the app waits for a key, and when it does nothing but look at the clock.
uint32_t furi_get_tick(void) {
    if (++looks == 100) {
        looks = 0;
        now++;
    }
    return now;
}

FuriStatus furi_message_queue_get(FuriMessageQueue*, void* message, uint32_t timeout) {
    static const std::map<std::string, InputType> types = {
        {"press", InputTypePress}, {"release", InputTypeRelease}, {"short", InputTypeShort},
        {"long", InputTypeLong},   {"repeat", InputTypeRepeat},
    };
    static const std::map<std::string, InputKey> keys = {
        {"up", InputKeyUp},     {"down", InputKeyDown}, {"right", InputKeyRight},
        {"left", InputKeyLeft}, {"ok", InputKeyOk},     {"back", InputKeyBack},
    };
    looks = 0;
    turn++;
    while (!waiting) {
        std::string line, what, which;
        if (!std::getline(std::cin, line)) {
            fflush(stdout);
            _Exit(0);
        }
        std::istringstream words(line);
        words >> what >> which;
        if (what == "wait") {
            waiting = std::stoi(which);
        } else if (what == "picture") {
            is_pictured = true;
        } else if (what == "show") {
            printf("%u file %s\n", turn - 1, card.count(which) ? quote(card[which]).c_str() : "none");
        } else {
            *static_cast<InputEvent*>(message) = {turn, keys.at(which), types.at(what)};
            return FuriStatusOk;
        }
    }
    waiting--;
    now += timeout;
    return FuriStatusErrorTimeout;
}

// The app rounds a place to dots just before it draws there.
float __real_roundf(float number);
float __wrap_roundf(float number) {
    rounded.push_back(number);
    return __real_roundf(number);
}

FuriStatus furi_mutex_release(FuriMutex*) {
    looks = 0;
    if (is_changed) {
        is_changed = false;
        are_first = true;
        positions = "";
        rounded.clear();
        draw(nullptr, draw_context);
        is_pictured = false;
        if (!positions.empty()) {
            printf("%u at%s\n", turn, positions.c_str());
        }
    }
    return FuriStatusOk;
}

void canvas_set_color(Canvas*, Color color) {
    drawn(color == ColorWhite ? "white" : "black");
}
void canvas_set_font(Canvas*, Font) {
}
void canvas_set_custom_u8g2_font(Canvas*, const uint8_t*) {
}
uint16_t canvas_string_width(Canvas*, const char* text) {
    // The only font that an app asked this of so far has digits of three dots, with one after each.
    return strlen(text) * 4;
}
void canvas_draw_str_aligned(Canvas*, int32_t x, int32_t y, Align across, Align down, const char* text) {
    static const char* names[] = {"left", "right", "top", "bottom", "middle"};
    static std::string number;
    drawn("text %d %d %s %s %s", (int)x, (int)y, names[across], names[down], quote(text).c_str());
    if (across == AlignRight && number != text) {
        number = text;
        printf("%u number %s\n", turn, text);
    }
}
void canvas_draw_icon(Canvas*, int32_t x, int32_t y, const Icon* icon) {
    drawn("icon %d %d %s", (int)x, (int)y, icon->name);
}
void canvas_draw_dot(Canvas*, int32_t x, int32_t y) {
    are_first = false;
    drawn("dot %d %d", (int)x, (int)y);
}
void canvas_draw_line(Canvas*, int32_t x1, int32_t y1, int32_t x2, int32_t y2) {
    are_first = false;
    drawn("line %d %d %d %d", (int)x1, (int)y1, (int)x2, (int)y2);
}
void canvas_draw_box(Canvas*, int32_t x, int32_t y, size_t width, size_t height) {
    are_first = false;
    drawn("box %d %d %zu %zu", (int)x, (int)y, width, height);
}
void canvas_draw_circle(Canvas*, int32_t x, int32_t y, size_t radius) {
    are_first = false;
    drawn("circle %d %d %zu", (int)x, (int)y, radius);
}
void canvas_draw_disc(Canvas*, int32_t x, int32_t y, size_t radius) {
    drawn("disc %d %d %zu", (int)x, (int)y, radius);
    if (are_first && rounded.size() == 3) {
        // GCC works them out from the last one to the first.
        furi_check(__real_roundf(rounded[2]) == x && __real_roundf(rounded[1]) == y && __real_roundf(rounded[0]) == radius);
        std::ostringstream place;
        place.precision(8);
        place << ' ' << rounded[2] << ' ' << rounded[1] << ' ' << rounded[0];
        positions += place.str();
    }
    rounded.clear();
}
void canvas_draw_triangle(Canvas*, int32_t x, int32_t y, size_t base, size_t height, CanvasDirection) {
    are_first = false;
    drawn("triangle %d %d %zu %zu", (int)x, (int)y, base, height);
}
ViewPort* view_port_alloc(void) {
    return nullptr;
}
void view_port_free(ViewPort*) {
}
void view_port_enabled_set(ViewPort*, bool) {
}
void view_port_set_orientation(ViewPort*, ViewPortOrientation) {
}
void view_port_draw_callback_set(ViewPort*, ViewPortDrawCallback callback, void* context) {
    draw = callback;
    draw_context = context;
}
void view_port_input_callback_set(ViewPort*, ViewPortInputCallback, void*) {
}
void view_port_update(ViewPort*) {
    is_changed = true;
}
void gui_add_view_port(Gui*, ViewPort*, GuiLayer) {
}
void gui_remove_view_port(Gui*, ViewPort*) {
}

#define DEFINE(name, wait) const NotificationMessage message_##name = {#name, wait};
MESSAGES(DEFINE)
const NotificationSequence sequence_display_backlight_enforce_on = {&message_display_backlight_enforce_on, nullptr};
const NotificationSequence sequence_display_backlight_enforce_auto = {&message_display_backlight_enforce_auto, nullptr};
const NotificationSequence sequence_reset_rgb = {&message_red_0, &message_green_0, &message_blue_0, nullptr};

void notification_message(NotificationApp*, const NotificationSequence* sequence) {
    notify("signal", sequence);
}
void notification_message_block(NotificationApp*, const NotificationSequence* sequence) {
    now += notify("waits-for", sequence);
}

FuriMutex* furi_mutex_alloc(FuriMutexType) {
    static char mutex;
    return reinterpret_cast<FuriMutex*>(&mutex);
}
void furi_mutex_free(FuriMutex*) {
}
FuriStatus furi_mutex_acquire(FuriMutex*, uint32_t) {
    return FuriStatusOk;
}
FuriMessageQueue* furi_message_queue_alloc(uint32_t, uint32_t) {
    return nullptr;
}
void furi_message_queue_free(FuriMessageQueue*) {
}
FuriStatus furi_message_queue_put(FuriMessageQueue*, const void*, uint32_t) {
    return FuriStatusOk;
}
void furi_timer_set_thread_priority(FuriTimerThreadPriority) {
}
void* furi_record_open(const char*) {
    return nullptr;
}
void furi_record_close(const char*) {
}

FuriString* furi_string_alloc(void) {
    return new FuriString;
}
FuriString* furi_string_alloc_set_str(const char* text) {
    return new FuriString{text};
}
FuriString* furi_string_alloc_vprintf(const char* format, va_list values) {
    char text[512];
    vsnprintf(text, sizeof text, format, values);
    return new FuriString{text};
}
void furi_string_free(FuriString* string) {
    delete string;
}
void furi_string_reset(FuriString* string) {
    string->text.clear();
}
void furi_string_cat_str(FuriString* string, const char* text) {
    string->text += text;
}
void furi_string_push_back(FuriString* string, char letter) {
    string->text += letter;
}
void furi_string_left(FuriString* string, size_t count) {
    string->text = string->text.substr(0, count);
}
void furi_string_right(FuriString* string, size_t from) {
    string->text = string->text.substr(MIN(from, string->text.size()));
}
void furi_string_replace_at(FuriString* string, size_t at, size_t count, const char* text) {
    string->text.replace(at, count, text);
}
void furi_string_set_char(FuriString* string, size_t at, char letter) {
    string->text.at(at) = letter;
}
int furi_string_printf(FuriString* string, const char* format, ...) {
    char text[512];
    va_list values;
    va_start(values, format);
    int size = vsnprintf(text, sizeof text, format, values);
    va_end(values);
    string->text = text;
    return size;
}
int furi_string_cmp_str(const FuriString* string, const char* text) {
    return string->text.compare(text);
}
int furi_string_cmpi_str(const FuriString* string, const char* text) {
    return strcasecmp(string->text.c_str(), text);
}
size_t furi_string_size(const FuriString* string) {
    return string->text.size();
}
char furi_string_get_char(const FuriString* string, size_t at) {
    return at < string->text.size() ? string->text[at] : 0;
}
const char* furi_string_get_cstr(const FuriString* string) {
    return string->text.c_str();
}

File* storage_file_alloc(Storage*) {
    return new File{};
}
void storage_file_free(File* file) {
    delete file;
}
bool storage_file_open(File* file, const char* path, FS_AccessMode, FS_OpenMode) {
    file->bytes = card.count(path) ? &card[path] : nullptr;
    return file->bytes;
}
size_t storage_file_read(File* file, void* bytes, size_t size) {
    return file->bytes->copy(static_cast<char*>(bytes), size);
}
uint64_t storage_file_size(File* file) {
    return file->bytes->size();
}
FS_Error storage_common_stat(Storage*, const char* path, FileInfo* info) {
    if (!card.count(path)) {
        return FSE_NOT_EXIST;
    }
    *info = {0, card[path].size()};
    return FSE_OK;
}

DirWalk* dir_walk_alloc(Storage*) {
    return new DirWalk{};
}
void dir_walk_free(DirWalk* walk) {
    delete walk;
}
void dir_walk_set_recursive(DirWalk*, bool is_recursive) {
    furi_check(!is_recursive);
}
bool dir_walk_open(DirWalk* walk, const char* path) {
    std::string folder = std::string(path) + '/';
    for (const auto& [name, bytes] : card) {
        if (name.rfind(folder, 0) == 0 && name.find('/', folder.size()) == std::string::npos) {
            // Backwards, so that an order is the app's own and not from here.
            walk->paths.insert(walk->paths.begin(), name);
        }
    }
    return !walk->paths.empty();
}
DirWalkResult dir_walk_read(DirWalk* walk, FuriString* path, FileInfo*) {
    if (walk->next == walk->paths.size()) {
        return DirWalkLast;
    }
    path->text = walk->paths[walk->next++];
    return DirWalkOK;
}
void path_extract_extension(FuriString* path, char* extension, size_t room) {
    size_t dot = path->text.rfind('.');
    if (dot != std::string::npos && path->text.rfind('/') < dot) {
        snprintf(extension, room, "%s", path->text.c_str() + dot);
    }
}
void path_extract_filename_no_ext(const char* path, FuriString* name) {
    std::string text = path;
    size_t start = text.rfind('/') + 1;
    name->text = text.substr(start, text.rfind('.') - start);
}

// Momentum's own reader and writer of settings works on these, over its text in memory.
typedef struct Stream Stream;
Stream* string_stream_alloc(void);
void stream_clean(Stream* stream);
bool stream_rewind(Stream* stream);
size_t stream_size(Stream* stream);
size_t stream_write(Stream* stream, const uint8_t* bytes, size_t size);
size_t stream_read(Stream* stream, uint8_t* bytes, size_t size);
static std::string saves_to;

Stream* file_stream_alloc(Storage*) {
    return string_stream_alloc();
}
Stream* buffered_file_stream_alloc(Storage*) {
    return string_stream_alloc();
}
bool file_stream_open(Stream* stream, const char* path, FS_AccessMode, FS_OpenMode mode) {
    stream_clean(stream);
    saves_to = mode == FSOM_CREATE_ALWAYS ? path : "";
    if (saves_to.empty()) {
        if (!card.count(path)) {
            return false;
        }
        stream_write(stream, reinterpret_cast<const uint8_t*>(card[path].data()), card[path].size());
        stream_rewind(stream);
    }
    return true;
}
bool file_stream_close(Stream* stream) {
    if (!saves_to.empty()) {
        std::string& bytes = card[saves_to];
        bytes.resize(stream_size(stream));
        stream_rewind(stream);
        stream_read(stream, reinterpret_cast<uint8_t*>(bytes.data()), bytes.size());
    }
    return true;
}
bool buffered_file_stream_open(Stream* stream, const char* path, FS_AccessMode access, FS_OpenMode mode) {
    return file_stream_open(stream, path, access, mode);
}
bool buffered_file_stream_close(Stream* stream) {
    return file_stream_close(stream);
}
FS_Error file_stream_get_error(Stream*) {
    return FSE_OK;
}
}

// The heap of the Flipper gives memory that is all zero.
void* operator new(size_t size) {
    return calloc(1, size);
}

int main(void) {
    std::string line;
    while (std::cin.peek() == 'f' && std::getline(std::cin, line)) {
        size_t path = line.find(' ') + 1, text = line.find(" \"", path);
        card[line.substr(path, text - path)] = unquote(line.substr(text + 1));
    }
    APP(nullptr);
    printf("%u closed\n", turn);
    return 0;
}
