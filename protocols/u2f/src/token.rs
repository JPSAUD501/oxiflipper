// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Error, Fault};
use oxiflipper_hash::sha256;
use oxiflipper_stays::Stays;

use crate::certificate::{self, Pen, Signature};
use crate::doors::{Card, Chip, ChipFault};
use crate::hash::{SecretNumbers, hmac, is_private_key};
use crate::message::{Consent, Handle, Hash, Request, Status};
use crate::sites::{Site, is_made_up};
use crate::store::{self, DeviceKey, File, Missed};

/// How long a question stays after a program last asked for it, in milliseconds. Programs ask again until someone
/// agrees: every 100 ms (libfido2, Firefox), 200 (Chromium) or 250 (python-fido2). When one stops, it gave up.
pub const PATIENCE: u64 = 1000;

/// The key as a person has it: it makes a key for each site, and signs with it when the person agrees.
///
/// It has nothing to do with how a message came. [`answer`](Self::answer) takes one and writes the answer in its place.
/// Then [`question`](Self::question) says what to show, and [`reply`](Self::reply) takes what the person says.
pub struct Token {
    key: DeviceKey,
    /// The last one that was used. It is on the card before the signature leaves.
    counter: u32,
    certificate_key: Option<[u8; 32]>,
    asked: Option<Asked>,
}

/// What to do with files that cannot be used, which is for the person to say. Whatever goes is set aside, not deleted.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Start {
    /// Use what is there. What is missing is made.
    AsItIs,
    /// Keep the key and count from the date. It is for a counter that this device cannot open.
    NewCounter,
    /// Every site has to be told of the new key.
    NewKey,
}

/// What was found at the start.
pub struct Opened {
    pub token: Token,
    /// There was no key, so no site knows this one yet.
    pub is_new: bool,
    pub certificate: Certificate,
}

/// Which certificate goes with a new key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Certificate {
    /// The one on the card.
    Card,
    /// There is none, so each key has its own, which says nothing about the device.
    Own,
    /// There is one and it cannot be used, for this reason. It goes on as with [`Own`](Self::Own).
    Broken(CertificateFault),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CertificateFault {
    /// It is no certificate for a key of P-256, or it is too long to be sent.
    NotCertificate,
    NoKeyFile,
    KeyFile(Error),
    /// The key cannot be opened with what this chip has.
    Chip(ChipFault),
    /// The key belongs to another certificate, or to another device.
    OtherKey,
}

/// Why there is no key to use, or no answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trouble<F> {
    Card(F),
    Chip(ChipFault),
    /// This file cannot be read. A new one would lose what it has.
    File(File, Error),
    /// Another device closed these files. They work there.
    OtherDevice,
    /// The card is not the one that this key came from.
    OtherCard,
    /// It signed as often as a counter can count.
    CounterIsFull,
}

