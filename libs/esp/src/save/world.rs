use super::cell::floats;
use super::*;

/// The number of skills in [`PlayerReference::skills`], in the game's skill order.
pub const SKILL_COUNT: usize = 27;

/// A current value and the value it is measured against (the maximum or the base).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Stat<T> {
    pub current: T,
    pub base: T,
}

/// `REFR`: the player's reference. `ACDT` holds the statistics, `CHRD` the skills, `DATA`
/// the position; the rest (`STPR`, `ACSC`, `ACSL`, `ND3D`, ...) is kept as bytes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlayerReference {
    pub header: u32,
    pub flags: u32,
    pub frmr: FormRef,
    pub subrecords: Vec<RawSubrecord>,
}

impl PlayerReference {
    pub(crate) fn from_record(raw: &RawRecord) -> Option<Self> {
        let mut subrecords = raw.subrecords().ok()?;
        if subrecords.first()?.tag != *b"FRMR" {
            return None;
        }
        let frmr = FormRef::read(&subrecords.remove(0).data)?;
        Some(Self {
            header: raw.header,
            flags: raw.flags,
            frmr,
            subrecords,
        })
    }

    pub(crate) fn to_record(&self) -> RawRecord {
        let mut subs = vec![self.frmr.to_subrecord()];
        subs.extend(self.subrecords.iter().cloned());
        RawRecord::from_subrecords(*b"REFR", self.header, self.flags, &subs)
    }

    pub fn find(&self, tag: &[u8; 4]) -> Option<&RawSubrecord> {
        self.subrecords.iter().find(|s| &s.tag == tag)
    }

    /// `DATA`: position (x, y, z) then rotation in radians (x, y, z).
    pub fn position_rotation(&self) -> Option<[f32; 6]> {
        floats(&self.find(b"DATA")?.data)
    }

    fn pair(&self, offset: usize) -> Option<Stat<f32>> {
        let [current, base] = floats(self.find(b"ACDT")?.data.get(offset..)?)?;
        Some(Stat { current, base })
    }

    pub fn health(&self) -> Option<Stat<f32>> {
        self.pair(40)
    }

    pub fn magicka(&self) -> Option<Stat<f32>> {
        self.pair(48)
    }

    pub fn fatigue(&self) -> Option<Stat<f32>> {
        self.pair(56)
    }

    /// Carried weight and the most that can be carried.
    pub fn encumbrance(&self) -> Option<Stat<f32>> {
        self.pair(72)
    }

    /// Strength, intelligence, willpower, agility, speed, endurance, personality, luck.
    pub fn attributes(&self) -> Option<[Stat<f32>; 8]> {
        let mut out = [Stat { current: 0.0, base: 0.0 }; 8];
        for (i, stat) in out.iter_mut().enumerate() {
            *stat = self.pair(80 + i * 8)?;
        }
        Some(out)
    }

    /// `CHRD`: the skills, in the game's order (block first, hand-to-hand last).
    pub fn skills(&self) -> Option<[Stat<i32>; SKILL_COUNT]> {
        let data = &self.find(b"CHRD")?.data;
        let mut out = [Stat { current: 0, base: 0 }; SKILL_COUNT];
        for (i, stat) in out.iter_mut().enumerate() {
            stat.current = read_u32(data, i * 8)?.cast_signed();
            stat.base = read_u32(data, i * 8 + 4)?.cast_signed();
        }
        Some(out)
    }
}

/// `SPLM`: the spells and enchantments in effect.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActiveSpells {
    pub header: u32,
    pub flags: u32,
    pub spells: Vec<ActiveSpell>,
}

/// One of them: a `NAME` (a number), an `SPDT` (160 bytes), then per affected effect an
/// `NPDT` (56) and `NAM0`, and an `XNAM`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActiveSpell {
    pub index: u32,
    /// What follows the `NAME`.
    pub subrecords: Vec<RawSubrecord>,
}

fn string_at(data: &[u8], at: usize, len: usize) -> Option<String> {
    data.get(at..at + len).map(decode_string).filter(|s| !s.is_empty())
}

impl ActiveSpell {
    fn spdt(&self) -> Option<&[u8]> {
        self.subrecords.iter().find(|s| &s.tag == b"SPDT").map(|s| s.data.as_slice())
    }

    /// The spell's or enchantment's id (`SPDT` +4).
    pub fn id(&self) -> Option<String> {
        string_at(self.spdt()?, 4, 40)
    }

    /// The id of who cast it (`SPDT` +52).
    pub fn caster(&self) -> Option<String> {
        string_at(self.spdt()?, 52, 32)
    }

    /// The id of the item it came from (`SPDT` +84); none for a spell.
    pub fn source_item(&self) -> Option<String> {
        string_at(self.spdt()?, 84, 32)
    }

    /// Who is affected and by what magnitude, one per `NPDT` (+0 the id, +40 the magnitude).
    pub fn affected(&self) -> impl Iterator<Item = (String, i32)> + '_ {
        self.subrecords
            .iter()
            .filter(|s| &s.tag == b"NPDT")
            .filter_map(|s| Some((string_at(&s.data, 0, 40)?, read_u32(&s.data, 40)?.cast_signed())))
    }
}

