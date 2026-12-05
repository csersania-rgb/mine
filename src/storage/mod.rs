use crate::{player::Pose, settings::Settings, world::Edits};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Serialize, Deserialize)]
pub struct Save {
    pub version: u8,
    pub name: String,
    pub seed: u32,
    pub edits: Edits,
    pub pose: Option<Pose>,
    pub slot: usize,
    #[serde(default)]
    pub creative: bool,
    #[serde(default)]
    pub progress: crate::game::inventory::Progress,
}

pub struct Entry {
    pub id: String,
    pub name: String,
    pub seed: u32,
}
#[derive(Clone)]
pub struct Store(pub PathBuf);

pub fn timestamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}

fn read<T: DeserializeOwned>(path: &Path) -> io::Result<T> {
    Ok(serde_json::from_reader(io::BufReader::new(
        fs::File::open(path)?,
    ))?)
}

fn write<T: Serialize>(path: &Path, data: &T) -> io::Result<()> {
    let parent = path.parent().unwrap();
    fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    {
        let mut writer = io::BufWriter::new(tmp.as_file_mut());
        serde_json::to_writer(&mut writer, data)?;
        writer.flush()?;
    }
    tmp.as_file().sync_all()?;
    // A Windows reader can briefly deny replacement of the destination file.
    // Keep the completed temporary file and retry the same atomic rename.
    let mut remaining = 4;
    loop {
        match tmp.persist(path) {
            Ok(_) => return Ok(()),
            Err(e)
                if cfg!(windows)
                    && matches!(e.error.raw_os_error(), Some(5 | 32 | 33))
                    && remaining > 0 =>
            {
                tmp = e.file;
                remaining -= 1;
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            Err(e) => return Err(e.error),
        }
    }
}

impl Store {
    pub fn discover() -> Self {
        if let Some(path) = env::var_os("MINE_DATA_DIR") {
            return Self(path.into());
        }
        let base = env::var_os("LOCALAPPDATA")
            .or_else(|| env::var_os("XDG_DATA_HOME"))
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .unwrap_or_else(|| PathBuf::from("."));
        Self(base.join("MineVoxel"))
    }
    pub fn settings(&self) -> io::Result<Settings> {
        match read::<Settings>(&self.0.join("settings.json")) {
            Ok(mut s) => {
                s.sanitize();
                Ok(s)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(e) => Err(e),
        }
    }
    pub fn save_settings(&self, s: &Settings) -> io::Result<()> {
        write(&self.0.join("settings.json"), s)
    }
    fn world_path(&self, id: &str) -> PathBuf {
        self.0.join("worlds").join(format!("{id}.json"))
    }
    pub fn load(&self, id: &str) -> io::Result<Save> {
        let save: Save = read(&self.world_path(id))?;
        if !matches!(save.version, 1..=7) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Неизвестная версия мира",
            ));
        }
        Ok(save)
    }
    pub fn save(&self, id: &str, save: &Save) -> io::Result<()> {
        write(&self.world_path(id), save)
    }
    pub fn delete(&self, id: &str) -> io::Result<()> {
        if Path::new(id).file_name().and_then(|n| n.to_str()) != Some(id) || id.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Некорректное имя файла мира",
            ));
        }
        fs::remove_file(self.world_path(id))
    }
    pub fn worlds(&self) -> io::Result<Vec<Entry>> {
        let dir = self.0.join("worlds");
        fs::create_dir_all(&dir)?;
        let mut entries = Vec::new();
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let data = match self.load(id) {
                Ok(save) => save,
                Err(error) => {
                    eprintln!("Mine: skipping {}: {error}", path.display());
                    continue;
                }
            };
            entries.push(Entry {
                id: id.to_owned(),
                name: data.name,
                seed: data.seed,
            });
        }
        entries.sort_by(|a, b| b.id.cmp(&a.id));
        Ok(entries)
    }
}
