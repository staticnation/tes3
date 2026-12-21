use super::*;

/// The bounty-suspended bit of the player's flag word (the first four bytes of `PNAM`).
///
/// The game's player-save code writes it from, and its load
/// code reads it into, the "bounty suspended" byte at +0x668 of the player.
pub const PLAYER_FLAG_BOUNTY_SUSPENDED: u32 = 0x400;

/// `PCDT`, the player record. Its subrecords are kept in file order, as bytes, so nothing in
/// it is lost; the parts that are known are read through the methods.
///
/// The subrecords the game writes (tags as in the file; sizes in bytes): `DNAM` (a topic
/// the player has heard; one per topic, strings), `MNAM` (a string), `PNAM` (212: the flag
/// word and the player's stats), `SNAM` (360), `NAM9` (4), `RNAM` (16, only with some flag
/// bits), `CNAM` (4: the bounty, left out when 0), `BNAM` (birthsign id), `NAM0` to `NAM3`
/// (apparatus ids), `ENAM` and `LNAM` (8 each: two ints), `FNAM` (44 per faction), `AADT`
/// (44), `KNAM` (400: the ten quick keys), `ANIS` (16), `WERE` (152).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlayerData {
    pub header: u32,
    pub flags: u32,
    pub subrecords: Vec<RawSubrecord>,
}

impl PlayerData {
    pub(crate) fn from_record(raw: &RawRecord) -> Option<Self> {
        Some(Self {
            header: raw.header,
            flags: raw.flags,
            subrecords: raw.subrecords().ok()?,
        })
    }

    pub(crate) fn to_record(&self) -> RawRecord {
        RawRecord::from_subrecords(*b"PCDT", self.header, self.flags, &self.subrecords)
    }

    /// The first subrecord with `tag`.
    pub fn find(&self, tag: &[u8; 4]) -> Option<&RawSubrecord> {
        self.subrecords.iter().find(|s| &s.tag == tag)
    }

    /// The player's flag word: the first four bytes of `PNAM`.
    pub fn player_flags(&self) -> Option<u32> {
        read_u32(&self.find(b"PNAM")?.data, 0)
    }

    /// Replaces the flag word; `false` when there is no `PNAM` of four bytes or more.
    pub fn set_player_flags(&mut self, flags: u32) -> bool {
        match self.subrecords.iter_mut().find(|s| &s.tag == b"PNAM") {
            Some(pnam) if pnam.data.len() >= 4 => {
                pnam.data[..4].copy_from_slice(&flags.to_le_bytes());
                true
            }
            _ => false,
        }
    }

    /// Bit 0x400 of the flag word: the "bounty suspended" byte the guards read.
    pub fn bounty_suspended(&self) -> Option<bool> {
        Some(self.player_flags()? & PLAYER_FLAG_BOUNTY_SUSPENDED != 0)
    }

    /// `CNAM`: the player's bounty; 0 when the record has none (the game leaves it out then).
    pub fn bounty(&self) -> i32 {
        self.find(b"CNAM").and_then(|s| read_u32(&s.data, 0)).map_or(0, |v| v as i32)
    }

    /// `BNAM`: the birthsign's id.
    pub fn birthsign(&self) -> Option<String> {
        self.find(b"BNAM").map(RawSubrecord::string)
    }

    /// `DNAM`: the topics the player has heard of, in file order.
    pub fn topics(&self) -> Vec<String> {
        self.subrecords
            .iter()
            .filter(|s| &s.tag == b"DNAM")
            .map(RawSubrecord::string)
            .collect()
    }
}
