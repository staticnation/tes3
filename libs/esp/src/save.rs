//! Morrowind save games (`.ess`). See `SAVES.md` in the repository root for the format
//! notes, where each fact came from, and what is not modeled.
//!
//! A save is a plugin-shaped file: the same 16-byte record header and subrecords, a `TES3`
//! record first. It is not a [`Plugin`]: its record types (`PCDT`, `JOUR`, `NPCC`, ...) are not
//! [`TES3Object`] variants, so it has its own reader, [`SaveFile`]. Every record it does not
//! model is kept as a [`RawRecord`] and written back byte for byte, so a whole save loads.

use crate::prelude::*;
use bytes_io::encoding_rs::WINDOWS_1252;
use std::path::Path;

mod actors;
mod cell;
mod player;
mod records;
mod world;
pub use actors::*;
pub use cell::*;
pub use player::*;
pub use records::*;
pub use world::*;

/// A subrecord kept as its tag and bytes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RawSubrecord {
    pub tag: [u8; 4],
    pub data: Vec<u8>,
}

impl RawSubrecord {
    pub fn new(tag: [u8; 4], data: impl Into<Vec<u8>>) -> Self {
        Self { tag, data: data.into() }
    }

    /// The data as a string up to its first NUL (Windows-1252).
    pub fn string(&self) -> String {
        decode_string(&self.data)
    }

    pub(crate) fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.tag);
        #[allow(clippy::cast_possible_truncation)]
        out.extend_from_slice(&(self.data.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.data);
    }
}

/// A record kept as its bytes: the tag, the two words of the record header (the first is
/// always 0 in the game's saves; the second holds the record flags), and the body.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RawRecord {
    pub tag: [u8; 4],
    pub header: u32,
    pub flags: u32,
    pub data: Vec<u8>,
}

impl RawRecord {
    /// The body's subrecords; an error when it does not divide into them.
    pub fn subrecords(&self) -> io::Result<Vec<RawSubrecord>> {
        split_subrecords(&self.data)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.data.len() + 16);
        out.extend_from_slice(&self.tag);
        #[allow(clippy::cast_possible_truncation)]
        out.extend_from_slice(&(self.data.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.header.to_le_bytes());
        out.extend_from_slice(&self.flags.to_le_bytes());
        out.extend_from_slice(&self.data);
        out
    }

    pub(crate) fn from_subrecords(tag: [u8; 4], header: u32, flags: u32, subs: &[RawSubrecord]) -> Self {
        let mut data = Vec::new();
        for sub in subs {
            sub.write(&mut data);
        }
        Self {
            tag,
            header,
            flags,
            data,
        }
    }
}

/// A record the reader models, or the bytes of one it does not.
#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum SaveRecord {
    /// The `TES3` record, with its save fields in [`Header::save`].
    Header(Header),
    /// `GLOB`: a global variable's value.
    Global(SaveGlobal),
    /// `JOUR`: the journal text.
    Journal(Journal),
    /// `QUES`: a quest's journal entries.
    Quest(Quest),
    /// `KLST`: kill counts.
    KillList(KillList),
    /// `PCDT`, the player.
    Player(PlayerData),
    /// `CELL`: a cell's changes.
    Cell(SaveCell),
    /// `REFR`, the player's reference: position and current statistics.
    PlayerReference(PlayerReference),
    /// `NPCC`: an NPC's changes.
    Npc(ActorChanges),
    /// `CREC`: a creature's changes.
    Creature(ActorChanges),
    /// `CNTC`: a container's contents.
    Container(ActorChanges),
    /// `SPLM`: the spells in effect.
    ActiveSpells(ActiveSpells),
    /// `STLN`: whom an item was stolen from.
    Stolen(StolenItem),
    /// `GAME`.
    Game(GameState),
    /// `FMAP`: the world map.
    Map(SaveMap),
    Raw(RawRecord),
}

impl SaveRecord {
    pub const fn tag(&self) -> [u8; 4] {
        match self {
            Self::Header(_) => *b"TES3",
            Self::Global(_) => *b"GLOB",
            Self::Journal(_) => *b"JOUR",
            Self::Quest(_) => *b"QUES",
            Self::KillList(_) => *b"KLST",
            Self::Player(_) => *b"PCDT",
            Self::Cell(_) => *b"CELL",
            Self::PlayerReference(_) => *b"REFR",
            Self::Npc(_) => *b"NPCC",
            Self::Creature(_) => *b"CREC",
            Self::Container(_) => *b"CNTC",
            Self::ActiveSpells(_) => *b"SPLM",
            Self::Stolen(_) => *b"STLN",
            Self::Game(_) => *b"GAME",
            Self::Map(_) => *b"FMAP",
            Self::Raw(raw) => raw.tag,
        }
    }

