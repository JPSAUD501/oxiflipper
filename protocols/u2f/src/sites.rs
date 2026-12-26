// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_hash::sha256;
use oxiflipper_stays::Stays;

use crate::message::Hash;

/// What a site calls itself to a key, and what a person knows it by.
///
/// Only the hash of the first reaches a key, so a site that is not here can only be shown as a number. No row can name
/// the wrong site: a browser lets a page use its own domain and nothing else. The addresses with `https://` are from
/// before WebAuthn, and were found in the hashes that Trezor publishes for its keys (`common/defs/fido` at f4aa818f63a7
/// of `trezor/trezor-firmware`).
const SITES: &[(&str, &str)] = &[
    ("https://www.gstatic.com/securitykey/origins.json", "google.com"),
    ("google.com", "google.com"),
    ("https://github.com/u2f/trusted_facets", "github.com"),
    ("github.com", "github.com"),
    ("https://gitlab.com", "gitlab.com"),
    ("gitlab.com", "gitlab.com"),
    ("https://bitbucket.org", "bitbucket.org"),
    ("id.atlassian.com", "atlassian.com"),
    ("login.microsoft.com", "microsoft.com"),
    ("login.microsoftonline.com", "microsoft.com"),
    ("apple.com", "apple.com"),
    ("amazon.com", "amazon.com"),
    ("dash.cloudflare.com", "cloudflare.com"),
    ("https://www.dropbox.com/u2f-app-id.json", "dropbox.com"),
    ("www.dropbox.com", "dropbox.com"),
    ("facebook.com", "facebook.com"),
    ("discord.com", "discord.com"),
    ("x.com", "x.com"),
    ("twitter.com", "x.com"),
    ("reddit.com", "reddit.com"),
    ("https://vault.bitwarden.com/app-id.json", "bitwarden.com"),
    ("vault.bitwarden.com", "bitwarden.com"),
    ("vault.bitwarden.eu", "bitwarden.eu"),
    ("https://keepersecurity.com", "keepersecurity.com"),
    ("https://keepersecurity.eu", "keepersecurity.eu"),
    ("https://www.dashlane.com", "dashlane.com"),
    ("proton.me", "proton.me"),
    ("https://tutanota.com/u2f-appid.json", "tuta.com"),
    ("tutanota.com", "tuta.com"),
    ("tuta.com", "tuta.com"),
    ("https://www.fastmail.com", "fastmail.com"),
    ("fastmail.com", "fastmail.com"),
    ("https://dashboard.stripe.com", "stripe.com"),
    ("www.paypal.com", "paypal.com"),
    ("coinbase.com", "coinbase.com"),
    ("binance.com", "binance.com"),
    ("www.binance.com", "binance.com"),
    ("kraken.com", "kraken.com"),
    ("gemini.com", "gemini.com"),
    ("https://www.bitfinex.com", "bitfinex.com"),
    ("gandi.net", "gandi.net"),
    ("www.namecheap.com", "namecheap.com"),
    ("https://api-9dcf9b83.duosecurity.com", "duosecurity.com"),
    ("pypi.org", "pypi.org"),
    ("www.npmjs.com", "npmjs.com"),
    ("secure.login.gov", "login.gov"),
    ("mojeid.cz", "mojeid.cz"),
    ("demo.yubico.com", "demo.yubico.com"),
    ("webauthn.io", "webauthn.io"),
    ("webauthn.me", "webauthn.me"),
];

/// One of the sites that a person knows. One domain has several names, and is the first of its places in the list.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Known(u8);

impl Known {
    /// The one with this domain.
    pub fn new(domain: &str) -> Option<Self> {
        SITES.iter().position(|(_, known)| *known == domain).map(|at| Self(at as u8))
    }

    /// The domain that a person knows it by.
    pub fn domain(self) -> &'static str {
        SITES.get(usize::from(self.0)).map_or("", |(_, known)| known)
    }
}

/// Who a key is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Site {
    Web(Known),
    /// Some computer that is reached with SSH. The key does not learn which.
    Ssh,
    /// The hash of something that is not known here. The same site always has the same one.
    Unknown(Hash),
}

impl Site {
    /// It tries every name, which takes some milliseconds on the device.
    pub(crate) fn of(application: &Hash) -> Self {
        let is = |name: &str| sha256(&[name.as_bytes()]) == *application;
        if is("ssh:") {
            return Self::Ssh;
        }
        let found = SITES.iter().find(|(name, _)| is(name)).and_then(|(_, domain)| Known::new(domain));
        found.map_or(Self::Unknown(*application), Self::Web)
    }
}

/// Whether nobody would check a signature over this, so that a program that sends it only wants a touch: to find which of
/// two keys the person has in the hand, or to say that this one was already registered.
///
/// It is what Chromium (`kBogusAppParam`, `kBogusChallenge`), python-fido2, libfido2 and Firefox send for that.
pub(crate) fn is_made_up(challenge: &Hash, application: &Hash) -> bool {
    let filled = |hash: &Hash| [0, b'A', b'B', 0xFF].iter().any(|with| *hash == [*with; 32]);
    filled(challenge) || filled(application) || *challenge == sha256(&[]) || *application == sha256(&[b"make.me.blink"])
}
