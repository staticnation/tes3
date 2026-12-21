// rust std imports
use std::io::Read;
use std::path::Path;

// internal imports
use crate::prelude::*;

#[esp_meta]
#[derive(Clone, Debug, PartialEq, SmartDefault)]
pub struct Header {
    pub flags: ObjectFlags,
    #[default(1.3)]
    pub version: f32,
    pub file_type: FileType,
    pub author: FixedString<32>,
    pub description: FixedString<256>,
    pub num_objects: u32,
    pub masters: Vec<(String, u64)>,
    /// The save-game subrecords (`GMDT`, `SCRD`, `SCRS`) of a Morrowind save (`.ess`); `None`
    /// for a plugin. See `SAVES.md`.
    pub save: Option<SaveHeader>,
}

/// What a save's `TES3` record carries beyond a plugin's.
///
/// The game data of the moment it was saved, and its screenshot. Each part is optional, and written in the order the game does
/// (`GMDT`, `SCRD`, `SCRS`).
#[esp_meta]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SaveHeader {
    pub game: Option<SaveGameData>,
    /// `SCRD`: 20 bytes in the game's saves, their meaning unknown; kept as they are.
    pub screenshot_data: Option<Vec<u8>>,
    /// `SCRS`: the screenshot's pixels (65,536 bytes in the game's saves), kept as raw bytes.
    pub screenshot: Option<Vec<u8>>,
}

/// `GMDT`, 124 bytes: the game data of the moment of the save.
///
/// Sources agree on the layout: six floats, a 64-byte cell name, a float, a
/// 32-byte player name. They differ on what the floats are: the Enchanted Editor template
/// names the first three current health, maximum health and the hour, and the last one the
/// day; Humphrey's text calls the last one (and the three before the cell) unknown.
#[esp_meta]
#[derive(LoadSave, Clone, Debug, Default, PartialEq)]
pub struct SaveGameData {
    pub current_health: f32,
    pub maximum_health: f32,
    pub game_hour: f32,
    pub unknown_floats: [f32; 3],
    pub cell: FixedString<64>,
    /// The template's "Day"; unverified. The days passed are also in the `DaysPassed` global.
    pub day: f32,
    pub player_name: FixedString<32>,
}

impl Load for Header {
    fn load(stream: &mut Reader<'_>) -> io::Result<Self> {
        let mut this: Self = default();

        this.flags = stream.load()?;

        while let Ok(tag) = stream.load() {
            match &tag {
                b"HEDR" => {
                    stream.expect(300u32)?;
                    this.version = stream.load()?;
                    this.file_type = stream.load()?;
                    this.author = stream.load()?;
                    this.description = stream.load()?;
                    this.num_objects = stream.load()?;
                }
                b"MAST" => {
                    let master_name = stream.load()?;
                    // DATA
                    stream.expect(*b"DATA")?;
                    stream.expect(8u32)?;
                    let master_size = stream.load()?;
                    //
                    this.masters.push((master_name, master_size));
                }
                b"GMDT" => {
                    stream.expect(124u32)?;
                    this.save.get_or_insert_with(default).game = Some(stream.load()?);
                }
                b"SCRD" => {
                    let size: u32 = stream.load()?;
                    this.save.get_or_insert_with(default).screenshot_data = Some(stream.load_bytes(size as usize)?);
                }
                b"SCRS" => {
                    let size: u32 = stream.load()?;
                    this.save.get_or_insert_with(default).screenshot = Some(stream.load_bytes(size as usize)?);
                }
                _ => {
                    stream.unexpected_tag(this.tag_str(), &tag)?;
                }
            }
        }

        Ok(this)
    }
}

impl Save for Header {
    fn save(&self, stream: &mut Writer) -> io::Result<()> {
        stream.save(&self.flags)?;
        // HEDR
        stream.save(b"HEDR")?;
        stream.save(&300u32)?;
        stream.save(&self.version)?;
        stream.save(&self.file_type)?;
        stream.save(&self.author)?;
        stream.save(&self.description)?;
        stream.save(&self.num_objects)?;
        //
        for (master_name, master_size) in &self.masters {
            // MAST
            stream.save(b"MAST")?;
            stream.save(master_name)?;
            // DATA
            stream.save(b"DATA")?;
            stream.save(&8u32)?;
            stream.save(master_size)?;
        }
        if let Some(save) = &self.save {
            if let Some(game) = &save.game {
                stream.save(b"GMDT")?;
                stream.save(&124u32)?;
                stream.save(game)?;
            }
            for (tag, bytes) in [(b"SCRD", &save.screenshot_data), (b"SCRS", &save.screenshot)] {
                if let Some(bytes) = bytes {
                    stream.save(tag)?;
                    stream.save_as::<u32>(bytes.len())?;
                    stream.save_bytes(bytes)?;
                }
            }
        }
        Ok(())
    }
}

impl Header {
    pub fn from_path(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::from_path_with_encoding(path, Reader::default().encoding)
    }

    /// [`Header::from_path`] with the author and description read in `encoding`.
    pub fn from_path_with_encoding(path: impl AsRef<Path>, encoding: &'static Encoding) -> io::Result<Self> {
        let mut file = std::fs::File::open(path)?;
        let mut buffer = [0; 4];

        // tag
        file.read_exact(&mut buffer)?;
        if buffer != *Header::TAG {
            Reader::error("invalid header tag")?;
        }

        // size
        file.read_exact(&mut buffer)?;
        let size = u32::from_le_bytes(buffer) as usize;

        // padding
        file.read_exact(&mut buffer)?;

        // content
        let mut buffer = vec![0; size + 4];
        file.read_exact(&mut buffer)?;
        let mut reader = Reader::new(&buffer);
        reader.encoding = encoding;
        reader.load()
    }
}