    fn to_bytes(&self) -> io::Result<Vec<u8>> {
        Ok(match self {
            Self::Header(header) => save_object(&TES3Object::Header(header.clone()))?,
            Self::Global(global) => global.to_record()?.to_bytes(),
            Self::Journal(journal) => journal.to_record()?.to_bytes(),
            Self::Quest(quest) => quest.to_record()?.to_bytes(),
            Self::KillList(kills) => kills.to_record()?.to_bytes(),
            Self::Player(player) => player.to_record().to_bytes(),
            Self::Cell(cell) => cell.to_record().to_bytes(),
            Self::PlayerReference(player) => player.to_record().to_bytes(),
            Self::Npc(actor) | Self::Creature(actor) | Self::Container(actor) => actor.to_record()?.to_bytes(),
            Self::ActiveSpells(spells) => spells.to_record().to_bytes(),
            Self::Stolen(stolen) => stolen.to_record()?.to_bytes(),
            Self::Game(game) => game.to_record().to_bytes(),
            Self::Map(map) => map.to_record().to_bytes(),
            Self::Raw(raw) => raw.to_bytes(),
        })
    }
}

/// A whole save: its records in file order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SaveFile {
    pub records: Vec<SaveRecord>,
}

impl SaveFile {
    pub fn from_path(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::from_bytes(&std::fs::read(path)?)
    }

    /// Reads every record; one that is not modeled (or whose bytes do not come back out of
    /// the model exactly) stays a [`RawRecord`]. Only a record that runs past the end of the
    /// file is an error.
    pub fn from_bytes(bytes: &[u8]) -> io::Result<Self> {
        let mut records = Vec::new();
        for raw in split_records(bytes)? {
            records.push(classify(raw));
        }
        Ok(Self { records })
    }

    /// The file's bytes: what was read, unless a modeled record was changed.
    pub fn to_bytes(&self) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        for record in &self.records {
            out.extend_from_slice(&record.to_bytes()?);
        }
        Ok(out)
    }

    pub fn header(&self) -> Option<&Header> {
        self.records.iter().find_map(|r| match r {
            SaveRecord::Header(h) => Some(h),
            _ => None,
        })
    }

    /// The game data of the moment of the save (`GMDT`): player name, cell, health, hour.
    pub fn game_data(&self) -> Option<&SaveGameData> {
        self.header()?.save.as_ref()?.game.as_ref()
    }

    pub fn player(&self) -> Option<&PlayerData> {
        self.records.iter().find_map(|r| match r {
            SaveRecord::Player(p) => Some(p),
            _ => None,
        })
    }

    /// The save's global variables.
    pub fn globals(&self) -> impl Iterator<Item = &SaveGlobal> {
        self.records.iter().filter_map(|r| match r {
            SaveRecord::Global(g) => Some(g),
            _ => None,
        })
    }

    /// The global named `id` (ids compare without case).
    pub fn global(&self, id: &str) -> Option<&SaveGlobal> {
        self.globals().find(|g| g.id.eq_ignore_ascii_case(id))
    }

    pub fn journal(&self) -> Option<&Journal> {
        self.records.iter().find_map(|r| match r {
            SaveRecord::Journal(j) => Some(j),
            _ => None,
        })
    }

    pub fn quests(&self) -> impl Iterator<Item = &Quest> {
        self.records.iter().filter_map(|r| match r {
            SaveRecord::Quest(q) => Some(q),
            _ => None,
        })
    }

    pub fn kill_list(&self) -> Option<&KillList> {
        self.records.iter().find_map(|r| match r {
            SaveRecord::KillList(k) => Some(k),
            _ => None,
        })
    }

    /// The cells with changes in the save.
    pub fn cells(&self) -> impl Iterator<Item = &SaveCell> {
        self.records.iter().filter_map(|r| match r {
            SaveRecord::Cell(c) => Some(c),
            _ => None,
        })
    }

    pub fn player_reference(&self) -> Option<&PlayerReference> {
        self.records.iter().find_map(|r| match r {
            SaveRecord::PlayerReference(p) => Some(p),
            _ => None,
        })
    }

    /// The NPCs with changes in the save; the player is `PlayerSaveGame`.
    pub fn npcs(&self) -> impl Iterator<Item = &ActorChanges> {
        self.records.iter().filter_map(|r| match r {
            SaveRecord::Npc(a) => Some(a),
            _ => None,
        })
    }

    /// The player's `NPCC`, which holds the inventory.
    pub fn player_changes(&self) -> Option<&ActorChanges> {
        self.npcs().find(|a| a.name.eq_ignore_ascii_case(PLAYER_ID))
    }

    pub fn creatures(&self) -> impl Iterator<Item = &ActorChanges> {
        self.records.iter().filter_map(|r| match r {
            SaveRecord::Creature(a) => Some(a),
            _ => None,
        })
    }

    pub fn containers(&self) -> impl Iterator<Item = &ActorChanges> {
        self.records.iter().filter_map(|r| match r {
            SaveRecord::Container(a) => Some(a),
            _ => None,
        })
    }

    pub fn active_spells(&self) -> Option<&ActiveSpells> {
        self.records.iter().find_map(|r| match r {
            SaveRecord::ActiveSpells(s) => Some(s),
            _ => None,
        })
    }

    pub fn stolen_items(&self) -> impl Iterator<Item = &StolenItem> {
        self.records.iter().filter_map(|r| match r {
            SaveRecord::Stolen(s) => Some(s),
            _ => None,
        })
    }

    pub fn game_state(&self) -> Option<&GameState> {
        self.records.iter().find_map(|r| match r {
            SaveRecord::Game(g) => Some(g),
            _ => None,
        })
    }

    pub fn map(&self) -> Option<&SaveMap> {
        self.records.iter().find_map(|r| match r {
            SaveRecord::Map(m) => Some(m),
            _ => None,
        })
    }

    /// The records kept as bytes, with their tags.
    pub fn raw_records(&self) -> impl Iterator<Item = &RawRecord> {
        self.records.iter().filter_map(|r| match r {
            SaveRecord::Raw(raw) => Some(raw),
            _ => None,
        })
    }
}

