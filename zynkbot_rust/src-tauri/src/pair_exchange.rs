//! Pairing without sending the code (2026-12-10).
//!
//! Two devices that both know the six-digit code each mix it into one SPAKE2 message
//! (RFC 9382; the `spake2` crate from RustCrypto, the one Magic Wormhole uses) and send
//! only that. From the other side's message each works out a key; the two keys are the
//! same when, and only when, both used the same code. Whoever stands between the two
//! devices sees the two messages and learns nothing about the code from them, and a
//! party that takes part with a guessed code gets one guess for that run and no way to
//! try others afterwards. The six digits are therefore worth one chance in a million per
//! run, and the showing device ends the code after five sealed requests that do not
//! open (zynksync.rs, pair_finish_inner).
//!
//! What the two devices then tell each other (names, ids, and the certificate each will
//! be recognised by from then on) travels sealed under that key, AES-256-GCM, one key
//! for each direction. A message sealed by a device that used another code does not
//! open; neither does one that was changed on the way, nor one played back to its
//! sender. So each device ends up holding the certificate of the device that knew the
//! code, and of no other.
//!
//! The crate has had no independent audit (its own README says so). Nothing here is
//! this project's own mathematics: the exchange is the crate's, the sealing is aes-gcm,
//! the two directions' keys are HMAC-SHA256 of the exchange's key.

use aes_gcm::{Aes256Gcm, Key, Nonce, aead::{Aead, KeyInit, Payload}};
use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::Sha256;
use spake2::{Ed25519Group, Identity, Password, Spake2};

/// The two sides. The device that shows the code is `Shows`; the one where the code is
/// typed is `Joins`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side { Joins, Shows }

impl Side {
    fn other(self) -> Side { if self == Side::Joins { Side::Shows } else { Side::Joins } }
    fn label(self) -> &'static [u8] {
        match self { Side::Joins => b"zynk pairing v1: from the joining device", Side::Shows => b"zynk pairing v1: from the showing device" }
    }
}

/// What the exchange is for. The same code must not open a pairing with a file-sharing
/// run or the other way round, so the purpose goes into both names the exchange hashes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Purpose { OwnDevices, FileSharing }

impl Purpose {
    fn names(self) -> (&'static [u8], &'static [u8]) {
        match self {
            Purpose::OwnDevices => (b"zynksync pairing v1: joins", b"zynksync pairing v1: shows"),
            Purpose::FileSharing => (b"zynklink code v1: joins", b"zynklink code v1: shows"),
        }
    }
}

pub const WRONG_CODE: &str = "The code did not match. Check the six digits on the other device and try again.";

/// One side's half of a run, kept between sending its message and getting the other's.
pub struct Run { side: Side, state: Spake2<Ed25519Group> }

/// Begin a run: this side's message, to be sent as it is.
pub fn begin(side: Side, purpose: Purpose, code: &str) -> (Run, Vec<u8>) {
    let (joins, shows) = purpose.names();
    let pw = Password::new(code.trim().as_bytes());
    let (state, message) = match side {
        Side::Joins => Spake2::<Ed25519Group>::start_a(&pw, &Identity::new(joins), &Identity::new(shows)),
        Side::Shows => Spake2::<Ed25519Group>::start_b(&pw, &Identity::new(joins), &Identity::new(shows)),
    };
    (Run { side, state }, message)
}

impl Run {
    /// End the run with the other side's message. A key always comes out of a well-formed
    /// message; whether the codes matched shows only when something sealed is opened.
    pub fn finish(self, their_message: &[u8]) -> Result<Sealer, String> {
        let key = self.state.finish(their_message).map_err(|_| "The other device's pairing message could not be read.".to_string())?;
        if key.len() != 32 { return Err("The pairing key has the wrong length.".to_string()); }
        Ok(Sealer { side: self.side, mine: direction_key(&key, self.side), theirs: direction_key(&key, self.side.other()) })
    }
}

