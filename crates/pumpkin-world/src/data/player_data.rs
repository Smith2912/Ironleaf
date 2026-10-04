use pumpkin_nbt::compound::NbtCompound;
use std::fs::{File, OpenOptions, create_dir_all, remove_file, rename};
use std::io;
use std::path::PathBuf;
use tracing::{debug, error};
use uuid::Uuid;

/// Manages the storage and retrieval of player data from disk and memory cache.
///
/// This struct provides functions to load and save player data to/from NBT files,
/// with a memory cache to handle player disconnections temporarily.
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
    /// Creates a new `PlayerDataStorage` with the specified data path and cache expiration time.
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

    /// Loads player data from NBT file or cache.
    ///
    /// This function first checks if player data exists in the cache.
    /// If not, it attempts to load the data from a .dat file on disk.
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

        // If not in cache, load from disk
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

    /// Saves player data to NBT file and updates cache.
    ///
    /// This function saves the player's data to a .dat file on disk and also
    /// updates the in-memory cache with the latest data.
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
