use super::*;

/// A `CELL` record of a save: the cell's own subrecords, then the references it changed.
///
/// A save's cell holds the changes since the game's data files, not the cell: a reference is a
/// `FRMR` (its index and the index of the file that made it, packed) with the subrecords that
/// follow it up to the next reference. Which subrecords the game puts in a save's references
/// is only partly documented (`ACDT`, `ACSC`, `CHRD`, `CSTN` and others show up in the
/// template), so each is kept as bytes in [`SaveReference::subrecords`] and the ones with a
/// known layout are read through methods.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SaveCell {
    pub header: u32,
    pub flags: u32,
    /// Subrecords before the first reference (`NAME`, `DATA`, `RGNN`, `AMBI`, and a save's own).
    pub preamble: Vec<RawSubrecord>,
    pub references: Vec<SaveReference>,
    /// Subrecords after the last reference's `FRMR` that start a next one that never came.
    pub trailer: Vec<RawSubrecord>,
}

/// A `FRMR`.
///
/// Four bytes as in a plugin (the index in the low 24 bits, the master in the high 8), or, when
/// the master's index is past 255, eight: the master index, then the reference's index.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FormRef {
    /// The index in the save's master list of the file that made the reference.
    pub master: u32,
    /// The reference's index in that file.
    pub index: u32,
    /// Written as eight bytes.
    pub wide: bool,
}

impl FormRef {
    pub(crate) fn read(data: &[u8]) -> Option<Self> {
        match data.len() {
            4 => {
                let packed = read_u32(data, 0)?;
                Some(Self {
                    master: packed >> 24,
                    index: packed & 0x00FF_FFFF,
                    wide: false,
                })
            }
            8 => Some(Self {
                master: read_u32(data, 0)?,
                index: read_u32(data, 4)?,
                wide: true,
            }),
            _ => None,
        }
    }

    pub(crate) fn to_subrecord(self) -> RawSubrecord {
        if self.wide || self.master > 0xFF || self.index > 0x00FF_FFFF {
            RawSubrecord::new(*b"FRMR", [self.master.to_le_bytes(), self.index.to_le_bytes()].concat())
        } else {
            RawSubrecord::new(*b"FRMR", (self.master << 24 | self.index).to_le_bytes())
        }
    }
}

/// One reference of a [`SaveCell`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SaveReference {
    /// What comes before the `FRMR`: the `NAM0` count of temporary references, and an `MVRF`
    /// with the destination that follows it, whichever of them the reference has.
    pub prefix: Vec<RawSubrecord>,
    /// The `FRMR` value: which file made the reference, and its index there.
    pub frmr: FormRef,
    /// The subrecords after the `FRMR`, in file order (`NAME` first, as in a plugin).
    pub subrecords: Vec<RawSubrecord>,
}

fn get(subs: &[RawSubrecord], tag: [u8; 4]) -> Option<&RawSubrecord> {
    subs.iter().find(|s| s.tag == tag)
}

pub(super) fn floats<const N: usize>(data: &[u8]) -> Option<[f32; N]> {
    if data.len() < N * 4 {
        return None;
    }
    let mut out = [0.0; N];
    for (value, chunk) in out.iter_mut().zip(data.chunks_exact(4)) {
        *value = f32::from_le_bytes(chunk.try_into().ok()?);
    }
    Some(out)
}

impl SaveCell {
    pub(crate) fn from_record(raw: &RawRecord) -> Option<Self> {
        let mut this = Self {
            header: raw.header,
            flags: raw.flags,
            preamble: vec![],
            references: vec![],
            trailer: vec![],
        };
        let mut prefix: Vec<RawSubrecord> = vec![];
        let mut after_move = false;
        for sub in raw.subrecords().ok()? {
            match &sub.tag {
                b"FRMR" => {
                    let frmr = FormRef::read(&sub.data)?;
                    this.references.push(SaveReference {
                        prefix: std::mem::take(&mut prefix),
                        frmr,
                        subrecords: vec![],
                    });
                    after_move = false;
                }
                // These come before the FRMR they belong to.
                b"MVRF" | b"NAM0" => {
                    prefix.push(sub.clone());
                    after_move = &sub.tag == b"MVRF";
                }
                _ if after_move || !prefix.is_empty() => {
                    // The destination that follows an MVRF (or anything else between the prefix
                    // and the FRMR).
                    prefix.push(sub.clone());
                    after_move = false;
                }
                _ => match this.references.last_mut() {
                    Some(last) => last.subrecords.push(sub.clone()),
                    None => this.preamble.push(sub.clone()),
                },
            }
        }
        this.trailer = prefix;
        Some(this)
    }

    pub(crate) fn to_record(&self) -> RawRecord {
        let mut subs = self.preamble.clone();
        for reference in &self.references {
            subs.extend(reference.prefix.iter().cloned());
            subs.push(reference.frmr.to_subrecord());
            subs.extend(reference.subrecords.iter().cloned());
        }
        subs.extend(self.trailer.iter().cloned());
        RawRecord::from_subrecords(*b"CELL", self.header, self.flags, &subs)
    }

    /// `NAME`: the cell's name; empty for an exterior cell without one.
    pub fn name(&self) -> Option<String> {
        get(&self.preamble, *b"NAME").map(RawSubrecord::string)
    }

    fn data(&self) -> Option<(u32, i32, i32)> {
        let data = &get(&self.preamble, *b"DATA")?.data;
        let word = |at| read_u32(data, at);
        (data.len() >= 12).then_some(())?;
        Some((word(0)?, word(4)? as i32, word(8)? as i32))
    }

    /// `DATA`: true for an interior cell (bit 1 of its flags).
    pub fn is_interior(&self) -> Option<bool> {
        Some(self.data()?.0 & 1 != 0)
    }

    /// `DATA`: the grid position (meaningful for an exterior cell).
    pub fn grid(&self) -> Option<(i32, i32)> {
        let (_, x, y) = self.data()?;
        Some((x, y))
    }
}

impl SaveReference {
    /// The reference's index in the file that made it.
    pub const fn index(&self) -> u32 {
        self.frmr.index
    }

    /// The index in the save's master list of the file that made it.
    pub const fn master_index(&self) -> u32 {
        self.frmr.master
    }

    /// The first subrecord with `tag`.
    pub fn find(&self, tag: &[u8; 4]) -> Option<&RawSubrecord> {
        get(&self.subrecords, *tag)
    }

    /// `NAME`: the id of the object this is a reference to.
    pub fn base_id(&self) -> Option<String> {
        self.find(b"NAME").map(RawSubrecord::string)
    }

    /// `DATA`: position (x, y, z) then rotation in radians (x, y, z).
    pub fn position_rotation(&self) -> Option<[f32; 6]> {
        floats(&self.find(b"DATA")?.data)
    }

    /// `XSCL`: the scale, when it is not 1.
    pub fn scale(&self) -> Option<f32> {
        let [scale] = floats(&self.find(b"XSCL")?.data)?;
        Some(scale)
    }

    /// Whether the reference has an `MVRF`: it was moved into this cell from another.
    pub fn is_moved(&self) -> bool {
        get(&self.prefix, *b"MVRF").is_some()
    }

    /// Whether the reference is deleted (`DELE`).
    pub fn is_deleted(&self) -> bool {
        self.find(b"DELE").is_some()
    }
}
