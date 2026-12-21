use super::*;

/// `JOUR`: the journal as the game keeps it in a save, one `NAME` holding all of its text.
///
/// Read only when the record is exactly that; any other shape stays a raw record. The layout is
/// from the two documents (see `SAVES.md`) and has not been checked against a real save.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Journal {
    pub header: u32,
    pub flags: u32,
    pub text: String,
}

impl Journal {
    pub(crate) fn from_record(raw: &RawRecord) -> Option<Self> {
        match raw.subrecords().ok()?.as_slice() {
            [name] if &name.tag == b"NAME" => Some(Self {
                header: raw.header,
                flags: raw.flags,
                text: name.string(),
            }),
            _ => None,
        }
    }

    pub(crate) fn to_record(&self) -> io::Result<RawRecord> {
        let name = RawSubrecord::new(*b"NAME", encode_string(&self.text)?);
        Ok(RawRecord::from_subrecords(*b"JOUR", self.header, self.flags, &[name]))
    }
}

/// `QUES`: one quest's journal entries, a `NAME` (the quest id) then a `DATA` (an info id) per entry.
///
/// Read only in that shape; anything else stays raw. Not checked against a real save.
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
/// the record raw. Not checked against a real save.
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
