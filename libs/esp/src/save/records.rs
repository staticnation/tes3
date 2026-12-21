use super::*;

/// `GLOB`: a global's value in a save.
///
/// The record has the plugin's layout, but the game stores every value as a float whatever
/// the type says, and many `short` globals hold bits that are no whole number (text left in
/// memory, for one), which a plugin's [`GlobalValue`] cannot keep. So the four bytes are kept.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SaveGlobal {
    pub header: u32,
    pub flags: u32,
    pub id: String,
    /// `FNAM`: `s`, `l` or `f`.
    pub kind: u8,
    /// `FLTV` as stored: a little-endian float.
    pub bytes: [u8; 4],
}

impl SaveGlobal {
    pub(crate) fn from_record(raw: &RawRecord) -> Option<Self> {
        match raw.subrecords().ok()?.as_slice() {
            [name, kind, value] if (name.tag, kind.tag, value.tag) == (*b"NAME", *b"FNAM", *b"FLTV") => Some(Self {
                header: raw.header,
                flags: raw.flags,
                id: name.string(),
                kind: match kind.data.as_slice() {
                    [k @ (b's' | b'l' | b'f')] => *k,
                    _ => return None,
                },
                bytes: value.data.as_slice().try_into().ok()?,
            }),
            _ => None,
        }
    }

    pub(crate) fn to_record(&self) -> io::Result<RawRecord> {
        let subs = [
            RawSubrecord::new(*b"NAME", encode_string(&self.id)?),
            RawSubrecord::new(*b"FNAM", [self.kind]),
            RawSubrecord::new(*b"FLTV", self.bytes),
        ];
        Ok(RawRecord::from_subrecords(*b"GLOB", self.header, self.flags, &subs))
    }

    /// The stored float.
    pub const fn float(&self) -> f32 {
        f32::from_le_bytes(self.bytes)
    }

    /// The value as the global's type reads it.
    #[allow(clippy::cast_possible_truncation)]
    pub const fn value(&self) -> GlobalValue {
        match self.kind {
            b's' => GlobalValue::Short(self.float() as i16),
            b'l' => GlobalValue::Long(self.float() as i32),
            _ => GlobalValue::Float(self.float()),
        }
    }

    /// Stores a new value.
    pub const fn set_float(&mut self, value: f32) {
        self.bytes = value.to_le_bytes();
    }
}

/// `JOUR`: the journal as the game keeps it in a save, one `NAME` holding all of its text.
///
/// The `NAME` is a buffer: the text, a NUL, then zeros up to the buffer's size. Read only when
/// the record is one `NAME`; any other shape stays a raw record.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Journal {
    pub header: u32,
    pub flags: u32,
    pub text: String,
    /// The bytes from the text's NUL to the end of the buffer (the NUL included).
    pub tail: Vec<u8>,
}

impl Journal {
    pub(crate) fn from_record(raw: &RawRecord) -> Option<Self> {
        match raw.subrecords().ok()?.as_slice() {
            [name] if &name.tag == b"NAME" => Some(Self {
                header: raw.header,
                flags: raw.flags,
                text: name.string(),
                tail: name.data[name.data.iter().position(|&b| b == 0).unwrap_or(name.data.len())..].to_vec(),
            }),
            _ => None,
        }
    }

    pub(crate) fn to_record(&self) -> io::Result<RawRecord> {
        let mut data = encode_string(&self.text)?;
        data.pop();
        data.extend_from_slice(&self.tail);
        let name = RawSubrecord::new(*b"NAME", data);
        Ok(RawRecord::from_subrecords(*b"JOUR", self.header, self.flags, &[name]))
    }
}

/// `QUES`: one quest's journal entries, a `NAME` (the quest id) then a `DATA` (an info id) per entry.
///
/// Read only in that shape; anything else stays raw.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Quest {
    pub header: u32,
    pub flags: u32,
    pub name: String,
    pub entries: Vec<String>,
}

impl Quest {
    pub(crate) fn from_record(raw: &RawRecord) -> Option<Self> {
        let subs = raw.subrecords().ok()?;
        let (first, rest) = subs.split_first()?;
        if &first.tag != b"NAME" || rest.iter().any(|s| &s.tag != b"DATA") {
            return None;
        }
        Some(Self {
            header: raw.header,
            flags: raw.flags,
            name: first.string(),
            entries: rest.iter().map(RawSubrecord::string).collect(),
        })
    }

    pub(crate) fn to_record(&self) -> io::Result<RawRecord> {
        let mut subs = vec![RawSubrecord::new(*b"NAME", encode_string(&self.name)?)];
        for entry in &self.entries {
            subs.push(RawSubrecord::new(*b"DATA", encode_string(entry)?));
        }
        Ok(RawRecord::from_subrecords(*b"QUES", self.header, self.flags, &subs))
    }
}

/// `KLST`: kill counts, a `KNAM` (the creature or NPC id) then a `CNAM` (4 bytes: the count) per entry.
///
/// Subrecords of other tags before the first entry or after the last (the template lists an `INTV`
/// among the kill list's) are kept as they are in `before` and `after`; one between entries leaves
/// the record raw.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KillList {
    pub header: u32,
    pub flags: u32,
    pub before: Vec<RawSubrecord>,
    pub kills: Vec<(String, u32)>,
    pub after: Vec<RawSubrecord>,
}

impl KillList {
    pub(crate) fn from_record(raw: &RawRecord) -> Option<Self> {
        let subs = raw.subrecords().ok()?;
        let mut this = Self {
            header: raw.header,
            flags: raw.flags,
            before: vec![],
            kills: vec![],
            after: vec![],
        };
        let mut i = 0;
        while i < subs.len() {
            let is_pair = &subs[i].tag == b"KNAM" && subs.get(i + 1).is_some_and(|c| &c.tag == b"CNAM" && c.data.len() == 4);
            if is_pair {
                if !this.after.is_empty() {
                    return None;
                }
                this.kills.push((subs[i].string(), read_u32(&subs[i + 1].data, 0)?));
                i += 2;
            } else {
                let side = if this.kills.is_empty() {
                    &mut this.before
                } else {
                    &mut this.after
                };
                side.push(subs[i].clone());
                i += 1;
            }
        }
        Some(this)
    }

    pub(crate) fn to_record(&self) -> io::Result<RawRecord> {
        let mut subs = self.before.clone();
        for (id, count) in &self.kills {
            subs.push(RawSubrecord::new(*b"KNAM", encode_string(id)?));
            subs.push(RawSubrecord::new(*b"CNAM", count.to_le_bytes()));
        }
        subs.extend(self.after.iter().cloned());
        Ok(RawRecord::from_subrecords(*b"KLST", self.header, self.flags, &subs))
    }
}
