// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_archive::WINDOW;
use oxiflipper_files::Reader;
use oxiflipper_rescue::{Crc, Options, PAGE, Package, PackageReader, Page, Path, Program, Vectors};
use oxiflipper_storage::{Blocks, Storage};

use crate::{Event, Image, LIST, Part, Problem, Reason, Sink, Step, Workspace, read_archive};

/// What the device says about itself.
#[derive(Clone, Copy, Debug)]
pub struct Device {
    /// The model that is in its one-time memory. A device without one has 0 and takes a package for any.
    pub target: u32,
    /// The number after the last page that is ours: where its radio stack starts.
    pub end: u8,
    /// The option bytes, only to compare them.
    pub options: [u8; 128],
    /// Which radio stack the second core says it has, as [`Radio::version`](oxiflipper_rescue::Radio::version) counts.
    /// None when nobody asked it, as in the updater, which never starts it.
    pub radio: Option<[u8; 6]>,
}

/// A package that can be installed: every byte of it was read.
#[derive(Clone, Copy, Debug)]
pub struct Checked {
    pub package: Package,
    /// The path to its folder, with the last `/`.
    pub folder: Path,
    pub image: Option<Image>,
    /// It is of ours, with the part that always stays. Any other firmware gets the flash for itself.
    pub is_ours: bool,
    /// How many bytes its files need on the card.
    pub room: u64,
    /// The option bytes are not as the package expects. It is told, and changes nothing.
    pub has_other_options: bool,
    /// It brings another radio stack than the one that is there, as far as [`Device::radio`] says. It is told, and
    /// changes nothing.
    pub has_other_radio: bool,
}

impl Checked {
    pub fn path(&self, name: &str) -> Result<Path, Reason> {
        Path::of(&[&self.folder, name]).ok_or(Reason::NotWhole)
    }
}

/// Reads all of a package, from the path of its description, and says why it cannot be installed. Nothing is written,
/// neither to the card nor to the flash.
pub async fn check<B: Blocks>(
    files: &mut Storage<B>,
    path: &str,
    device: &Device,
    work: &mut Workspace,
) -> Result<Checked, Problem> {
    let unread = |reason| Step::Package.problem(reason).with(Part::Description);
    let (folder, _) = path.rsplit_once('/').unwrap_or_default();
    let folder = Path::of(&[folder, if folder.is_empty() { "" } else { "/" }]).ok_or(unread(Reason::NotWhole))?;
    let (package, has_other_options) = describe(files, path, device, work).await.map_err(unread)?;
    if device.target != 0 && package.target != device.target {
        return Err(unread(Reason::OtherModel(package.target)));
    }
    let has_other_radio =
        !package.radio.file.is_empty() && device.radio.is_some_and(|there| there != package.radio.version);
    let mut checked =
        Checked { package, folder, image: None, is_ours: true, room: 0, has_other_options, has_other_radio };

    let failed = |part| move |reason| Step::Check.problem(reason).with(part);
    checked.sum(files, &package.loader, package.loader_sum, work).await.map_err(failed(Part::Loader))?;
    if !package.firmware.is_empty() {
        checked.read_firmware(files, device, work).await.map_err(failed(Part::Firmware))?;
    }
    if !package.radio.file.is_empty() {
        checked.sum(files, &package.radio.file, package.radio.sum, work).await.map_err(failed(Part::Radio))?;
    }
    if !package.resources.is_empty() {
        checked.read_resources(files, work).await.map_err(failed(Part::Resources))?;
    }
    Ok(checked)
}

/// Also whether it expects other option bytes than those of the device.
async fn describe<B: Blocks>(
    files: &mut Storage<B>,
    path: &str,
    device: &Device,
    work: &mut Workspace,
) -> Result<(Package, bool), Reason> {
    let mut file = files.open(path).await.map_err(Reason::reading)?;
    let (mut reader, mut at) = (PackageReader::new(), 0);
    loop {
        let count = files.read(&mut file, at, &mut work.input).await.map_err(Reason::reading)?;
        if count == 0 {
            let package = reader.finish()?;
            return Ok((package, reader.options().is_some_and(|options| !fits(options, &device.options))));
        }
        reader.read(&work.input[..count])?;
        at += count as u64;
    }
}

/// Whether the option bytes are as a package expects, in the bits that it cares about.
fn fits(expected: &Options, there: &[u8; 128]) -> bool {
    let mut bytes = expected.reference.iter().zip(&expected.compared).zip(there);
    bytes.all(|((reference, mask), there)| reference & mask == there & mask)
}

