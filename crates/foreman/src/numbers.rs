// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Key;
use oxiflipper_ui::{App, Order, Shell, Told};

/// The numbers of what goes on beside the front begin here. No job in front ever gets one of these.
pub const BESIDE: u32 = 1 << 31;

/// Who numbers the jobs, and so hears what becomes of each. In a firmware with programs that is their link, which has one
/// row of numbers for what they ask and for what the person does. [`Counting`] is for one without.
pub trait Numbers<A: App> {
    /// What to begin now: what a program asked for, or else what [`Shell::order`] gives. There is none in front while the
    /// job before it is not over, which [`Numbers::tell`] has to hear. It is asked in any case, because the shell keeps a
    /// short press for when there is room.
    fn order(&mut self, shell: &mut Shell<A>) -> Option<Order<A::Work>>;

    /// A number for what the shell wants beside the front, from [`BESIDE`] up. No program sees it.
    fn number_beside(&mut self) -> u32;

    /// What a job says, for [`Shell::tell`] and for whoever asked for it. The end of each order comes here, also of one
    /// that never began.
    fn tell(&mut self, number: u32, told: Told<A::Found>, shell: &mut Shell<A>);

    /// The person pressed Back, which stops a program too. The shell hears of the press in here, and of its end from
    /// whoever reads the keys. `now` is the time that the shell hears with its next [`Shell::tick`], in milliseconds. With a
    /// later one the key would be down since after that, which to the shell is for ever, and a short press would be held.
    fn back(&mut self, shell: &mut Shell<A>, now: u64);
}

/// It only counts, for a firmware without programs.
#[derive(Default)]
pub struct Counting {
    front: Option<u32>,
    last: u32,
    last_beside: u32,
}

impl<A: App> Numbers<A> for Counting {
    fn order(&mut self, shell: &mut Shell<A>) -> Option<Order<A::Work>> {
        let number = self.last % (BESIDE - 1) + 1;
        let order = shell.order(|_| self.front.is_none().then_some(number))?;
        (self.front, self.last) = (Some(number), number);
        Some(order)
    }

    fn number_beside(&mut self) -> u32 {
        self.last_beside = (self.last_beside + 1) % BESIDE;
        BESIDE | self.last_beside
    }

    fn tell(&mut self, number: u32, told: Told<A::Found>, shell: &mut Shell<A>) {
        if matches!(told, Told::Over(_)) {
            self.front.take_if(|front| *front == number);
        }
        shell.tell(number, told);
    }

    fn back(&mut self, shell: &mut Shell<A>, now: u64) {
        // The clock of the shell goes round every 49 days, which it allows for.
        shell.down(Key::Back, now as u32);
    }
}
