// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_files::Part;
use oxiflipper_packs::{Cut, Film, Flaw, Held, PictureReader, Size, Sum};
use oxiflipper_ports::{Files, Path};
use oxiflipper_storage::{Error, File};

/// An animation that is one file, opened. Everything that is read of it is compared with its sum.
pub struct Reel {
    pub(crate) file: File,
    pub film: Film,
}

impl Reel {
    pub async fn open(files: &mut Files<'_>, path: Path<'_>) -> Result<Result<Self, Flaw>, Error> {
        let mut file = files.open(path).await?;
        let mut start = [0; Film::BYTES];
        let count = files.read(&mut file, 0, &mut start).await?;
        Ok(Film::read(&start[..count], file.size()).map(|film| Self { file, film }))
    }

    /// Goes through what a `meta.txt` would say. Says at the end whether that is as it was written.
    pub async fn text(&mut self, files: &mut Files<'_>, mut each: impl FnMut(&Part<'_>)) -> Result<bool, Error> {
        let mut sum = Sum::default();
        let reading = files.read_text(&mut self.file, self.film.text(), |part| {
            sum.add(part.raw);
            each(&part);
            ControlFlow::<()>::Continue(())
        });
        let _ = reading.await?;
        Ok(sum == self.film.text_sum())
    }

    /// Reads a picture into `rows`, through `piece`.
    pub async fn picture(
        &mut self,
        files: &mut Files<'_>,
        (held, number, size): (Held, u8, Size),
        rows: &mut [u8],
        piece: &mut [u8],
    ) -> Result<Result<(), Flaw>, Error> {
        let Some(place) = self.film.place(held, number) else { return Ok(Err(Flaw::Empty)) };
        let mut entry = [0; Cut::BYTES];
        let count = files.read(&mut self.file, place, &mut entry).await?;
        let cut = match self.film.cut(&entry[..count]) {
            Ok(cut) => cut,
            Err(flaw) => return Ok(Err(flaw)),
        };
        let mut reader = match PictureReader::new(size, rows) {
            Ok(reader) => reader,
            Err(flaw) => return Ok(Err(flaw)),
        };
        let (mut done, mut sum) = (0, Sum::default());
        while done < usize::from(cut.length) {
            let room = piece.len().min(usize::from(cut.length) - done);
            let count = files.read(&mut self.file, u64::from(cut.at) + done as u64, &mut piece[..room]).await?;
            if count == 0 {
                return Ok(Err(Flaw::CutShort));
            }
            sum.add(&piece[..count]);
            reader.read(&piece[..count]);
            done += count;
        }
        Ok(if cut.is_whole(sum) { reader.finish().map(drop) } else { Err(Flaw::Damaged) })
    }
}
