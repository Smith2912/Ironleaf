use pumpkin_nbt::compound::NbtCompound;
use std::fs::{File, OpenOptions, create_dir_all, remove_file, rename};
use std::io;
use std::path::PathBuf;
use tracing::{debug, error};
use uuid::Uuid;

/// Stores and retrieves player data as gzip-compressed NBT files.
pub struct PlayerDataStorage {
    /// Path to the directory where player data is stored
    data_path: PathBuf,
    /// Whether player data saving is enabled
    save_enabled: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum PlayerDataError {
    #[error("IO error: {0}")]
    Io(#[from] io::Error),
    #[error("NBT error: {0}")]
    Nbt(String),
}

impl PlayerDataStorage {
    /// Creates storage with the specified data path and saving policy.
    pub fn new(data_path: impl Into<PathBuf>, enabled: bool) -> Self {
        let path = data_path.into();
        if !path.exists()
            && let Err(e) = create_dir_all(&path)
        {
            error!(
                "Failed to create player data directory at {}: {e}",
                path.display()
            );
        }

        Self {
            data_path: path,
            save_enabled: enabled,
        }
    }

    #[must_use]
    pub const fn get_data_path(&self) -> &PathBuf {
        &self.data_path
    }

    #[must_use]
    pub const fn is_save_enabled(&self) -> bool {
        self.save_enabled
    }

    pub const fn set_save_enabled(&mut self, enabled: bool) {
        self.save_enabled = enabled;
    }

    /// Returns the path for a player's data file based on their UUID.
    #[must_use]
    pub fn get_player_data_path(&self, uuid: &Uuid) -> PathBuf {
        self.get_data_path().join(format!("{uuid}.dat"))
    }

    /// Loads player data from its .dat file on disk.
    ///
    /// # Arguments
    ///
    /// * `uuid` - The UUID of the player to load data for.
    ///
    /// # Returns
    ///
    /// A Result containing either the player's NBT data or an error.
    pub fn load_player_data(&self, uuid: &Uuid) -> Result<(bool, NbtCompound), PlayerDataError> {
        // If player data saving is disabled, return empty data
        if !self.is_save_enabled() {
            return Ok((false, NbtCompound::new()));
        }

        let path = self.get_player_data_path(uuid);
        if !path.exists() {
            debug!("No player data file found for {uuid}");
            return Ok((false, NbtCompound::new()));
        }

        let file = match File::open(&path) {
            Ok(file) => file,
            Err(e) => {
                error!("Failed to open player data file for {uuid}: {e}");
                return Err(PlayerDataError::Io(e));
            }
        };

        match pumpkin_nbt::nbt_compress::read_gzip_compound_tag(file) {
            Ok(nbt) => {
                debug!("Loaded player data for {uuid} from disk");
                Ok((true, nbt))
            }
            Err(e) => {
                error!("Failed to read player data for {uuid}: {e}");
                Err(PlayerDataError::Nbt(e.to_string()))
            }
        }
    }

    /// Saves player data by replacing its .dat file with a completed temporary file.
    ///
    /// Validation and write failures leave the existing save intact. The temporary
    /// file is synced before replacement; the parent directory is not synced.
    ///
    /// # Arguments
    ///
    /// * `uuid` - The UUID of the player to save data for.
    /// * `data` - The NBT compound data to save.
    ///
    /// # Returns
    ///
    /// A Result indicating success or the error that occurred.
    pub fn save_player_data(&self, uuid: &Uuid, data: NbtCompound) -> Result<(), PlayerDataError> {
        self.save_player_data_impl(uuid, data, |data, file| {
            pumpkin_nbt::nbt_compress::write_gzip_compound_tag(data, file)
                .map_err(|e| PlayerDataError::Nbt(e.to_string()))
        })
    }

    // This seam injects a writer fault in tests, while retaining the production
    // open/write/commit path. It is absent from non-test public APIs.
    #[cfg(test)]
    pub(crate) fn save_with_writer_for_test<F>(
        &self,
        uuid: &Uuid,
        data: NbtCompound,
        write: F,
    ) -> Result<(), PlayerDataError>
    where
        F: FnOnce(NbtCompound, &mut File) -> Result<(), PlayerDataError>,
    {
        self.save_player_data_impl(uuid, data, write)
    }

    fn save_player_data_impl<F>(
        &self,
        uuid: &Uuid,
        data: NbtCompound,
        write: F,
    ) -> Result<(), PlayerDataError>
    where
        F: FnOnce(NbtCompound, &mut File) -> Result<(), PlayerDataError>,
    {
        // Skip saving if disabled in config
        if !self.is_save_enabled() {
            return Ok(());
        }

        // The gzip helper's byte-vector serializer discards NBT errors. Validate
        // the compound before opening (and truncating) a previously valid save.
        let mut validation = pumpkin_nbt::serializer::NbtWriteHelperJava::new(io::sink());
        if let Err(e) = data.clone().serialize_content(&mut validation) {
            error!("Failed to serialize player data for {uuid}: {e}");
            return Err(PlayerDataError::Nbt(e.to_string()));
        }

        let path = self.get_player_data_path(uuid);

        // Ensure parent directory exists
        if let Some(parent) = path.parent()
            && let Err(e) = create_dir_all(parent)
        {
            error!("Failed to create player data directory for {uuid}: {e}");
            return Err(PlayerDataError::Io(e));
        }

        // A unique same-directory file keeps a failed write from truncating the
        // current save. create_new prevents overwriting a file we do not own.
        let temporary = path.with_file_name(format!(".{uuid}.{}.tmp", Uuid::new_v4()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        let result =
            write(data, &mut file).and_then(|()| file.sync_all().map_err(PlayerDataError::Io));
        // Windows replacement requires closing our own temporary file handle.
        drop(file);
        let result = result.and_then(|()| rename(&temporary, &path).map_err(PlayerDataError::Io));
        if let Err(e) = result {
            if let Err(cleanup) = remove_file(&temporary) {
                error!("Failed to remove temporary player save for {uuid}: {cleanup}");
            }
            error!("Failed to commit player data for {uuid}: {e}");
            return Err(e);
        }
        debug!("Saved player data for {uuid} to disk");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{PlayerDataError, PlayerDataStorage};
    use pumpkin_nbt::compound::NbtCompound;
    use pumpkin_nbt::tag::NbtTag;
    use std::fs;
    use std::io::{self, Read, Write};
    use std::path::Path;
    use tempfile::tempdir;
    use uuid::Uuid;

    type TestResult = Result<(), Box<dyn std::error::Error>>;
    const PLAYER: Uuid = Uuid::from_u128(1);

    fn fixture(revision: i32) -> NbtCompound {
        let mut data = NbtCompound::new();
        data.put_int("revision", revision);
        let mut nested = NbtCompound::new();
        nested.put_string("label", "synthetic \u{0} \u{1f332}".to_owned());
        data.put_compound("nested", nested);
        data
    }

    fn entries(path: &Path) -> io::Result<Vec<std::ffi::OsString>> {
        let mut names = fs::read_dir(path)?
            .map(|entry| entry.map(|entry| entry.file_name()))
            .collect::<io::Result<Vec<_>>>()?;
        names.sort();
        Ok(names)
    }

    #[test]
    fn player_save_named_java_nbt_bytes() -> TestResult {
        let directory = tempdir()?;
        let storage = PlayerDataStorage::new(directory.path(), true);
        let mut data = NbtCompound::new();
        data.put_int("revision", 7);
        storage.save_player_data(&PLAYER, data)?;
        let file = fs::File::open(storage.get_player_data_path(&PLAYER))?;
        let mut uncompressed = Vec::new();
        flate2::read::GzDecoder::new(file).read_to_end(&mut uncompressed)?;
        // Compound, empty root name, int tag named "revision", big-endian 7, end.
        assert_eq!(
            uncompressed,
            [
                10, 0, 0, 3, 0, 8, b'r', b'e', b'v', b'i', b's', b'i', b'o', b'n', 0, 0, 0, 7, 0
            ]
        );
        Ok(())
    }

    #[test]
    fn player_save_first_and_repeated_replacement_reload() -> TestResult {
        let directory = tempdir()?;
        let storage = PlayerDataStorage::new(directory.path(), true);
        assert!(!storage.load_player_data(&PLAYER)?.0);

        for revision in [1, 2, 3] {
            storage.save_player_data(&PLAYER, fixture(revision))?;
            let fresh = PlayerDataStorage::new(directory.path(), true);
            let (found, loaded) = fresh.load_player_data(&PLAYER)?;
            assert!(found);
            assert_eq!(loaded, fixture(revision));
            assert_eq!(
                entries(directory.path())?,
                vec![
                    storage
                        .get_player_data_path(&PLAYER)
                        .file_name()
                        .ok_or("no filename")?
                        .to_owned()
                ]
            );
        }
        // Reads must consult disk rather than retain a stale in-memory snapshot.
        fs::remove_file(storage.get_player_data_path(&PLAYER))?;
        assert!(!storage.load_player_data(&PLAYER)?.0);
        Ok(())
    }

    #[test]
    fn player_save_partial_write_preserves_old_file_and_cleans_owned_temp() -> TestResult {
        let directory = tempdir()?;
        let storage = PlayerDataStorage::new(directory.path(), true);
        storage.save_player_data(&PLAYER, fixture(1))?;
        let destination = storage.get_player_data_path(&PLAYER);
        let original = fs::read(&destination)?;
        let foreign = directory.path().join(format!(".{PLAYER}.foreign.tmp"));
        fs::write(&foreign, b"unowned sentinel")?;
        let before = entries(directory.path())?;

        let result = storage.save_with_writer_for_test(&PLAYER, fixture(2), |_, file| {
            assert_eq!(fs::read(&destination)?, original);
            assert_eq!(entries(directory.path())?.len(), before.len() + 1);
            file.write_all(b"partial gzip payload")?;
            assert_eq!(fs::read(&destination)?, original);
            Err(PlayerDataError::Io(io::Error::other(
                "injected partial write",
            )))
        });
        assert!(matches!(result, Err(PlayerDataError::Io(ref error))
            if error.to_string() == "injected partial write"));
        assert_eq!(fs::read(&destination)?, original);
        assert_eq!(storage.load_player_data(&PLAYER)?.1, fixture(1));
        assert_eq!(fs::read(&foreign)?, b"unowned sentinel");
        assert_eq!(entries(directory.path())?, before);

        storage.save_player_data(&PLAYER, fixture(2))?;
        assert_eq!(storage.load_player_data(&PLAYER)?.1, fixture(2));
        assert_eq!(entries(directory.path())?, before);
        Ok(())
    }

    #[test]
    fn player_save_named_end_rejection_preserves_previous_save() -> TestResult {
        let directory = tempdir()?;
        let storage = PlayerDataStorage::new(directory.path(), true);
        storage.save_player_data(&PLAYER, fixture(1))?;
        let destination = storage.get_player_data_path(&PLAYER);
        let original = fs::read(&destination)?;
        let foreign = directory.path().join(format!(".{PLAYER}.foreign.tmp"));
        fs::write(&foreign, b"unowned sentinel")?;
        let before = entries(directory.path())?;

        let mut components = NbtCompound::new();
        components.put("minecraft:attribute_modifiers", NbtTag::End);
        let mut invalid = fixture(2);
        invalid.put_compound("components", components);
        let result = storage.save_player_data(&PLAYER, invalid.clone());
        assert!(matches!(result, Err(PlayerDataError::Nbt(ref message))
            if message.contains("named end tag")));
        assert_eq!(fs::read(&destination)?, original);
        assert_eq!(storage.load_player_data(&PLAYER)?.1, fixture(1));
        assert_eq!(fs::read(&foreign)?, b"unowned sentinel");
        assert_eq!(entries(directory.path())?, before);

        let mut writer_called = false;
        let result = storage.save_with_writer_for_test(&PLAYER, invalid, |_, _| {
            writer_called = true;
            Ok(())
        });
        assert!(matches!(result, Err(PlayerDataError::Nbt(_))));
        assert!(!writer_called);
        assert_eq!(fs::read(&destination)?, original);
        assert_eq!(entries(directory.path())?, before);
        Ok(())
    }

    #[test]
    fn player_save_validation_rejects_before_open_or_writer() -> TestResult {
        let directory = tempdir()?;
        let storage = PlayerDataStorage::new(directory.path(), true);
        storage.save_player_data(&PLAYER, fixture(1))?;
        let destination = storage.get_player_data_path(&PLAYER);
        let original = fs::read(&destination)?;
        let before = entries(directory.path())?;
        let mut invalid = fixture(2);
        invalid.put_string("too_long", "a".repeat(usize::from(u16::MAX) + 1));
        let mut writer_called = false;

        let result = storage.save_with_writer_for_test(&PLAYER, invalid, |_, _| {
            writer_called = true;
            Ok(())
        });
        assert!(matches!(result, Err(PlayerDataError::Nbt(_))));
        assert!(!writer_called);
        assert_eq!(fs::read(&destination)?, original);
        assert_eq!(storage.load_player_data(&PLAYER)?.1, fixture(1));
        assert_eq!(entries(directory.path())?, before);
        Ok(())
    }

    #[test]
    fn player_save_writer_finishes_before_replacement() -> TestResult {
        let directory = tempdir()?;
        let storage = PlayerDataStorage::new(directory.path(), true);
        storage.save_player_data(&PLAYER, fixture(1))?;
        let original = fs::read(storage.get_player_data_path(&PLAYER))?;
        storage.save_with_writer_for_test(&PLAYER, fixture(2), |data, file| {
            assert_eq!(storage.load_player_data(&PLAYER)?.1, fixture(1));
            pumpkin_nbt::nbt_compress::write_gzip_compound_tag(data, file)
                .map_err(|error| PlayerDataError::Nbt(error.to_string()))?;
            assert_eq!(fs::read(storage.get_player_data_path(&PLAYER))?, original);
            Ok(())
        })?;
        assert_eq!(storage.load_player_data(&PLAYER)?.1, fixture(2));
        assert_eq!(entries(directory.path())?.len(), 1);
        Ok(())
    }

    #[test]
    fn player_save_failed_rename_cleans_temp_and_preserves_destination() -> TestResult {
        let directory = tempdir()?;
        let storage = PlayerDataStorage::new(directory.path(), true);
        let destination = storage.get_player_data_path(&PLAYER);
        fs::create_dir(&destination)?;
        let sentinel = destination.join("sentinel");
        fs::write(&sentinel, b"destination directory must survive")?;
        let before = entries(directory.path())?;
        let mut writer_called = false;
        let result = storage.save_with_writer_for_test(&PLAYER, fixture(1), |data, file| {
            writer_called = true;
            pumpkin_nbt::nbt_compress::write_gzip_compound_tag(data, file)
                .map_err(|error| PlayerDataError::Nbt(error.to_string()))
        });
        assert!(writer_called);
        assert!(matches!(result, Err(PlayerDataError::Io(_))));
        assert_eq!(fs::read(sentinel)?, b"destination directory must survive");
        assert_eq!(entries(directory.path())?, before);
        Ok(())
    }
}