fn direction_key(key: &[u8], from: Side) -> [u8; 32] {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC takes a key of any length");
    mac.update(from.label());
    mac.finalize().into_bytes().into()
}

/// Seals what this side sends and opens what the other side sent.
pub struct Sealer { side: Side, mine: [u8; 32], theirs: [u8; 32] }

impl Sealer {
    /// Twelve random bytes, then the sealed text.
    pub fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, String> {
        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&self.mine));
        let mut nonce = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce);
        let sealed = cipher.encrypt(Nonce::from_slice(&nonce), Payload { msg: plain, aad: self.side.label() })
            .map_err(|_| "Could not seal the pairing message.".to_string())?;
        Ok([nonce.as_slice(), sealed.as_slice()].concat())
    }

    /// The other side's text, or WRONG_CODE: a different code, a changed message and a
    /// message of this side's own played back all fail the same way.
    pub fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, String> {
        if sealed.len() < 12 + 16 { return Err(WRONG_CODE.to_string()); }
        let (nonce, body) = sealed.split_at(12);
        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&self.theirs));
        cipher.decrypt(Nonce::from_slice(nonce), Payload { msg: body, aad: self.side.other().label() })
            .map_err(|_| WRONG_CODE.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(code_joins: &str, code_shows: &str, purpose_joins: Purpose, purpose_shows: Purpose) -> (Sealer, Sealer) {
        let (j, mj) = begin(Side::Joins, purpose_joins, code_joins);
        let (s, ms) = begin(Side::Shows, purpose_shows, code_shows);
        (j.finish(&ms).unwrap(), s.finish(&mj).unwrap())
    }

    #[test]
    fn the_same_code_on_both_devices_opens_what_each_sends() {
        let (joins, shows) = pair("482913", "482913", Purpose::OwnDevices, Purpose::OwnDevices);
        let a = joins.seal(b"my certificate").unwrap();
        assert_eq!(shows.open(&a).unwrap(), b"my certificate");
        let b = shows.seal(b"and mine").unwrap();
        assert_eq!(joins.open(&b).unwrap(), b"and mine");
    }

    #[test]
    fn the_code_is_in_neither_message_and_no_two_runs_look_alike() {
        let (_, m1) = begin(Side::Joins, Purpose::OwnDevices, "482913");
        let (_, m2) = begin(Side::Joins, Purpose::OwnDevices, "482913");
        assert_ne!(m1, m2, "a run's message is new each time");
        let as_text = String::from_utf8_lossy(&m1).to_string();
        assert!(!as_text.contains("482913"));
        assert_eq!(m1.len(), 33, "one side letter and one curve point, nothing else");
    }

    #[test]
    fn a_different_code_opens_nothing_in_either_direction() {
        let (joins, shows) = pair("482913", "482914", Purpose::OwnDevices, Purpose::OwnDevices);
        assert_eq!(shows.open(&joins.seal(b"x").unwrap()).unwrap_err(), WRONG_CODE);
        assert_eq!(joins.open(&shows.seal(b"y").unwrap()).unwrap_err(), WRONG_CODE);
    }

    #[test]
    fn someone_between_the_two_devices_who_does_not_know_the_code_reads_and_forges_nothing() {
        // The two real devices know the code. The one in the middle answers each of them
        // with a run of its own on a guessed code, and passes nothing through.
        let (joins, m_joins) = begin(Side::Joins, Purpose::OwnDevices, "482913");
        let (shows, m_shows) = begin(Side::Shows, Purpose::OwnDevices, "482913");
        let (fake_shows, m_fake_shows) = begin(Side::Shows, Purpose::OwnDevices, "000000");
        let (fake_joins, m_fake_joins) = begin(Side::Joins, Purpose::OwnDevices, "000000");
        let joins = joins.finish(&m_fake_shows).unwrap();
        let shows = shows.finish(&m_fake_joins).unwrap();
        let fake_shows = fake_shows.finish(&m_joins).unwrap();
        let fake_joins = fake_joins.finish(&m_shows).unwrap();
        // It cannot read what either real device sends,
        let from_joins = joins.seal(b"the joining device's certificate").unwrap();
        let from_shows = shows.seal(b"the showing device's certificate").unwrap();
        assert!(fake_shows.open(&from_joins).is_err());
        assert!(fake_joins.open(&from_shows).is_err());
        // nor put a certificate of its own in front of either,
        assert!(joins.open(&fake_shows.seal(b"a forged certificate").unwrap()).is_err());
        assert!(shows.open(&fake_joins.seal(b"a forged certificate").unwrap()).is_err());
        // nor pass the real devices' sealed messages on to each other: each real device
        // ended its run on the forger's message, so the two hold different keys.
        assert!(shows.open(&from_joins).is_err());
        assert!(joins.open(&from_shows).is_err());
    }

    #[test]
    fn someone_who_only_passes_the_messages_along_changes_nothing_and_reads_nothing() {
        let (joins, shows) = pair("482913", "482913", Purpose::OwnDevices, Purpose::OwnDevices);
        let sealed = joins.seal(b"my certificate").unwrap();
        // A watcher who tries every code afterwards against what it saw has nothing to
        // check a guess with: a run of its own on the right code still gives another key.
        let (watcher, _) = begin(Side::Shows, Purpose::OwnDevices, "482913");
        let (_, m_joins_again) = begin(Side::Joins, Purpose::OwnDevices, "482913");
        assert!(watcher.finish(&m_joins_again).unwrap().open(&sealed).is_err());
        // One changed byte anywhere and it does not open.
        for i in [0usize, 5, 12, sealed.len() - 1] {
            let mut changed = sealed.clone();
            changed[i] ^= 1;
            assert_eq!(shows.open(&changed).unwrap_err(), WRONG_CODE, "byte {i}");
        }
        assert!(shows.open(&sealed[..sealed.len() - 1]).is_err());
        assert!(shows.open(b"short").is_err());
        assert_eq!(shows.open(&sealed).unwrap(), b"my certificate");
    }

    #[test]
    fn a_device_s_own_message_played_back_to_it_does_not_open() {
        let (joins, shows) = pair("482913", "482913", Purpose::OwnDevices, Purpose::OwnDevices);
        assert!(joins.open(&joins.seal(b"mine").unwrap()).is_err());
        assert!(shows.open(&shows.seal(b"mine").unwrap()).is_err());
    }

    #[test]
    fn a_pairing_code_does_not_open_a_file_sharing_run() {
        let (joins, shows) = pair("482913", "482913", Purpose::OwnDevices, Purpose::FileSharing);
        assert!(shows.open(&joins.seal(b"x").unwrap()).is_err());
        let (joins, shows) = pair("482913", "482913", Purpose::FileSharing, Purpose::FileSharing);
        assert_eq!(shows.open(&joins.seal(b"x").unwrap()).unwrap(), b"x");
    }

    #[test]
    fn two_devices_on_the_same_side_do_not_pair_and_a_broken_message_is_refused() {
        let (a, ma) = begin(Side::Joins, Purpose::OwnDevices, "482913");
        let (b, mb) = begin(Side::Joins, Purpose::OwnDevices, "482913");
        assert!(a.finish(&mb).is_err());
        assert!(b.finish(&ma[..10]).is_err());
        let (c, _) = begin(Side::Shows, Purpose::OwnDevices, "482913");
        assert!(c.finish(&[]).is_err());
    }

    #[test]
    fn spaces_around_a_typed_code_do_not_matter() {
        let (joins, shows) = pair(" 482913\n", "482913", Purpose::OwnDevices, Purpose::OwnDevices);
        assert_eq!(shows.open(&joins.seal(b"x").unwrap()).unwrap(), b"x");
    }
}
