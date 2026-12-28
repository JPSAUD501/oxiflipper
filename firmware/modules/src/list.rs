// SPDX-License-Identifier: GPL-3.0-only

/// One part, for whoever looks for its file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Listed {
    /// The name on the card of its area.
    pub area: &'static str,
    /// Which part of that area it is.
    pub number: u8,
    pub file: &'static str,
}

impl Listed {
    /// This part of the area with this name, or none when its code is in the flash.
    pub fn of(area: &str, number: u8) -> Option<&'static Self> {
        crate::LIST.iter().find(|part| part.area == area && part.number == number)
    }

    /// The part that has this file.
    pub fn by_file(file: &str) -> Option<&'static Self> {
        crate::LIST.iter().find(|part| part.file == file)
    }

    /// Whether the code of the area with this name is on the card. Whoever has an area as a type asks this while the
    /// firmware is compiled, so that nothing of its code gets into the flash.
    pub const fn has_area(area: &str) -> bool {
        let mut at = 0;
        while at < crate::LIST.len() {
            if is_same(crate::LIST[at].area, area) {
                return true;
            }
            at += 1;
        }
        false
    }
}

const fn is_same(one: &str, other: &str) -> bool {
    let (one, other) = (one.as_bytes(), other.as_bytes());
    let mut at = 0;
    while at < one.len() && at < other.len() && one[at] == other[at] {
        at += 1;
    }
    at == one.len() && at == other.len()
}

/// Makes everything about the parts from their one list.
macro_rules! parts {
    (@head $area:ty, $number:literal) => {
        Head::screens::<$area, $number>()
    };
    (@head $area:ty, $number:literal, $job:ident) => {
        Head::new::<$area, $number>()
    };
    ($(
        $area:ty $(, for<$p:lifetime> $ports:ty)? {
            $($number:literal, $file:literal $(, |$job:ident| $does:expr)?;)+
        }
    )+) => {
        $(
            $(impl Works for $area {
                type Ports<$p> = $ports;
            })?

            $(
                $(impl Part<$number> for $area {
                    async fn perform($job: Job<'_, Self>) -> Ending {
                        $does.await
                    }
                })?

                #[cfg(feature = "code")]
                #[allow(unsafe_code, reason = "a name can be there twice, and the linker says so")]
                const _: () = {
                    // `cargo modules` finds the parts by these names.
                    #[unsafe(export_name = $file)]
                    static HEAD: Head = parts!(@head $area, $number $(, $job)?);
                };
            )+

            // The numbers are those of all parts of the area, from 0 on.
            const _: () = {
                let numbers = [$($number),+];
                assert!(numbers.len() == <$area as oxiflipper_ui::Area>::PARTS as usize);
                let mut at = 0;
                while at < numbers.len() {
                    assert!(numbers[at] as usize == at);
                    at += 1;
                }
            };
        )+

        /// All parts that are on the card.
        pub const LIST: &[Listed] = &[
            $($(Listed { area: <$area as oxiflipper_ui::Area>::CARD.name, number: $number, file: $file },)+)+
        ];
    };
}
