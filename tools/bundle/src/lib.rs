// SPDX-License-Identifier: GPL-3.0-only

//! The files of an update package, from what goes in them. The program of this crate builds that first.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use oxiflipper_rescue::{Crc, PAGE, Page, Program};
use oxiflipper_update::{LIST, Md5, header};

/// What a package can have. What is none of them is left out, and any mix is a package.
#[derive(Clone, Default)]
pub struct Parts {
    pub info: String,
    /// All of the flash from its start on, or nothing.
    pub image: Option<Vec<u8>>,
    pub updater: Vec<u8>,
    /// The files for the card, by their paths.
    pub resources: Option<BTreeMap<String, Vec<u8>>>,
    /// What is new, in English and in Portuguese.
    pub news: [Option<String>; 2],
    /// A slideshow, as Momentum's `slideshow.py` makes one.
    pub pictures: Option<Vec<u8>>,
    /// In seconds since 1970, for the list of those files.
    pub time: u64,
}

impl Parts {
    /// The files of the package, by their names.
    pub fn files(&self) -> BTreeMap<String, Vec<u8>> {
        let mut files = BTreeMap::from([("updater.bin".to_owned(), self.updater.clone())]);
        let (mut firmware, mut resources) = ("", "");
        if let Some(image) = &self.image {
            firmware = "firmware.dfu";
            files.insert(firmware.to_owned(), dfu(Page::START, image));
        }
        if let Some(entries) = &self.resources {
            resources = "resources.tar.gz";
            files.insert(resources.to_owned(), gzip(&archive(&listed(entries, self.time))));
        }
        for (name, text) in ["news.en.txt", "news.pt.txt"].into_iter().zip(&self.news) {
            files.extend(text.iter().map(|text| (name.to_owned(), text.clone().into_bytes())));
        }
        let mut pictures = "";
        if let Some(bytes) = &self.pictures {
            pictures = "splash.bin";
            files.insert(pictures.to_owned(), bytes.clone());
        }
        let sum = Crc::of(&self.updater).to_le_bytes().map(|byte| format!("{byte:02X}")).join(" ");
        let text = format!(
            "Filetype: Flipper firmware upgrade configuration\nVersion: 2\nInfo: {}\nTarget: 7\nLoader: updater.bin\n\
             Loader CRC: {sum}\nFirmware: {firmware}\nRadio: \nRadio address: 00 00 00 00\n\
             Radio version: 00 00 00 00 00 00\nRadio CRC: 00 00 00 00\nResources: {resources}\nSplashscreen: {pictures}\n",
            self.info
        );
        files.insert(oxiflipper_rescue::DESCRIPTION.to_owned(), text.into_bytes());
        files
    }
}

/// The resident part and the firmware as they are in the flash. The journal between them is as after an erase, so a
/// computer can write all of it at once.
///
/// # Panics
///
/// When the resident part takes more than its pages.
pub fn image(resident: &[u8], firmware: &[u8]) -> Vec<u8> {
    let room = Program::RESIDENT - Program::MARK;
    assert!(resident.len() <= room, "the resident part has {} bytes, and there is room for {room}", resident.len());
    let mut image = resident.to_vec();
    image.resize(room, 0xff);
    image.extend(Program::Resident.mark(&image));
    image.resize(usize::from(Page::FIRMWARE) * PAGE, 0xff);
    image.extend(firmware);
    image
}

/// The updater with its mark.
pub fn updater(program: &[u8]) -> Vec<u8> {
    let mut updater = program.to_vec();
    updater.extend(Program::Updater.mark(program));
    updater
}

/// A file as ST describes it, with one piece.
pub fn dfu(address: u32, bytes: &[u8]) -> Vec<u8> {
    let mut element = [address.to_le_bytes(), (bytes.len() as u32).to_le_bytes()].concat();
    element.extend(bytes);
    let mut name = b"Flipper Zero F7".to_vec();
    name.resize(255, 0);
    let mut target = b"Target\0".to_vec();
    target.extend(1_u32.to_le_bytes());
    target.extend(name);
    target.extend((element.len() as u32).to_le_bytes());
    target.extend(1_u32.to_le_bytes());
    target.extend(element);
    let mut file = b"DfuSe\x01".to_vec();
    file.extend((target.len() as u32 + 11).to_le_bytes());
    file.push(1);
    file.extend(target);
    file.extend([0xff, 0xff, 0x11, 0xdf, 0x83, 0x04, 0x1a, 0x01, b'U', b'F', b'D', 16]);
    let sum = !Crc::of(&file);
    file.extend(sum.to_le_bytes());
    file
}

/// The files with their list, and the folders that they are in. A folder has no bytes.
fn listed(files: &BTreeMap<String, Vec<u8>>, time: u64) -> Vec<(String, Option<Vec<u8>>)> {
    let mut entries = BTreeMap::new();
    for (name, bytes) in files {
        for (at, _) in name.match_indices('/') {
            entries.insert(name[..at].to_owned(), None);
        }
        entries.insert(name.clone(), Some(bytes.clone()));
    }
    let mut list = format!("V:0\nT:{time}\n");
    for (name, bytes) in &entries {
        // To write into a text cannot fail.
        _ = match bytes {
            None => writeln!(list, "D:{name}"),
            Some(bytes) => {
                let mut sum = Md5::new();
                sum.add(bytes);
                let sum: String = sum.sum().iter().map(|byte| format!("{byte:02x}")).collect();
                writeln!(list, "F:{sum}:{}:{name}", bytes.len())
            }
        };
    }
    let list = (LIST.to_owned(), Some(list.into_bytes()));
    [list].into_iter().chain(entries).collect()
}

/// # Panics
///
/// When a name is longer than 100 bytes, which is all that such an archive has room for.
pub fn archive(entries: &[(String, Option<Vec<u8>>)]) -> Vec<u8> {
    let mut archive = Vec::new();
    for (name, bytes) in entries {
        let size = bytes.as_ref().map(|bytes| bytes.len() as u64);
        archive.extend(header(name, size).unwrap_or_else(|| panic!("{name} is too long for an archive")));
        archive.extend(bytes.iter().flatten());
        archive.resize(archive.len().next_multiple_of(512), 0);
    }
    archive.resize(archive.len() + 1024, 0);
    archive
}

pub fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut file = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 2, 0xff];
    file.extend(miniz_oxide::deflate::compress_to_vec(bytes, 9));
    file.extend(Crc::of(bytes).to_le_bytes());
    file.extend((bytes.len() as u32).to_le_bytes());
    file
}
