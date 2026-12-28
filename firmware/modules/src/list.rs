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

        /// The names of the areas whose code is on the card.
        pub const AREAS: &[&str] = &[$(<$area as oxiflipper_ui::Area>::CARD.name),+];

        /// All parts that are on the card.
        pub const LIST: &[Listed] = &[
            $($(Listed { area: <$area as oxiflipper_ui::Area>::CARD.name, number: $number, file: $file },)+)+
        ];
    };
}
