// SPDX-License-Identifier: GPL-3.0-only

//! What the device says of a theme. It is the work of the device itself, with the files on a card in memory, so both say
//! the same.

use std::{
    cell::{Cell, RefCell},
    task::{Context, Poll, Waker},
};

use oxiflipper_app::{Job, Needs, News, Runner};
use oxiflipper_area_look::{self as look, Bench, Found, Tools, Work};
use oxiflipper_design::Text;
use oxiflipper_packs::PACKS;
use oxiflipper_ports::{Desk, Files, Path, Slot, serve};
use oxiflipper_pretend::{Device, Tasks};
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_storage::{Error, Storage};
use oxiflipper_theme::{Summary, ThemeName, Wardrobe};

use super::{Content, LeftOut};

/// A theme that no card takes has the reason in words.
pub fn check(name: &str, content: &Content) -> Result<(Summary, Vec<LeftOut>), String> {
    let theme = Text::whole(name).ok_or("the name is too long")?;
    let (device, desks) = (Device::new(), [Desk::new(), Desk::new()]);
    let jobs: Runner<Work, Found, 8> = Runner::new();
    let ended = Cell::new(None);
    let job = Job { number: 1, effect: Effect::Reads, needs: Needs::NOTHING, work: Work::Check { theme } };
    jobs.start(job).map_err(|_| "it could not begin")?;

    let mut tasks = Tasks::new();
    tasks.add(async {
        let storage = RefCell::new(Storage::new(device.card.clone()));
        serve(async || storage.borrow_mut(), &[&desks[0], &desks[1]], &device.clock).await
    });
    tasks.add(async {
        let mut files = Files::new(&desks[0]);
        let done = async {
            Slot::new(&desks[1]).mount().await.map_err(|_| "there is no card".to_owned())?;
            for (path, bytes) in content {
                let path = format!("{PACKS}/{name}/{path}");
                put(&mut files, &path, bytes).await.map_err(|error| why(&path, error))?;
            }
            let (running, work) = jobs.next().await;
            let (tell, mut bench) = (running.tell(), Box::new(Bench::new()));
            let wardrobe = &Wardrobe::new(device.theme_pages.clone(), ThemeName::default());
            let tools = Tools { files: &mut files, bench: &mut bench, backlight: &device.backlight, wardrobe };
            let looked = running.run(&device.clock, || look::work(&work, None, tools, &tell)).await;
            looked.and_then(Result::ok).ok_or_else(|| "its files cannot be read".to_owned())
        };
        ended.set(Some(done.await));
    });

    let (mut summary, mut left_out) = (Summary::default(), Vec::new());
    loop {
        let goes_on = tasks.step();
        while let Poll::Ready((_, news)) = jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
            match news {
                News::Fact(Found::LeftOut { file, why }) => {
                    left_out.push(LeftOut { file: file.as_str().to_owned(), why: why.into() });
                }
                News::Fact(Found::Ready(all)) => summary = all,
                News::Fact(Found::Theme { .. } | Found::Worn) | News::Progress(_) | News::Ended(_) => {}
            }
        }
        if !goes_on {
            break;
        }
    }
    drop(tasks);
    ended.take().unwrap_or_else(|| Err("it did not end".into())).map(|()| (summary, left_out))
}

async fn put(files: &mut Files<'_>, path: &str, bytes: &[u8]) -> Result<(), Error> {
    for (at, _) in path.match_indices('/').skip(2) {
        match files.make_folder(Path::named(&path[..at])?).await {
            Ok(()) | Err(Error::Exists) => {}
            Err(error) => return Err(error),
        }
    }
    let mut saving = files.save(Path::named(path)?).await?;
    saving.write(bytes).await?;
    saving.finish().await
}

fn why(path: &str, error: Error) -> String {
    match error {
        Error::BadName => format!("a Flipper cannot have a file with this name: {path}"),
        Error::Full => "it is larger than the 16 MB that a theme may have here".into(),
        error => format!("a Flipper cannot have {path}: {error:?}"),
    }
}