impl ActiveSpells {
    pub(crate) fn from_record(raw: &RawRecord) -> Option<Self> {
        let mut spells: Vec<ActiveSpell> = vec![];
        for sub in raw.subrecords().ok()? {
            if &sub.tag == b"NAME" {
                spells.push(ActiveSpell {
                    index: read_u32(&sub.data, 0).filter(|_| sub.data.len() == 4)?,
                    subrecords: vec![],
                });
            } else {
                spells.last_mut()?.subrecords.push(sub);
            }
        }
        Some(Self {
            header: raw.header,
            flags: raw.flags,
            spells,
        })
    }

    pub(crate) fn to_record(&self) -> RawRecord {
        let mut subs = vec![];
        for spell in &self.spells {
            subs.push(RawSubrecord::new(*b"NAME", spell.index.to_le_bytes()));
            subs.extend(spell.subrecords.iter().cloned());
        }
        RawRecord::from_subrecords(*b"SPLM", self.header, self.flags, &subs)
    }
}

/// Whom a stolen item belonged to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Owner {
    /// `ONAM`.
    Npc(String),
    /// `FNAM`.
    Faction(String),
}

/// `STLN`: an item the player has stolen (`NAME`) and from whom.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StolenItem {
    pub header: u32,
    pub flags: u32,
    pub item: String,
    pub owners: Vec<Owner>,
}

impl StolenItem {
    pub(crate) fn from_record(raw: &RawRecord) -> Option<Self> {
        let subs = raw.subrecords().ok()?;
        let (name, rest) = subs.split_first()?;
        if &name.tag != b"NAME" {
            return None;
        }
        let owners = rest
            .iter()
            .map(|s| match &s.tag {
                b"ONAM" => Some(Owner::Npc(s.string())),
                b"FNAM" => Some(Owner::Faction(s.string())),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            header: raw.header,
            flags: raw.flags,
            item: name.string(),
            owners,
        })
    }

    pub(crate) fn to_record(&self) -> io::Result<RawRecord> {
        let mut subs = vec![RawSubrecord::new(*b"NAME", encode_string(&self.item)?)];
        for owner in &self.owners {
            let (tag, id) = match owner {
                Owner::Npc(id) => (*b"ONAM", id),
                Owner::Faction(id) => (*b"FNAM", id),
            };
            subs.push(RawSubrecord::new(tag, encode_string(id)?));
        }
        Ok(RawRecord::from_subrecords(*b"STLN", self.header, self.flags, &subs))
    }
}

/// `GAME`: one `GMDT`, the current cell's name in its first 64 bytes; the rest (32 in the
/// game's saves) is not decoded.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GameState {
    pub header: u32,
    pub flags: u32,
    pub data: Vec<u8>,
}

impl GameState {
    pub(crate) fn from_record(raw: &RawRecord) -> Option<Self> {
        match raw.subrecords().ok()?.as_slice() {
            [gmdt] if &gmdt.tag == b"GMDT" && gmdt.data.len() >= 64 => Some(Self {
                header: raw.header,
                flags: raw.flags,
                data: gmdt.data.clone(),
            }),
            _ => None,
        }
    }

    pub(crate) fn to_record(&self) -> RawRecord {
        let gmdt = RawSubrecord::new(*b"GMDT", self.data.clone());
        RawRecord::from_subrecords(*b"GAME", self.header, self.flags, &[gmdt])
    }

    pub fn cell(&self) -> String {
        decode_string(&self.data[..self.data.len().min(64)])
    }
}

/// `FMAP`: the world map: `MAPH` (two ints: the image's side, 512, and a second value, 9),
/// then `MAPD`, the pixels (512 by 512 by 3 bytes), kept as bytes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SaveMap {
    pub header: u32,
    pub flags: u32,
    pub size: u32,
    pub value: u32,
    pub pixels: Vec<u8>,
}

impl SaveMap {
    pub(crate) fn from_record(raw: &RawRecord) -> Option<Self> {
        match raw.subrecords().ok()?.as_slice() {
            [head, pixels] if &head.tag == b"MAPH" && head.data.len() == 8 && &pixels.tag == b"MAPD" => Some(Self {
                header: raw.header,
                flags: raw.flags,
                size: read_u32(&head.data, 0)?,
                value: read_u32(&head.data, 4)?,
                pixels: pixels.data.clone(),
            }),
            _ => None,
        }
    }

    pub(crate) fn to_record(&self) -> RawRecord {
        let maph = [self.size.to_le_bytes(), self.value.to_le_bytes()].concat();
        let subs = [
            RawSubrecord::new(*b"MAPH", maph),
            RawSubrecord::new(*b"MAPD", self.pixels.clone()),
        ];
        RawRecord::from_subrecords(*b"FMAP", self.header, self.flags, &subs)
    }
}
