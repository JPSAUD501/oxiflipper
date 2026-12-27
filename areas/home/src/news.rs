// SPDX-License-Identifier: GPL-3.0-only

//! What of all this is another one, for the programs that follow what changes. The person changes it on more than one
//! screen, so it is looked at in one place.

use oxiflipper_design::Text;
use oxiflipper_shortcuts::List;
use oxiflipper_ui::{App, Favorites, Shell};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Changed<'a> {
    /// With its number now.
    List(List, u32),
    Arrows(u32),
    Dolphin {
        level: u8,
        is_ready: bool,
    },
    /// A notice or a question, by the name of its screen.
    Notice {
        name: &'a str,
        is_there: bool,
    },
}

type Names = [Text<32>; 4];

/// How all of it was when somebody last looked.
#[derive(Clone, PartialEq, Eq)]
pub struct News {
    /// Nothing before the file was read.
    favorites: Option<u32>,
    menu: Option<u32>,
    arrows: u32,
    dolphin: (u8, bool),
    /// Those that wait for the person. One without a name is none.
    notices: Names,
}

impl News {
    pub fn new<A: App>(shell: &Shell<A>) -> Self {
        let mut notices = Names::default();
        let mut places = notices.iter_mut();
        shell.each_unanswered(&mut |name, _| {
            if let Some(place) = places.next() {
                *place = Text::of(name);
            }
        });
        let known = |list: &Favorites| list.is_there().then(|| list.revision());
        let dolphin = &shell.home.dolphin;
        Self {
            favorites: known(&shell.favorites),
            menu: known(&shell.home.menu),
            arrows: shell.home.arrows.revision(),
            dolphin: (dolphin.level(), dolphin.is_ready()),
            notices,
        }
    }

    /// Tells what changed since the last time. Call it after every key, and after whatever else reaches the shell.
    pub fn look<A: App>(&mut self, shell: &Shell<A>, tell: &mut dyn FnMut(Changed<'_>)) {
        let before = core::mem::replace(self, Self::new(shell));
        if let Some(revision) = self.favorites.filter(|_| self.favorites != before.favorites) {
            tell(Changed::List(List::Favorites, revision));
        }
        if let Some(revision) = self.menu.filter(|_| self.menu != before.menu) {
            tell(Changed::List(List::Menu, revision));
        }
        if self.arrows != before.arrows {
            tell(Changed::Arrows(self.arrows));
        }
        if self.dolphin != before.dolphin {
            let (level, is_ready) = self.dolphin;
            tell(Changed::Dolphin { level, is_ready });
        }
        let only_in = |some: &Names, others: &Names, is_there, tell: &mut dyn FnMut(Changed<'_>)| {
            for name in some.iter().filter(|name| !name.as_str().is_empty() && !others.contains(name)) {
                tell(Changed::Notice { name: name.as_str(), is_there });
            }
        };
        only_in(&before.notices, &self.notices, false, tell);
        only_in(&self.notices, &before.notices, true, tell);
    }
}
