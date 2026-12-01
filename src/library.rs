use std::{
    collections::HashSet,
    error::Error,
    fmt,
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Cursor, Read, Write},
    path::{Path, PathBuf},
};

use image::{DynamicImage, ImageDecoder, Limits, RgbaImage, codecs::png::PngDecoder};
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;
use uuid::Uuid;

const FORMAT_VERSION: u32 = 1;
const LIBRARY_FILE: &str = "library.json";
const MAX_PNG_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    #[default]
    System,
    Russian,
    English,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ArmModel {
    #[default]
    Classic,
    Slim,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CapeChoice {
    #[default]
    Keep,
    Hide,
    Owned {
        id: String,
        label: String,
    },
    Named {
        label: String,
    },
}

impl CapeChoice {
    pub fn is_explicit(&self) -> bool {
        matches!(self, Self::Hide | Self::Owned { .. })
    }

    fn normalized(self) -> Result<Self, LibraryError> {
        match self {
            Self::Owned { id, label } if !id.trim().is_empty() && !label.trim().is_empty() => {
                Ok(Self::Owned {
                    id: id.trim().to_owned(),
                    label: label.trim().to_owned(),
                })
            }
            Self::Named { label } if !label.trim().is_empty() => Ok(Self::Named {
                label: label.trim().to_owned(),
            }),
            Self::Keep | Self::Hide => Ok(self),
            Self::Owned { .. } | Self::Named { .. } => Err(LibraryError::InvalidCape),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub skin_file: String,
    pub model: ArmModel,
    pub cape: CapeChoice,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct LibraryData {
    version: u32,
    pub presets: Vec<Preset>,
    pub language: Language,
}

impl Default for LibraryData {
    fn default() -> Self {
        Self {
            version: FORMAT_VERSION,
            presets: Vec::new(),
            language: Language::default(),
        }
    }
}

impl LibraryData {
    fn validate(&self) -> Result<(), LibraryError> {
        let mut seen_ids = HashSet::new();
        if self.version != FORMAT_VERSION
            || self.presets.iter().any(|preset| {
                !is_asset_id(&preset.id)
                    || !seen_ids.insert(&preset.id)
                    || !is_skin_filename(&preset.skin_file)
                    || preset.name.trim().is_empty()
                    || preset.cape.clone().normalized().is_err()
            })
        {
            return Err(LibraryError::InvalidLibrary);
        }
        Ok(())
    }
}

pub struct Library {
    root: PathBuf,
    pub data: LibraryData,
    _write_lock: File,
}

impl Library {
    pub fn load() -> Result<Self, LibraryError> {
        let directory = dirs::data_local_dir().ok_or(LibraryError::NoDataDirectory)?;
        Self::load_at(directory.join("Skin Presets"))
    }

    pub fn load_at(root: PathBuf) -> Result<Self, LibraryError> {
        fs::create_dir_all(&root)?;
        let write_lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join("library.lock"))?;
        match write_lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err(LibraryError::InUse),
            Err(TryLockError::Error(error)) => return Err(error.into()),
        }

        let data = match File::open(root.join(LIBRARY_FILE)) {
            Ok(file) => serde_json::from_reader(file)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => LibraryData::default(),
            Err(error) => return Err(error.into()),
        };
        data.validate()?;
        fs::create_dir_all(root.join("skins"))?;

        Ok(Self {
            root,
            data,
            _write_lock: write_lock,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn skin_path(&self, preset: &Preset) -> Result<PathBuf, LibraryError> {
        if !is_skin_filename(&preset.skin_file) {
            return Err(LibraryError::InvalidLibrary);
        }
        Ok(self.root.join("skins").join(&preset.skin_file))
    }

    pub fn read_skin(&self, preset: &Preset) -> Result<Vec<u8>, LibraryError> {
        read_skin_file(&self.skin_path(preset)?)
    }

    pub fn save(&self) -> Result<(), LibraryError> {
        self.write_data(&self.data)
    }

    pub fn upsert(
        &mut self,
        id: Option<&str>,
        name: &str,
        skin: &[u8],
        model: ArmModel,
        cape: CapeChoice,
    ) -> Result<Preset, LibraryError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(LibraryError::EmptyName);
        }
        let cape = cape.normalized()?;
        validate_skin(skin)?;

        let edit_index = id.map(|id| self.preset_index(id)).transpose()?;
        let previous = edit_index.map(|index| self.data.presets[index].clone());
        let unchanged_file = previous
            .as_ref()
            .filter(|preset| self.read_skin(preset).is_ok_and(|bytes| bytes == skin))
            .map(|preset| preset.skin_file.clone());
        let preset = Preset {
            id: id.map(str::to_owned).unwrap_or_else(new_asset_id),
            name: name.to_owned(),
            skin_file: unchanged_file
                .clone()
                .unwrap_or_else(|| format!("{}.png", new_asset_id())),
            model,
            cape,
        };
        let mut data = self.data.clone();
        match edit_index {
            Some(index) => data.presets[index] = preset.clone(),
            None => data.presets.push(preset.clone()),
        }

        let new_path = self.skin_path(&preset)?;
        if unchanged_file.is_none() {
            atomic_write(&new_path, skin)?;
        }
        if let Err(error) = self.write_data(&data) {
            if unchanged_file.is_none() {
                let _ = fs::remove_file(new_path);
            }
            return Err(error);
        }

        self.data = data;
        if let Some(previous) = previous {
            self.remove_unused_skin(&previous);
        }
        Ok(preset)
    }

    pub fn move_preset(
        &mut self,
        id: &str,
        target_id: &str,
        after: bool,
    ) -> Result<(), LibraryError> {
        let source = self.preset_index(id)?;
        let insertion_point = self.preset_index(target_id)? + usize::from(after);
        // Removing the source shifts later insertion points left.
        let destination = insertion_point - usize::from(source < insertion_point);
        if destination == source {
            return Ok(());
        }

        let mut data = self.data.clone();
        let preset = data.presets.remove(source);
        data.presets.insert(destination, preset);
        self.write_data(&data)?;
        self.data = data;
        Ok(())
    }

    pub fn remove(&mut self, id: &str) -> Result<(), LibraryError> {
        let index = self.preset_index(id)?;
        let mut data = self.data.clone();
        let removed = data.presets.remove(index);
        self.write_data(&data)?;
        self.data = data;
        self.remove_unused_skin(&removed);
        Ok(())
    }

    fn preset_index(&self, id: &str) -> Result<usize, LibraryError> {
        self.data
            .presets
            .iter()
            .position(|preset| preset.id == id)
            .ok_or(LibraryError::MissingPreset)
    }

    fn write_data(&self, data: &LibraryData) -> Result<(), LibraryError> {
        data.validate()?;
        let json = serde_json::to_vec_pretty(data)?;
        atomic_write(&self.root.join(LIBRARY_FILE), &json)
    }

    fn remove_unused_skin(&self, removed: &Preset) {
        let is_used = self
            .data
            .presets
            .iter()
            .any(|preset| preset.skin_file == removed.skin_file);
        if !is_used && let Ok(path) = self.skin_path(removed) {
            let _ = fs::remove_file(path);
        }
    }
}

pub fn read_skin_file(path: &Path) -> Result<Vec<u8>, LibraryError> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_PNG_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    validate_skin(&bytes)?;
    Ok(bytes)
}

pub fn validate_skin(bytes: &[u8]) -> Result<RgbaImage, LibraryError> {
    if bytes.len() > MAX_PNG_BYTES {
        return Err(LibraryError::SkinTooLarge);
    }
    let mut limits = Limits::default();
    limits.max_alloc = Some(16 * 1024 * 1024);
    let decoder = PngDecoder::with_limits(Cursor::new(bytes), limits)
        .map_err(|_| LibraryError::InvalidSkin)?;
    let (width, height) = decoder.dimensions();
    if width != 64 || !matches!(height, 32 | 64) {
        return Err(LibraryError::UnsupportedSize { width, height });
    }
    DynamicImage::from_decoder(decoder)
        .map(|decoded| decoded.into_rgba8())
        .map_err(|_| LibraryError::InvalidSkin)
}

fn new_asset_id() -> String {
    Uuid::new_v4().simple().to_string()
}

fn is_asset_id(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn is_skin_filename(value: &str) -> bool {
    value.strip_suffix(".png").is_some_and(is_asset_id)
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), LibraryError> {
    let directory = path.parent().ok_or(LibraryError::InvalidLibrary)?;
    let mut temporary = NamedTempFile::new_in(directory)?;
    temporary.write_all(bytes)?;
    temporary.as_file().sync_all()?;
    temporary.persist(path).map_err(|error| error.error)?;
    Ok(())
}

#[derive(Debug)]
pub enum LibraryError {
    NoDataDirectory,
    InvalidSkin,
    UnsupportedSize { width: u32, height: u32 },
    SkinTooLarge,
    EmptyName,
    InvalidCape,
    MissingPreset,
    InvalidLibrary,
    InUse,
    Io(io::Error),
    Json(serde_json::Error),
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoDataDirectory => {
                f.write_str("Could not find the local application data folder.")
            }
            Self::InvalidSkin => f.write_str("Choose a valid Minecraft PNG skin."),
            Self::UnsupportedSize { width, height } => write!(
                f,
                "This skin is {width} × {height}. Choose a PNG measuring 64 × 64 or 64 × 32."
            ),
            Self::SkinTooLarge => f.write_str("Choose a PNG smaller than 8 MB."),
            Self::EmptyName => f.write_str("Enter a name for the preset."),
            Self::InvalidCape => f.write_str("Choose a cape or enter its name."),
            Self::MissingPreset => f.write_str("The preset no longer exists."),
            Self::InvalidLibrary => {
                f.write_str("The preset library is damaged or from an unsupported version.")
            }
            Self::InUse => {
                f.write_str("The preset library is open in another Skin Presets window.")
            }
            Self::Io(error) => write!(f, "Could not access the preset files. {error}"),
            Self::Json(error) => write!(f, "Could not read the preset library. {error}"),
        }
    }
}

impl Error for LibraryError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Json(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for LibraryError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for LibraryError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ColorType, ImageEncoder, codecs::png::PngEncoder};

    fn skin(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let pixels = color.repeat((width * height) as usize);
        PngEncoder::new(&mut bytes)
            .write_image(&pixels, width, height, ColorType::Rgba8.into())
            .unwrap();
        bytes
    }

    #[test]
    fn accepts_modern_and_legacy_pngs() {
        for height in [32, 64] {
            let bytes = skin(64, height, [20, 30, 100, 255]);
            let decoded = validate_skin(&bytes).unwrap();
            assert_eq!(decoded.dimensions(), (64, height));
            assert_eq!(decoded.get_pixel(0, 0).0, [20, 30, 100, 255]);
        }
    }

    #[test]
    fn rejects_non_png_and_unsupported_dimensions() {
        assert!(matches!(
            validate_skin(b"not a PNG"),
            Err(LibraryError::InvalidSkin)
        ));
        let bytes = skin(128, 64, [20, 30, 100, 255]);
        assert!(matches!(
            validate_skin(&bytes),
            Err(LibraryError::UnsupportedSize {
                width: 128,
                height: 64
            })
        ));
    }

    #[test]
    fn keeps_skin_files_and_preset_settings_across_restarts() {
        let directory = tempfile::tempdir().unwrap();
        let bytes = skin(64, 32, [100, 50, 30, 255]);
        let mut library = Library::load_at(directory.path().to_path_buf()).unwrap();
        library.data.language = Language::Russian;
        let preset = library
            .upsert(
                None,
                "  Лес  ",
                &bytes,
                ArmModel::Slim,
                CapeChoice::Owned {
                    id: "reward-7".into(),
                    label: "Reward".into(),
                },
            )
            .unwrap();
        drop(library);

        let library = Library::load_at(directory.path().to_path_buf()).unwrap();
        assert_eq!(library.data.language, Language::Russian);
        assert_eq!(library.data.presets[0].name, "Лес");
        assert_eq!(library.data.presets[0].model, ArmModel::Slim);
        assert_eq!(
            library.data.presets[0].cape,
            CapeChoice::Owned {
                id: "reward-7".into(),
                label: "Reward".into()
            }
        );
        assert_eq!(library.read_skin(&preset).unwrap(), bytes);
    }

    #[test]
    fn ignores_legacy_client_id_when_resaving_library() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(LIBRARY_FILE);
        fs::write(
            &path,
            br#"{"version":1,"language":"russian","client_id":"old-desktop-id"}"#,
        )
        .unwrap();

        let library = Library::load_at(directory.path().to_path_buf()).unwrap();
        assert_eq!(library.data.language, Language::Russian);
        library.save().unwrap();

        let stored: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert!(stored.get("client_id").is_none());
    }

    #[test]
    fn persists_moves_before_and_after_other_presets() {
        let directory = tempfile::tempdir().unwrap();
        let mut library = Library::load_at(directory.path().to_path_buf()).unwrap();
        let bytes = skin(64, 64, [20, 30, 100, 255]);
        let [first, second, third] = ["First", "Second", "Third"].map(|name| {
            library
                .upsert(None, name, &bytes, ArmModel::Classic, CapeChoice::Keep)
                .unwrap()
        });

        library.move_preset(&first.id, &third.id, true).unwrap();
        assert_eq!(
            library.data.presets,
            vec![second.clone(), third.clone(), first.clone()]
        );
        library.move_preset(&third.id, &second.id, false).unwrap();
        drop(library);

        let reopened = Library::load_at(directory.path().to_path_buf()).unwrap();
        assert_eq!(reopened.data.presets, vec![third, second, first]);
    }

    #[test]
    fn validates_move_ids_and_skips_an_unchanged_order() {
        let directory = tempfile::tempdir().unwrap();
        let mut library = Library::load_at(directory.path().to_path_buf()).unwrap();
        let bytes = skin(64, 64, [20, 30, 100, 255]);
        let [first, second] = ["First", "Second"].map(|name| {
            library
                .upsert(None, name, &bytes, ArmModel::Classic, CapeChoice::Keep)
                .unwrap()
        });

        // Make a metadata write fail so the successful no-op moves prove they skip it.
        let metadata = directory.path().join(LIBRARY_FILE);
        fs::remove_file(&metadata).unwrap();
        fs::create_dir(&metadata).unwrap();
        library.move_preset(&first.id, &second.id, false).unwrap();
        library.move_preset(&second.id, &second.id, true).unwrap();
        assert!(matches!(
            library.move_preset(&first.id, "missing", true),
            Err(LibraryError::MissingPreset)
        ));
        assert!(matches!(
            library.move_preset("missing", &second.id, true),
            Err(LibraryError::MissingPreset)
        ));
        assert!(library.move_preset(&first.id, &second.id, true).is_err());
        assert_eq!(library.data.presets, vec![first, second]);
    }

    #[test]
    fn invalid_edit_leaves_the_stored_preset_usable() {
        let directory = tempfile::tempdir().unwrap();
        let mut library = Library::load_at(directory.path().to_path_buf()).unwrap();
        let bytes = skin(64, 64, [200, 0, 0, 255]);
        let initial = library
            .upsert(
                None,
                "Original",
                &bytes,
                ArmModel::Classic,
                CapeChoice::Keep,
            )
            .unwrap();
        assert!(matches!(
            library.upsert(
                Some(&initial.id),
                "Edited",
                b"broken",
                ArmModel::Slim,
                CapeChoice::Hide
            ),
            Err(LibraryError::InvalidSkin)
        ));
        drop(library);

        let library = Library::load_at(directory.path().to_path_buf()).unwrap();
        assert_eq!(library.data.presets[0].name, "Original");
        assert_eq!(library.read_skin(&library.data.presets[0]).unwrap(), bytes);
    }

    #[test]
    fn replaces_and_removes_preset_by_stable_id() {
        let directory = tempfile::tempdir().unwrap();
        let mut library = Library::load_at(directory.path().to_path_buf()).unwrap();
        let first = skin(64, 64, [1, 2, 3, 255]);
        let changed = skin(64, 64, [10, 20, 30, 255]);
        let initial = library
            .upsert(None, "First", &first, ArmModel::Classic, CapeChoice::Keep)
            .unwrap();
        let updated = library
            .upsert(
                Some(&initial.id),
                "Second",
                &changed,
                ArmModel::Slim,
                CapeChoice::Named {
                    label: "  Festival  ".into(),
                },
            )
            .unwrap();
        assert_eq!(updated.id, initial.id);
        assert_eq!(
            updated.cape,
            CapeChoice::Named {
                label: "Festival".into()
            }
        );
        assert_eq!(library.read_skin(&updated).unwrap(), changed);
        assert!(!library.skin_path(&initial).unwrap().exists());

        library.remove(&updated.id).unwrap();
        assert!(!library.skin_path(&updated).unwrap().exists());
        drop(library);
        assert!(
            Library::load_at(directory.path().to_path_buf())
                .unwrap()
                .data
                .presets
                .is_empty()
        );
    }

    #[test]
    fn blocks_simultaneous_writers_and_reopens_when_the_first_exits() {
        let directory = tempfile::tempdir().unwrap();
        let library = Library::load_at(directory.path().to_path_buf()).unwrap();
        assert!(matches!(
            Library::load_at(directory.path().to_path_buf()),
            Err(LibraryError::InUse)
        ));
        drop(library);
        assert!(Library::load_at(directory.path().to_path_buf()).is_ok());
    }
}
