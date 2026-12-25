// SPDX-License-Identifier: GPL-3.0-only
//
// Reads a file of Tasks from the input, and writes the name and the description of each task as the display shows them,
// which is up to the first zero, and then the file that Tasks makes of what it read.

#include <cstdio>
#include <iostream>
#include <iterator>
#include <string>
#include <utility>
#include <vector>

namespace UFZ {
struct File {
    mutable std::string text;

    size_t size() const {
        return text.size();
    }
    size_t read(void* into, size_t room) const {
        return text.copy(static_cast<char*>(into), room);
    }
    size_t write(const void* from, size_t count) const {
        text.append(static_cast<const char*>(from), count);
        return count;
    }
};
}

namespace FTasks {
inline constexpr const char* newLine = "\n";
typedef std::vector<std::pair<std::string, std::string>> NoteContainer;
struct Data {
    static void writeContainerString(const NoteContainer&, const UFZ::File&) noexcept;
    static void readContainerString(NoteContainer&, const UFZ::File&) noexcept;
};
}

#include "lists.inc"

static void show(const char* key, const std::string& text) {
    std::printf("%s: \"", key);
    for(unsigned char letter : text) {
        if(letter == '\n') std::printf("\\n");
        else if(letter < 0x20) std::printf("\\x%02x", letter);
        else std::putchar(letter);
    }
    std::printf("\"\n");
}

int main() {
    UFZ::File file{std::string(std::istreambuf_iterator<char>(std::cin), {})};
    FTasks::NoteContainer tasks;
    FTasks::Data::readContainerString(tasks, file);
    for(const auto& task : tasks) {
        show("name", task.first.c_str());
        show("about", task.second.c_str());
    }
    UFZ::File back;
    FTasks::Data::writeContainerString(tasks, back);
    show("back", back.text);
}
