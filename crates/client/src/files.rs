// SPDX-License-Identifier: GPL-3.0-only

//! What the program does by itself, with the old messages that every Flipper has: its files, and what it says of itself.

use std::iter;

use md5::{Digest as _, Md5};

use crate::{
    Device, Error, Problem,
    computer::{
        FilesDeleteResult, FilesFolderResult, FilesListResult, FilesMoveResult, FilesReadResult, FilesReplaceResult,
        FilesSpaceResult, FilesWriteResult, InfoResult, files_list_result, info_result, reply::Result as Done,
        request::Operation,
    },
    device::Session,
    keys::hex,
    oxi::problem::{Code, Retry},
    pb::main::Content,
    pb_storage::{
        DeleteRequest, File, InfoRequest, ListRequest, Md5sumRequest, MkdirRequest, ReadRequest, RenameRequest,
        StatRequest, WriteRequest, file::FileType,
    },
};

/// How much of a file goes in one message. Upstream takes no more.
const PART: usize = 512;
/// The most files, and the most bytes of a file, in one answer. The definitions say the same.
const MOST_FILES: usize = 200;
const MOST_BYTES: usize = 0x8000;
/// What a file is called until all of it is there.
const NOT_WHOLE: &str = ".part";
const CARD: &str = "/ext";

/// Whether a file may take the place of another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Save {
    New,
    Over,
}

impl Device {
    pub(crate) fn compute(&self, asked: Operation) -> Result<Done, Error> {
        Ok(match asked {
            Operation::Info(_) => {
                let info = self.session()?.info.clone();
                let entries = info.into_iter().map(|(key, value)| info_result::Entry { key, value }).collect();
                Done::Info(InfoResult { entries })
            }
            Operation::FilesList(asked) => {
                let files = self.list(&asked.path)?;
                let skip = asked.skip as usize;
                let part: Vec<_> = files.iter().skip(skip).take(MOST_FILES).cloned().collect();
                let has_more = files.len() > skip + part.len();
                Done::FilesList(FilesListResult { files: part, count: files.len() as u32, has_more })
            }
            Operation::FilesRead(asked) => Done::FilesRead(part_of(&self.read_file(&asked.path)?, asked.skip as usize)),
            Operation::FilesSpace(_) => Done::FilesSpace(self.space()?),
            Operation::FilesWrite(asked) => {
                let content = content(asked.text, asked.data)?;
                self.save(&asked.path, &content, Save::New)?;
                Done::FilesWrite(FilesWriteResult { size: content.len() as u32 })
            }
            Operation::FilesReplace(asked) => {
                let content = content(asked.text, asked.data)?;
                self.save(&asked.path, &content, Save::Over)?;
                Done::FilesReplace(FilesReplaceResult { size: content.len() as u32 })
            }
            Operation::FilesFolder(asked) => {
                self.change(|session| {
                    session.tell(Content::StorageMkdirRequest(MkdirRequest { path: asked.path.clone() }))
                })?;
                Done::FilesFolder(FilesFolderResult {})
            }
            Operation::FilesMove(asked) => {
                self.change(|session| {
                    // The card does not tell a large letter from a small one, so then it is the same file.
                    if asked.path.eq_ignore_ascii_case(&asked.to) {
                        return session.change_case(&asked.path, &asked.to);
                    }
                    if session.stat(&asked.to)?.is_some() {
                        return Err(Problem::new(Code::Exists, Retry::AfterChange).into());
                    }
                    session.rename(&asked.path, &asked.to)
                })?;
                Done::FilesMove(FilesMoveResult {})
            }
            Operation::FilesDelete(asked) => {
                self.change(|session| {
                    // Upstream says that it deleted what was never there.
                    if session.stat(&asked.path)?.is_none() {
                        return Err(Problem::new(Code::NotFound, Retry::AfterChange).into());
                    }
                    session.delete(&asked.path, asked.with_contents)
                })?;
                Done::FilesDelete(FilesDeleteResult {})
            }
            // It is not about a file, and `Device::run` does it.
            Operation::JobWait(_) => return Err(Problem::new(Code::Unsupported, Retry::Never).into()),
        })
    }

    pub(crate) fn delete(&self, path: &str) -> Result<(), Error> {
        self.change(|session| session.delete(path, false))
    }

    /// All that is in a folder, in the order of the names.
    pub fn list(&self, path: &str) -> Result<Vec<files_list_result::File>, Error> {
        let mut files = self.read(|session| session.list(path))?;
        files.sort_by_cached_key(|file| file.name.to_lowercase());
        Ok(files)
    }

    /// A whole file.
    pub fn read_file(&self, path: &str) -> Result<Vec<u8>, Error> {
        self.read(|session| {
            let mut content = Vec::new();
            let asked = ReadRequest { path: path.into() };
            session.ask_old([Content::StorageReadRequest(asked)], |said| {
                if let Content::StorageReadResponse(said) = said {
                    content.extend(said.file.unwrap_or_default().data);
                }
            })?;
            Ok(content)
        })
    }