impl Checked {
    async fn sum<B: Blocks>(
        &self,
        files: &mut Storage<B>,
        name: &str,
        expected: u32,
        work: &mut Workspace,
    ) -> Result<(), Reason> {
        let mut file = files.open(&self.path(name)?).await.map_err(Reason::reading)?;
        let (mut sum, mut at) = (Crc::new(), 0);
        loop {
            let count = files.read(&mut file, at, &mut work.input).await.map_err(Reason::reading)?;
            if count == 0 {
                break;
            }
            sum.add(&work.input[..count]);
            at += count as u64;
        }
        if at > 0 && sum.sum() == expected { Ok(()) } else { Err(Reason::Damaged) }
    }

    async fn read_firmware<B: Blocks>(
        &mut self,
        files: &mut Storage<B>,
        device: &Device,
        work: &mut Workspace,
    ) -> Result<(), Reason> {
        let mut file = files.open(&self.path(&self.package.firmware)?).await.map_err(Reason::reading)?;
        let image = Image::read(files, &mut file, device.end, work).await?;
        // From its first page on, a firmware has to be whole. One that leaves a page out would keep that of another.
        let resident = Program::RESIDENT / PAGE;
        const { assert!(Program::RESIDENT <= WINDOW) };
        for page in Page::span(0..image.end()) {
            if !image.page(files, &mut file, page, &mut work.page).await? {
                return Err(Reason::NotWhole);
            }
            let number = usize::from(page.number());
            if let Some(there) = work.memory.window().as_chunks_mut::<PAGE>().0.get_mut(number)
                && number < resident
            {
                *there = work.page;
            }
            if number == 0 && !starts_well(&work.page, page, image.end()) {
                return Err(Reason::Damaged);
            }
            if number + 1 == resident {
                self.is_ours = Program::Resident.is(&work.memory.window()[..Program::RESIDENT]);
                // Another firmware takes all of the flash. Ours keeps the theme and the store there.
                if self.is_ours && image.end() > Page::THEME.start {
                    return Err(Reason::Outside);
                }
            }
            if page.number() == Page::FIRMWARE && self.is_ours && !starts_well(&work.page, page, image.end()) {
                return Err(Reason::Damaged);
            }
        }
        // Less than the resident part alone, or that part and nothing to start.
        if image.end() <= Page::FIRMWARE {
            return Err(Reason::NotWhole);
        }
        // What is behind a firmware of ours stays as it is.
        if self.is_ours && image.end() > Page::THEME.start {
            return Err(Reason::Outside);
        }
        self.image = Some(image);
        Ok(())
    }

    async fn read_resources<B: Blocks>(&mut self, files: &mut Storage<B>, work: &mut Workspace) -> Result<(), Reason> {
        struct Look {
            room: u64,
            has_list: bool,
            /// The list is read as it comes, to refuse one with a line that makes no sense.
            list: Option<Reader<512>>,
        }
        impl<B: Blocks> Sink<B> for Look {
            async fn take(&mut self, _: &mut Storage<B>, event: Event<'_>) -> Result<(), Reason> {
                match event {
                    // A cluster at most is lost for each.
                    Event::Folder(_) => self.room += CLUSTER,
                    Event::File(name, size) => {
                        self.room += size.next_multiple_of(CLUSTER);
                        self.has_list |= name == LIST;
                        self.list = (name == LIST).then(Reader::new);
                    }
                    Event::Bytes(mut bytes) => {
                        while let Some(list) = &mut self.list
                            && let Some(part) = list.next(&mut bytes)
                        {
                            read_line(part.raw, part.is_first && part.is_last)?;
                        }
                    }
                    Event::End => {
                        if let Some(mut list) = self.list.take()
                            && let Some(part) = list.finish()
                        {
                            read_line(part.raw, part.is_first)?;
                        }
                    }
                }
                Ok(())
            }
        }
        let mut look = Look { room: 0, has_list: false, list: None };
        read_archive(files, &self.path(&self.package.resources)?, work, &mut look).await?;
        // Without it nobody could tell our files from those of the person. Another firmware looks after its own.
        if self.is_ours && !look.has_list {
            return Err(Reason::NotWhole);
        }
        self.room = look.room;
        Ok(())
    }
}

/// What most cards have. It is only for an estimate.
const CLUSTER: u64 = 32 * 1024;

fn read_line(raw: &[u8], is_whole: bool) -> Result<(), Reason> {
    let text = core::str::from_utf8(raw).ok().filter(|_| is_whole).ok_or(Reason::Damaged)?;
    crate::Line::read(text).map(|_| ()).map_err(|_| Reason::Damaged)
}

fn starts_well(bytes: &[u8; PAGE], page: Page, end: u8) -> bool {
    let end = Page::START + u32::from(end) * PAGE as u32;
    bytes.first_chunk().is_some_and(|first| Vectors::read(first).fit(page.address()..end))
}
