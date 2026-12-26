// SPDX-License-Identifier: GPL-3.0-only

//! An animation in one file: what goes in comes out, and no byte of it changes without somebody seeing it.

use oxiflipper_packs::{Cut, Film, Flaw, Held, PictureReader, Size, Sum, make};

const TEXT: &str = "Filetype: Flipper Animation\nVersion: 1\n";

/// The rows of a picture for each way that there is one, and the text.
type Read = (Vec<Vec<u8>>, String);

fn part(file: &[u8], cut: Cut) -> Result<&[u8], Flaw> {
    let bytes = &file[cut.at as usize..][..usize::from(cut.length)];
    let mut sum = Sum::default();
    bytes.chunks(7).for_each(|piece| sum.add(piece));
    if cut.is_whole(sum) { Ok(bytes) } else { Err(Flaw::Damaged) }
}

fn picture(size: Size, file: &[u8]) -> Result<Vec<u8>, Flaw> {
    let mut room = [0xFF; Size::MOST_BYTES];
    let mut reader = PictureReader::new(size, &mut room)?;
    reader.read(file);
    Ok(reader.finish()?.rows.iter().map(|dots| dots.reverse_bits()).collect())
}

fn read(file: &[u8]) -> Result<Read, Flaw> {
    let film = Film::read(&file[..file.len().min(Film::BYTES)], file.len() as u64)?;
    let mut rows = Vec::new();
    let landscape = Size::new(16, 2)?;
    for (held, size) in [(Held::Landscape, Some(landscape)), (Held::Portrait, film.upright())] {
        for number in 0..=u8::MAX {
            let Some((place, size)) = film.place(held, number).zip(size) else { continue };
            let cut = film.cut(&file[place as usize..])?;
            rows.push(picture(size, part(file, cut)?)?);
        }
    }
    let text = &file[film.text().offset as usize..];
    let mut sum = Sum::default();
    sum.add(text);
    if sum != film.text_sum() {
        return Err(Flaw::Damaged);
    }
    Ok((rows, String::from_utf8_lossy(text).into_owned()))
}

#[test]
fn a_film_is_read_as_it_was_made_and_never_when_it_changed() {
    let rows = [vec![1, 2, 3, 4], vec![0; 4], vec![255, 0, 255, 0]];
    let upright = [vec![1, 2, 3], vec![4, 5, 6], vec![7, 8, 9]];
    let (pictures, others) =
        (rows.each_ref().map(|rows| make::picture(rows)), upright.each_ref().map(|r| make::picture(r)));
    let one = make::film(TEXT, &pictures, None).expect("it fits");
    assert_eq!(read(&one), Ok((rows.to_vec(), TEXT.to_owned())));
    let both = make::film(TEXT, &pictures, Some(([8, 3], &others))).expect("it fits");
    assert_eq!(read(&both), Ok(([&rows[..], &upright].concat(), TEXT.to_owned())));

    for at in 0..both.len() {
        assert!(read(&both[..at]).is_err(), "it ends after {at} bytes");
        for bit in 0..8 {
            let mut file = both.clone();
            file[at] ^= 1 << bit;
            assert!(read(&file).is_err(), "byte {at} is another one");
        }
    }
    assert_eq!(read(&[&both[..], &[0]].concat()), Err(Flaw::Damaged), "something is after its end");
}
