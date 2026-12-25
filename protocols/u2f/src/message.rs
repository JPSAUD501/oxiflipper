// SPDX-License-Identifier: GPL-3.0-only

//! What a program asks, as "FIDO U2F Raw Message Formats v1.2" has it.

/// A hash with SHA-256, which is all that a program says about a site and about what it signs.
pub type Hash = [u8; 32];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Request {
    Version,
    /// Make a key for a site.
    Register {
        challenge: Hash,
        application: Hash,
    },
    /// Sign with a key that was made before.
    SignIn {
        consent: Consent,
        challenge: Hash,
        application: Hash,
        handle: Handle,
    },
}

/// What a program wants to know of the person.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Consent {
    /// Nothing: it only asks if this key is from here.
    OnlyCheck,
    /// It wants the person to agree.
    Ask,
    /// It wants a signature that says that nobody was asked.
    DoNotAsk,
}

/// What a site keeps of a key and gives back at each login. Ours have 64 bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Handle {
    Ours { proof: Hash, nonce: Hash },
    Foreign,
}

/// The two bytes at the end of an answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u16)]
pub enum Status {
    Done = 0x9000,
    /// Nobody agreed yet, so ask again. To [`Consent::OnlyCheck`] it means that the key is from here.
    NobodyAgreed = 0x6985,
    /// The person said no. U2F has no status for it, so programs only see that it did not work, and stop asking.
    Refused = 0x6986,
    /// The key is from another device or for another site.
    WrongKey = 0x6A80,
    WrongLength = 0x6700,
    UnknownClass = 0x6E00,
    UnknownCommand = 0x6D00,
    UnknownConsent = 0x6A86,
    /// Something here is broken, such as the card.
    Trouble = 0x6F00,
}

impl Request {
    pub fn read(message: &[u8]) -> Result<Self, Status> {
        let [class, command, consent, _, rest @ ..] = message else { return Err(Status::WrongLength) };
        if *class != 0 {
            return Err(Status::UnknownClass);
        }
        match command {
            1 => {
                let ([challenge, application], []) = data(rest)?.as_chunks() else { return Err(Status::WrongLength) };
                Ok(Self::Register { challenge: *challenge, application: *application })
            }
            2 => {
                let consent = match consent {
                    3 => Consent::Ask,
                    7 => Consent::OnlyCheck,
                    8 => Consent::DoNotAsk,
                    _ => return Err(Status::UnknownConsent),
                };
                let ([challenge, application, ..], _) = data(rest)?.as_chunks() else {
                    return Err(Status::WrongLength);
                };
                let [length, handle @ ..] = &data(rest)?[64..] else { return Err(Status::WrongLength) };
                if usize::from(*length) != handle.len() {
                    return Err(Status::WrongLength);
                }
                let handle = match handle.as_chunks() {
                    ([proof, nonce], []) => Handle::Ours { proof: *proof, nonce: *nonce },
                    _ => Handle::Foreign,
                };
                Ok(Self::SignIn { consent, challenge: *challenge, application: *application, handle })
            }
            3 if data(rest)?.is_empty() => Ok(Self::Version),
            3 => Err(Status::WrongLength),
            _ => Err(Status::UnknownCommand),
        }
    }
}

/// The data of a request, without its length and without the length of the answer, both of which ISO 7816 can write in
/// one byte or in three. A client over USB always takes three, and one that sends no data may give it a length of zero.
fn data(rest: &[u8]) -> Result<&[u8], Status> {
    let (length, data, answer) = match rest {
        [] | [_] | [0, _, _] => return Ok(&[]),
        [0, high, low, data @ ..] => (usize::from(u16::from_be_bytes([*high, *low])), data, 2),
        [length, data @ ..] => (usize::from(*length), data, 1),
    };
    let is_whole = data.len() == length || data.len() == length + answer;
    if is_whole { Ok(&data[..length]) } else { Err(Status::WrongLength) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All that the standard and Google's own tests of a key allow for a request that says nothing else.
    #[test]
    fn a_length_is_read_in_every_way_that_it_is_written() {
        for rest in [&[][..], &[0], &[0, 0, 0], &[0, 0, 0, 0, 0]] {
            assert_eq!(Request::read(&[&[0, 3, 0, 0], rest].concat()), Ok(Request::Version), "{rest:?}");
        }
        let register = Ok(Request::Register { challenge: [1; 32], application: [2; 32] });
        let data = [[1; 32], [2; 32]].concat();
        for (before, after) in [(&[64][..], &[][..]), (&[64], &[0]), (&[0, 0, 64], &[]), (&[0, 0, 64], &[0, 0])] {
            assert_eq!(Request::read(&[&[0, 1, 3, 0], before, &data, after].concat()), register);
            assert_eq!(Request::read(&[&[0, 1, 3, 0], before, &data[3..], after].concat()), Err(Status::WrongLength));
        }
    }
}