/// What a program wants the person to agree to.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Question {
    pub purpose: Purpose,
    pub site: Site,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Purpose {
    /// The site gets a new key.
    Register,
    SignIn,
    /// Nothing comes of it for a site: the program wants to know which key is in the hand, or already knows that this one
    /// was registered.
    OnlyTouch,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reply {
    Agree,
    Refuse,
}

/// How long the answer is, and what a person should hear of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Answer<F> {
    pub length: usize,
    pub news: Option<News<F>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum News<F> {
    /// The person agreed, and the program has what it wanted.
    Done(Question),
    /// A program signed in without asking. The signature says that nobody agreed, and most sites refuse it.
    SignedAlone(Site),
    Trouble(Trouble<F>),
}

struct Asked {
    request: Request,
    question: Question,
    /// When a program last asked, or the person replied.
    heard: u64,
    reply: Option<Reply>,
}

/// Why a request got no answer of its own.
enum No<F> {
    Status(Status),
    Trouble(Trouble<F>),
}

impl<F> From<Status> for No<F> {
    fn from(status: Status) -> Self {
        Self::Status(status)
    }
}

impl<F> From<Trouble<F>> for No<F> {
    fn from(trouble: Trouble<F>) -> Self {
        Self::Trouble(trouble)
    }
}

impl<F> From<ChipFault> for No<F> {
    fn from(fault: ChipFault) -> Self {
        Self::Trouble(Trouble::Chip(fault))
    }
}

impl<F> Missed<F> {
    fn of(self, file: File) -> Trouble<F> {
        match self {
            Self::Card(fault) => Trouble::Card(fault),
            Self::Chip(fault) => Trouble::Chip(fault),
            Self::File(error) => Trouble::File(file, error),
            Self::Sealed => Trouble::OtherDevice,
        }
    }
}

impl Token {
    /// Reads the files, and makes those that are missing.
    ///
    /// `date` is in seconds since 1970. When the counter is lost, it goes on from there, because a site locks out a key
    /// that counts less than before, and no key signs once a second for decades. `room` is for the certificate.
    pub async fn open<C: Card>(
        card: &mut C,
        chip: &mut impl Chip,
        start: Start,
        date: u32,
        room: &mut [u8],
    ) -> Result<Opened, Trouble<C::Fault>> {
        let gone: &[File] = match start {
            Start::AsItIs => &[],
            Start::NewCounter => &[File::Counter],
            Start::NewKey => &[File::Key, File::Counter],
        };
        for file in gone {
            card.set_aside(*file).await.map_err(Trouble::Card)?;
        }
        let old = DeviceKey::load(card, chip).await.map_err(|missed| missed.of(File::Key))?;
        let is_new = old.is_none();
        let counter = match store::load_counter(card, chip).await {
            Ok(counter) => counter,
            // Another firmware wrote what is not known here, and it may still need it.
            Err(Missed::File(error)) if !matches!(error.fault, Fault::OtherKind | Fault::OtherVersion(_)) => None,
            Err(missed) => return Err(missed.of(File::Counter)),
        };
        let key = match old {
            Some(key) => key,
            None => DeviceKey::make(card, chip).await.map_err(|missed| missed.of(File::Key))?,
        };
        let counter = match counter {
            Some(counter) => counter,
            None => {
                let counter = if is_new { 0 } else { date };
                store::save_counter(card, chip, counter).await.map_err(|missed| missed.of(File::Counter))?;
                counter
            }
        };
        let (certificate, certificate_key) = open_certificate(card, chip, room).await?;
        Ok(Opened { token: Self { key, counter, certificate_key, asked: None }, is_new, certificate })
    }

    /// How often this key signed until now. After a counter that was lost it goes on from the date.
    pub const fn count(&self) -> u32 {
        self.counter
    }

    /// What to show now, if a program is waiting for the person.
    pub fn question(&self, now: u64) -> Option<Question> {
        self.waiting(now).filter(|asked| asked.reply.is_none()).map(|asked| asked.question)
    }

    /// When the question goes away if nobody asks for it again.
    pub fn question_ends(&self, now: u64) -> Option<u64> {
        self.waiting(now).filter(|asked| asked.reply.is_none()).map(|asked| asked.heard + PATIENCE)
    }

    /// What the person says to the question that they saw. It holds for that one request and is used once. When another
    /// question took its place meanwhile, the reply does nothing.
    pub fn reply(&mut self, seen: Question, reply: Reply, now: u64) {
        if self.question(now) == Some(seen)
            && let Some(asked) = &mut self.asked
        {
            asked.reply = Some(reply);
            asked.heard = now;
        }
    }

    /// Forgets the question, because the computer is gone.
    pub fn forget(&mut self) {
        self.asked = None;
    }

    /// Answers the message at the start of `room`, there. Any program can send anything.
    pub async fn answer<C: Card>(
        &mut self,
        card: &mut C,
        chip: &mut impl Chip,
        room: &mut [u8],
        length: usize,
        now: u64,
    ) -> Answer<C::Fault> {
        let request = Request::read(room.get(..length).unwrap_or_default());
        let answer = match request {
            Ok(request) => self.carry_out(card, chip, request, room, now).await,
            Err(status) => Err(status.into()),
        };
        match answer {
            Ok(answer) => answer,
            Err(No::Status(status)) => Answer { length: only(status, room), news: None },
            Err(No::Trouble(trouble)) => {
                Answer { length: only(Status::Trouble, room), news: Some(News::Trouble(trouble)) }
            }
        }
    }

    async fn carry_out<C: Card>(
        &mut self,
        card: &mut C,
        chip: &mut impl Chip,
        request: Request,
        room: &mut [u8],
        now: u64,
    ) -> Result<Answer<C::Fault>, No<C::Fault>> {
        let mut pen = Pen::new(room);
        let news = match request {
            Request::Version => {
                pen.write(b"U2F_V2");
                None
            }
            Request::Register { challenge, application } => {
                let question = self.agreed(request, Purpose::Register, now)?;
                self.register(card, chip, &challenge, &application, &mut pen).await?;
                Some(News::Done(question))
            }
            Request::SignIn { consent, challenge, application, handle } => {
                let private = self.private_key(&application, &handle).ok_or(Status::WrongKey)?;
                let news = match consent {
                    Consent::OnlyCheck => return Err(Status::NobodyAgreed.into()),
                    Consent::Ask => News::Done(self.agreed(request, Purpose::SignIn, now)?),
                    Consent::DoNotAsk => News::SignedAlone(Site::of(&application)),
                };
                let is_agreed = consent == Consent::Ask;
                self.sign_in(card, chip, &private, &challenge, &application, is_agreed, &mut pen).await?;
                Some(news)
            }
        };
        pen.write(&(Status::Done as u16).to_be_bytes());
        // A certificate that is too long was refused at the start, so only another card can have one.
        let length = pen.finish().ok_or(Trouble::OtherCard)?;
        Ok(Answer { length, news })
    }

    fn waiting(&self, now: u64) -> Option<&Asked> {
        self.asked.as_ref().filter(|asked| now < asked.heard + PATIENCE)
    }

    /// Lets a request through once, when the person agreed to this very one. If not, it becomes the question, unless
    /// another one is waiting: two programs that ask at the same time get one screen after the other.
    fn agreed(&mut self, request: Request, purpose: Purpose, now: u64) -> Result<Question, Status> {
        let is_free = self.waiting(now).is_none_or(|asked| asked.reply == Some(Reply::Refuse));
        match &mut self.asked {
            Some(asked) if now < asked.heard + PATIENCE && asked.request == request => {
                asked.heard = now;
                match asked.reply {
                    None => Err(Status::NobodyAgreed),
                    Some(Reply::Refuse) => Err(Status::Refused),
                    Some(Reply::Agree) => {
                        let question = asked.question;
                        self.asked = None;
                        Ok(question)
                    }
                }
            }
            _ => {
                if is_free {
                    self.asked =
                        Some(Asked { request, question: Question::of(&request, purpose), heard: now, reply: None });
                }
                Err(Status::NobodyAgreed)
            }
        }
    }

    /// The private key is not kept anywhere. It comes from the key of the device, the site, and what the site gave back.
    fn private_key(&self, application: &Hash, handle: &Handle) -> Option<[u8; 32]> {
        let Handle::Ours { proof, nonce } = handle else { return None };
        let private = hmac(&self.key.key, &[application, nonce]);
        let ours = self.proof(&private, application);
        // All of it is compared, so that the time does not say how much was right.
        let difference = ours.iter().zip(proof).fold(0, |all, (ours, theirs)| all | (ours ^ theirs));
        (difference == 0 && is_private_key(&private)).then_some(private)
    }

    fn proof(&self, private: &[u8; 32], application: &Hash) -> Hash {
        hmac(&self.key.key, &[private, application])
    }

    async fn register<C: Card>(
        &self,
        card: &mut C,
        chip: &mut impl Chip,
        challenge: &Hash,
        application: &Hash,
        pen: &mut Pen<'_>,
    ) -> Result<(), No<C::Fault>> {
        self.is_at_home(card).await?;
        let (nonce, private) = loop {
            let mut nonce = [0; 32];
            chip.random(&mut nonce).await?;
            let private = hmac(&self.key.key, &[application, &nonce]);
            if is_private_key(&private) {
                break (nonce, private);
            }
        };
        let proof = self.proof(&private, application);
        let public = chip.public_key(&private).await?;
        for part in [&[5, 4][..], &public, &[64], &proof, &nonce] {
            pen.write(part);
        }
        let signer = match &self.certificate_key {
            Some(key) => {
                let length = card.read(File::Certificate, pen.rest()).await.map_err(Trouble::Card)?;
                pen.wrote(length.ok_or(Trouble::OtherCard)?);
                key
            }
            None => {
                let signature = sign(chip, &private, &certificate::digest(&public)).await?;
                certificate::write(pen, &public, &signature);
                &private
            }
        };
        let digest = sha256(&[&[0], application, challenge, &proof, &nonce, &[4], &public]);
        pen.write(Signature::new(&sign(chip, signer, &digest).await?).as_bytes());
        Ok(())
    }

    #[expect(clippy::too_many_arguments, reason = "the parts of one request")]
    async fn sign_in<C: Card>(
        &mut self,
        card: &mut C,
        chip: &mut impl Chip,
        private: &[u8; 32],
        challenge: &Hash,
        application: &Hash,
        is_agreed: bool,
        pen: &mut Pen<'_>,
    ) -> Result<(), No<C::Fault>> {
        self.is_at_home(card).await?;
        // Whatever goes wrong from here on, this number is not used again: the card may have it already.
        self.counter = self.counter.checked_add(1).ok_or(Trouble::CounterIsFull)?;
        store::save_counter(card, chip, self.counter).await.map_err(|missed| missed.of(File::Counter))?;

        let (flags, counter) = ([u8::from(is_agreed)], self.counter.to_be_bytes());
        let digest = sha256(&[application, &flags, &counter, challenge]);
        let signature = sign(chip, private, &digest).await?;
        pen.write(&flags);
        pen.write(&counter);
        pen.write(Signature::new(&signature).as_bytes());
        Ok(())
    }

    /// With another card in, a new key would be for nothing and the counter would go to the files of someone else.
    async fn is_at_home<C: Card>(&self, card: &mut C) -> Result<(), Trouble<C::Fault>> {
        if self.key.is_on(card).await.map_err(Trouble::Card)? { Ok(()) } else { Err(Trouble::OtherCard) }
    }
}

impl Question {
    fn of(request: &Request, purpose: Purpose) -> Self {
        let (challenge, application) = match request {
            Request::Register { challenge, application } | Request::SignIn { challenge, application, .. } => {
                (challenge, application)
            }
            Request::Version => (&[0; 32], &[0; 32]),
        };
        let purpose = if is_made_up(challenge, application) { Purpose::OnlyTouch } else { purpose };
        Self { purpose, site: Site::of(application) }
    }
}

/// An answer that is only a status. Its room is that of the request, which had more than two bytes or was refused.
fn only(status: Status, room: &mut [u8]) -> usize {
    let status = (status as u16).to_be_bytes();
    match room.get_mut(..2) {
        Some(place) => {
            place.copy_from_slice(&status);
            2
        }
        None => 0,
    }
}

async fn sign(chip: &mut impl Chip, private: &[u8; 32], digest: &[u8; 32]) -> Result<[u8; 64], ChipFault> {
    // One of 2^250 numbers cannot be used, so a chip that refuses two is broken.
    for number in SecretNumbers::new(private, digest).take(2) {
        if let Some(signature) = chip.sign(private, digest, &number).await? {
            return Ok(signature);
        }
    }
    Err(ChipFault::Failed)
}

/// Whether the certificate on the card can be used, and the key that signs with it.
async fn open_certificate<C: Card>(
    card: &mut C,
    chip: &mut impl Chip,
    room: &mut [u8],
) -> Result<(Certificate, Option<[u8; 32]>), Trouble<C::Fault>> {
    /// What stands around a certificate in the answer: the key before it, the signature and the status after it.
    const AROUND: usize = 1 + 65 + 65 + Signature::LONGEST + 2;

    let broken = |fault| Ok((Certificate::Broken(fault), None));
    let longest = room.len().saturating_sub(AROUND);
    let Some(length) = card.read(File::Certificate, room).await.map_err(Trouble::Card)? else {
        return Ok((Certificate::Own, None));
    };
    let certificate = room[..longest].get(..length).unwrap_or_default();
    let Some(public) = certificate::public_key(certificate) else { return broken(CertificateFault::NotCertificate) };
    let key = match store::load_certificate_key(card, chip).await {
        Ok(Some(key)) => key,
        Ok(None) => return broken(CertificateFault::NoKeyFile),
        Err(Missed::Card(fault)) => return Err(Trouble::Card(fault)),
        Err(Missed::Chip(fault)) => return broken(CertificateFault::Chip(fault)),
        Err(Missed::File(error)) => return broken(CertificateFault::KeyFile(error)),
        Err(Missed::Sealed) => return broken(CertificateFault::OtherKey),
    };
    if !is_private_key(&key) || chip.public_key(&key).await.map_err(Trouble::Chip)? != *public {
        return broken(CertificateFault::OtherKey);
    }
    Ok((Certificate::Card, Some(key)))
}
