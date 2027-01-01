// SPDX-License-Identifier: GPL-3.0-only

//! The commands about the device and its files, which come and go as those of the areas do.

use crate::bench::Bench;

#[test]
fn a_script_brings_the_commands_of_the_files_once() {
    let mut bench = Bench::new();
    bench.send(b"storage mkdir /ext/one\rstorage mkdir /ext/one/two\rstorage list /ext/one\r");
    bench.wait(200);
    let said = bench.says();
    assert!(said.contains("\t[D] two\r\n"), "{said}");
    assert_eq!(bench.room.brought.get(), 1);
    // Their memory goes back once nothing follows, and the next line brings them again.
    bench.wait(1_000);
    assert!(bench.ask("storage list /ext/one").contains("\t[D] two\r\n"));
    assert_eq!(bench.room.brought.get(), 2);
}

#[test]
fn commands_of_another_file_take_the_place_of_those_that_stayed() {
    let mut bench = Bench::new();
    bench.send(b"storage stat /ext\ruptime\rstorage stat /ext\r");
    bench.wait(200);
    let said = bench.says();
    assert!(said.contains("Uptime: "), "{said}");
    assert_eq!(said.matches("Storage, ").count(), 2, "{said}");
    assert_eq!(bench.room.brought.get(), 3);
}

/// It is longer than what goes over at once.
#[test]
fn all_that_storage_can_do_is_said() {
    let said = Bench::new().ask("storage");
    assert!(said.starts_with("Usage:\r\n"), "{said}");
    assert!(said.contains("\tformat"), "{said}");
    assert!(said.ends_with("\r\n\r\n>: "), "{said}");
}
