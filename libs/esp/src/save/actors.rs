use super::*;

/// The id the player has in a save's `NPCC` and `REFR`.
pub const PLAYER_ID: &str = "PlayerSaveGame";

/// `NPCC`, `CREC` or `CNTC`: what changed of an NPC, a creature or a container.
///
/// The record is a `NAME`, then an `NPDT` (NPC, 8 bytes, not decoded) or an `INDX` (creature
/// and container), then what comes before the inventory (`XSCL`, AI packages), the inventory,
/// and the `WIDX` list.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActorChanges {
    tag: [u8; 4],
    pub header: u32,
    pub flags: u32,
    /// The base object's id; [`PLAYER_ID`] for the player.
    pub name: String,
    /// The `NPDT` or `INDX`.
    pub info: RawSubrecord,
    /// Subrecords between `info` and the first item.
    pub before: Vec<RawSubrecord>,
    pub items: Vec<InventoryItem>,
    pub equipped: Vec<EquippedItem>,
    /// Anything after the last `WIDX`.
    pub after: Vec<RawSubrecord>,
}

/// An `NPCO` of an inventory and the subrecords that follow it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InventoryItem {
    /// Negative for a merchant's restocking stock.
    pub count: i32,
    /// The item's id, NUL padded.
    pub id_bytes: [u8; 32],
    /// The data of particular items in the stack: an `XIDX` starts each, then script locals
    /// (`SCRI`, `SLCS`, `SLSD`, `SLFD`), charge (`XCHG`), health (`XHLT`), soul (`XSOL`).
    pub data: Vec<RawSubrecord>,
}

/// A `WIDX`: an item the actor has equipped.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EquippedItem {
    /// Index into [`ActorChanges::items`].
    pub item: u32,
    /// Which of the item's data groups; `u32::MAX` for none in particular.
    pub data: u32,
}

impl InventoryItem {
    pub fn id(&self) -> String {
        decode_string(&self.id_bytes)
    }

    fn first(&self, tag: [u8; 4]) -> Option<&RawSubrecord> {
        self.data.iter().find(|s| s.tag == tag)
    }

    /// `XHLT` of the first data group: the item's remaining health or uses.
    pub fn health(&self) -> Option<i32> {
        read_u32(&self.first(*b"XHLT")?.data, 0).map(u32::cast_signed)
    }

    /// `XCHG` of the first data group: the remaining enchantment charge.
    pub fn charge(&self) -> Option<f32> {
        read_u32(&self.first(*b"XCHG")?.data, 0).map(f32::from_bits)
    }

    /// `XSOL`: the soul in a soul gem.
    pub fn soul(&self) -> Option<String> {
        self.first(*b"XSOL").map(RawSubrecord::string)
    }

    /// `SCRI`: the script whose locals follow.
    pub fn script(&self) -> Option<String> {
        self.first(*b"SCRI").map(RawSubrecord::string)
    }
}

impl ActorChanges {
    pub(crate) fn from_record(raw: &RawRecord) -> Option<Self> {
        let mut subs = raw.subrecords().ok()?.into_iter();
        let name = subs.next().filter(|s| &s.tag == b"NAME")?;
        let info_tag = if &raw.tag == b"NPCC" { b"NPDT" } else { b"INDX" };
        let info = subs.next().filter(|s| &s.tag == info_tag)?;
        let mut this = Self {
            tag: raw.tag,
            header: raw.header,
            flags: raw.flags,
            name: name.string(),
            info,
            before: vec![],
            items: vec![],
            equipped: vec![],
            after: vec![],
        };
        for sub in subs {
            if !this.after.is_empty() {
                this.after.push(sub);
                continue;
            }
            match &sub.tag {
                b"WIDX" if sub.data.len() == 8 => this.equipped.push(EquippedItem {
                    item: read_u32(&sub.data, 0)?,
                    data: read_u32(&sub.data, 4)?,
                }),
                _ if !this.equipped.is_empty() => this.after.push(sub),
                b"NPCO" => this.items.push(InventoryItem {
                    count: read_u32(&sub.data, 0)?.cast_signed(),
                    id_bytes: sub.data.get(4..)?.try_into().ok()?,
                    data: vec![],
                }),
                _ => match this.items.last_mut() {
                    Some(item) => item.data.push(sub),
                    None => this.before.push(sub),
                },
            }
        }
        Some(this)
    }

    pub(crate) fn to_record(&self) -> io::Result<RawRecord> {
        let mut subs = vec![RawSubrecord::new(*b"NAME", encode_string(&self.name)?), self.info.clone()];
        subs.extend(self.before.iter().cloned());
        for item in &self.items {
            let data = [&item.count.to_le_bytes()[..], &item.id_bytes].concat();
            subs.push(RawSubrecord::new(*b"NPCO", data));
            subs.extend(item.data.iter().cloned());
        }
        for equipped in &self.equipped {
            let data = [equipped.item.to_le_bytes(), equipped.data.to_le_bytes()].concat();
            subs.push(RawSubrecord::new(*b"WIDX", data));
        }
        subs.extend(self.after.iter().cloned());
        Ok(RawRecord::from_subrecords(self.tag, self.header, self.flags, &subs))
    }

    /// `INDX` of a creature or container: which instance of the base object this is.
    pub fn index(&self) -> Option<u32> {
        (&self.info.tag == b"INDX").then(|| read_u32(&self.info.data, 0)).flatten()
    }

    /// The equipped items.
    pub fn equipped_items(&self) -> impl Iterator<Item = &InventoryItem> {
        self.equipped.iter().filter_map(|e| self.items.get(e.item as usize))
    }
}
