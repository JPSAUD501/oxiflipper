//! The task that has the drivers. It is given what lets a job send, and has no way to make that itself.

use oxiflipper_ports::{Files, Sender};

use crate::jobs::{Fact, Held, learn, save, send};
use crate::stage::{FOLDER, Order, REMOTE, Room, Work};

pub async fn work(room: &Room) {
    let mut held = Held::new();
    loop {
        let (running, Order { work, permit }) = room.jobs.next().await;
        let (stop, tell) = (running.stop(), running.tell::<Fact>());
        let clock = &room.device.clock;
        let path = FOLDER.path(REMOTE).expect("a name");
        match work {
            Work::Learn => {
                let mut ear = room.device.ear.clone();
                running.run(clock, || learn(&mut ear, stop, &mut held, &tell)).await;
            }
            Work::Save { name } => {
                let files = Files::new(&room.desks[0]);
                running.run(clock, || save(files, path, name, &held, stop, &tell)).await;
            }
            Work::Send { button } => {
                let Some(permit) = &permit else { continue };
                let mut emitter = room.device.emitter.clone();
                let sender = Sender::new(&mut emitter, permit, stop);
                let files = Files::new(&room.desks[0]);
                running.run(clock, || send(files, sender, path, button, &mut held, stop, &tell)).await;
            }
        }
    }
}