// ---- reading ----

fn classify(raw: RawRecord) -> SaveRecord {
    let bytes = raw.to_bytes();
    let modeled = match &raw.tag {
        b"TES3" => Reader::new(&bytes).load::<TES3Object>().ok().and_then(|o| match o {
            TES3Object::Header(h) => Some(SaveRecord::Header(h)),
            _ => None,
        }),
        b"GLOB" => SaveGlobal::from_record(&raw).map(SaveRecord::Global),
        b"JOUR" => Journal::from_record(&raw).map(SaveRecord::Journal),
        b"QUES" => Quest::from_record(&raw).map(SaveRecord::Quest),
        b"KLST" => KillList::from_record(&raw).map(SaveRecord::KillList),
        b"CELL" => SaveCell::from_record(&raw).map(SaveRecord::Cell),
        b"PCDT" => PlayerData::from_record(&raw).map(SaveRecord::Player),
        b"REFR" => PlayerReference::from_record(&raw).map(SaveRecord::PlayerReference),
        b"NPCC" => ActorChanges::from_record(&raw).map(SaveRecord::Npc),
        b"CREC" => ActorChanges::from_record(&raw).map(SaveRecord::Creature),
        b"CNTC" => ActorChanges::from_record(&raw).map(SaveRecord::Container),
        b"SPLM" => ActiveSpells::from_record(&raw).map(SaveRecord::ActiveSpells),
        b"STLN" => StolenItem::from_record(&raw).map(SaveRecord::Stolen),
        b"GAME" => GameState::from_record(&raw).map(SaveRecord::Game),
        b"FMAP" => SaveMap::from_record(&raw).map(SaveRecord::Map),
        _ => None,
    };
    match modeled {
        // A model that does not write the record's bytes back is not trusted with them.
        Some(record) if record.to_bytes().is_ok_and(|b| b == bytes) => record,
        _ => SaveRecord::Raw(raw),
    }
}

fn save_object(object: &TES3Object) -> io::Result<Vec<u8>> {
    let mut writer = Writer::new(vec![]);
    writer.save(object)?;
    Ok(writer.cursor.into_inner())
}

fn corrupt(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}

fn read_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn split_records(bytes: &[u8]) -> io::Result<Vec<RawRecord>> {
    let mut records = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let (Some(size), Some(header), Some(flags)) =
            (read_u32(bytes, at + 4), read_u32(bytes, at + 8), read_u32(bytes, at + 12))
        else {
            return Err(corrupt("truncated record header"));
        };
        let start = at + 16;
        let end = start
            .checked_add(size as usize)
            .filter(|&end| end <= bytes.len())
            .ok_or_else(|| corrupt("record runs past the end of the file"))?;
        records.push(RawRecord {
            tag: bytes[at..at + 4].try_into().map_err(|_| corrupt("tag"))?,
            header,
            flags,
            data: bytes[start..end].to_vec(),
        });
        at = end;
    }
    Ok(records)
}

fn split_subrecords(body: &[u8]) -> io::Result<Vec<RawSubrecord>> {
    let mut subs = Vec::new();
    let mut at = 0;
    while at < body.len() {
        let size = read_u32(body, at + 4).ok_or_else(|| corrupt("truncated subrecord header"))? as usize;
        let start = at + 8;
        let end = start
            .checked_add(size)
            .filter(|&end| end <= body.len())
            .ok_or_else(|| corrupt("subrecord runs past the end of its record"))?;
        subs.push(RawSubrecord {
            tag: body[at..at + 4].try_into().map_err(|_| corrupt("tag"))?,
            data: body[start..end].to_vec(),
        });
        at = end;
    }
    Ok(subs)
}

/// A string up to its first NUL, Windows-1252.
pub(crate) fn decode_string(data: &[u8]) -> String {
    let end = data.iter().position(|&b| b == 0).unwrap_or(data.len());
    WINDOWS_1252.decode_without_bom_handling(&data[..end]).0.into_owned()
}

/// A string and the NUL after it; an error when Windows-1252 cannot hold it.
pub(crate) fn encode_string(text: &str) -> io::Result<Vec<u8>> {
    let (bytes, _, unmappable) = WINDOWS_1252.encode(text);
    if unmappable {
        return Err(corrupt("a string Windows-1252 cannot hold"));
    }
    let mut out = bytes.into_owned();
    out.push(0);
    Ok(out)
}