    /// Saves a whole file. It has another name until the device has all of it and it is the same, so a connection that is
    /// lost halfway leaves the old one as it was.
    pub fn save(&self, path: &str, content: &[u8], save: Save) -> Result<(), Error> {
        self.change(|session| {
            let old = session.stat(path)?;
            let is_folder = old.as_ref().is_some_and(|old| old.r#type() == FileType::Dir);
            if is_folder || (old.is_some() && save == Save::New) {
                let detail = is_folder.then_some("There is a folder with that name.");
                return Err(Problem { detail, ..Problem::new(Code::Exists, Retry::AfterChange) }.into());
            }
            let new = session.free_name(path)?;
            let saved = session.write_whole(&new, content).and_then(|()| session.rename(&new, path));
            saved.map_err(|error| session.clean_up(path, old.is_some(), &new, error))
        })
    }

    /// Whether this very file is there already.
    pub fn has(&self, path: &str, content: &[u8]) -> Result<bool, Error> {
        self.read(|session| {
            let there = session.stat(path)?.filter(|there| there.r#type() == FileType::File);
            let is_as_long = there.is_some_and(|there| there.size as usize == content.len());
            Ok(is_as_long && session.md5(path)? == hex(&Md5::digest(content)))
        })
    }

    /// Whether something has this name.
    pub fn is_there(&self, path: &str) -> Result<bool, Error> {
        self.read(|session| session.stat(path)).map(|there| there.is_some())
    }

    /// Makes a folder under "/ext", and those that it is in. One that is there stays as it is.
    pub fn make_folder(&self, path: &str) -> Result<(), Error> {
        let above = path.match_indices('/').map(|(at, _)| &path[..at]).filter(|above| above.len() > CARD.len());
        self.change(|session| {
            for folder in above.chain([path]) {
                let asked = MkdirRequest { path: folder.into() };
                match session.tell(Content::StorageMkdirRequest(asked)) {
                    Err(error) if !error.is(Code::Exists) => return Err(error),
                    _ => {}
                }
            }
            Ok(())
        })
    }

    fn space(&self) -> Result<FilesSpaceResult, Error> {
        self.read(|session| {
            let mut space = FilesSpaceResult::default();
            let asked = InfoRequest { path: CARD.into() };
            session.ask_old([Content::StorageInfoRequest(asked)], |said| {
                if let Content::StorageInfoResponse(said) = said {
                    let kib = |bytes: u64| u32::try_from(bytes / 1024).unwrap_or(u32::MAX);
                    space = FilesSpaceResult { total_kib: kib(said.total_space), free_kib: kib(said.free_space) };
                }
            })?;
            Ok(space)
        })
    }
}

impl Session {
    fn tell(&self, asked: Content) -> Result<(), Error> {
        self.ask_old([asked], |_| {})
    }

    fn list(&self, path: &str) -> Result<Vec<files_list_result::File>, Error> {
        let mut files = Vec::new();
        let asked = ListRequest { path: path.into(), ..Default::default() };
        self.ask_old([Content::StorageListRequest(asked)], |said| {
            if let Content::StorageListResponse(said) = said {
                files.extend(said.file.into_iter().map(|file| files_list_result::File {
                    is_folder: file.r#type() == FileType::Dir,
                    name: file.name,
                    size: file.size,
                }));
            }
        })?;
        Ok(files)
    }

    /// Gives something the same name with other large and small letters.
    fn change_case(&self, path: &str, to: &str) -> Result<(), Error> {
        let (folder, name) = to.rsplit_once('/').unwrap_or_default();
        if path != to && path.ends_with(&format!("/{name}")) {
            let detail = "It is in that folder already. To change the large and small letters of a folder, move the \
                          folder itself.";
            return Err(Problem::invalid(detail).into());
        }
        // Momentum changes nothing. It says that a file was renamed, and that a folder has a wrong name.
        match self.rename(path, to) {
            Err(error) if !error.is(Code::Invalid) => return Err(error),
            _ if self.list(folder)?.iter().any(|file| file.name == name) => return Ok(()),
            _ => {}
        }
        // So it has another name in between.
        let between = self.free_name(to)?;
        self.rename(path, &between)?;
        self.rename(&between, to).map_err(|error| {
            // Nobody asked for this name. When it cannot go back either, the first reason is still the one that counts.
            if error.is(Code::StoppedByPerson) || self.rename(&between, path).is_err() {
                let detail = "It has \".part\" at the end of its name now, as the second step of the move did not work. \
                              Move it to the name that it should have.";
                return Problem { detail: Some(detail), ..Problem::new(Code::Failed, Retry::AfterChange) }.into();
            }
            error
        })
    }

    /// A name beside a file that nothing has yet.
    fn free_name(&self, path: &str) -> Result<String, Error> {
        let mut name = format!("{path}{NOT_WHOLE}");
        let mut number = 1;
        while self.stat(&name)?.is_some() {
            number += 1;
            name = format!("{path}{NOT_WHOLE}{number}");
        }
        Ok(name)
    }

    fn write_whole(&self, path: &str, content: &[u8]) -> Result<(), Error> {
        self.write(path, content)?;
        if self.md5(path)? == hex(&Md5::digest(content)) {
            return Ok(());
        }
        let detail = "What the Flipper saved is not what was sent. Its SD card may be broken.";
        Err(Problem { detail: Some(detail), ..Problem::new(Code::Failed, Retry::Later) }.into())
    }

    /// Takes away what a save that failed left, and gives the reason to tell. After Back it does nothing more: the person
    /// said so, and the device may be free again already.
    fn clean_up(&self, path: &str, had_old: bool, new: &str, error: Error) -> Error {
        if error.is(Code::StoppedByPerson) {
            return error;
        }
        match self.stat(path) {
            // Momentum deletes the old one before it renames the new one, so this can be all that is left.
            Ok(None) if had_old => {
                let detail = "The old file is gone, and the new one stayed beside its place, with \".part\" at the end of \
                              its name. Move it.";
                Problem { detail: Some(detail), ..Problem::new(Code::Failed, Retry::AfterChange) }.into()
            }
            Ok(_) => {
                // If this does not work either, the first reason is still the one that counts.
                let _ = self.delete(new, false);
                error
            }
            Err(_) => error,
        }
    }

    /// None when there is nothing with this name.
    fn stat(&self, path: &str) -> Result<Option<File>, Error> {
        let mut found = None;
        let asked = Content::StorageStatRequest(StatRequest { path: path.into() });
        let done = self.ask_old([asked], |said| {
            if let Content::StorageStatResponse(said) = said {
                found = said.file;
            }
        });
        match done {
            Err(error) if error.is(Code::NotFound) => Ok(None),
            done => done.map(|()| Some(found.unwrap_or_default())),
        }
    }

    fn write(&self, path: &str, content: &[u8]) -> Result<(), Error> {
        // An empty file has one part too.
        let parts = content.chunks(PART).chain(iter::once(content).filter(|content| content.is_empty()));
        let parts = parts.map(|data| {
            let file = Some(File { data: data.to_vec(), ..Default::default() });
            Content::StorageWriteRequest(WriteRequest { path: path.into(), file })
        });
        self.ask_old(parts, |_| {})
    }

    fn md5(&self, path: &str) -> Result<String, Error> {
        let mut sum = String::new();
        let asked = Content::StorageMd5sumRequest(Md5sumRequest { path: path.into() });
        self.ask_old([asked], |said| {
            if let Content::StorageMd5sumResponse(said) = said {
                sum = said.md5sum.to_lowercase();
            }
        })?;
        Ok(sum)
    }

    fn rename(&self, path: &str, to: &str) -> Result<(), Error> {
        self.tell(Content::StorageRenameRequest(RenameRequest { old_path: path.into(), new_path: to.into() }))
    }

    fn delete(&self, path: &str, recursive: bool) -> Result<(), Error> {
        self.tell(Content::StorageDeleteRequest(DeleteRequest { path: path.into(), recursive }))
    }
}

fn content(text: String, data: Vec<u8>) -> Result<Vec<u8>, Error> {
    match (text.is_empty(), data.is_empty()) {
        (false, false) => Err(Problem::invalid("Give `text` or `data`, and not both.").into()),
        (false, true) => Ok(text.into_bytes()),
        _ => Ok(data),
    }
}

/// As much as fits in one answer, cut between two letters.
fn part_of(file: &[u8], skip: usize) -> FilesReadResult {
    let rest = file.get(skip..).unwrap_or_default();
    let part = &rest[..rest.len().min(MOST_BYTES)];
    let text = match str::from_utf8(part) {
        Ok(text) => Some(text),
        // The last letter goes on in the next part.
        Err(error) if error.error_len().is_none() && part.len() < rest.len() => {
            str::from_utf8(&part[..error.valid_up_to()]).ok()
        }
        Err(_) => None,
    };
    let text = text.filter(|text| !text.contains('\0'));
    let next = skip + text.map_or(part.len(), str::len);
    FilesReadResult {
        text: text.unwrap_or_default().to_owned(),
        data: if text.is_some() { Vec::new() } else { part.to_vec() },
        is_text: text.is_some(),
        size: file.len() as u32,
        has_more: next < file.len(),
        next: next as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_comes_back_whole_when_its_parts_are_put_together() {
        // A letter of three bytes, so that a part never ends where one does.
        let file = "\u{20ac}".repeat(MOST_BYTES);
        let (mut whole, mut skip) = (String::new(), 0);
        loop {
            let part = part_of(file.as_bytes(), skip);
            assert!(part.is_text && part.text.len() <= MOST_BYTES);
            whole += &part.text;
            skip = part.next as usize;
            if !part.has_more {
                break;
            }
        }
        assert!(whole == file);
        assert!(!part_of(b"\x00\xff", 0).is_text);
    }
}
