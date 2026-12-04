//! Atomic JSON persistence for profiles and the application configuration.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::model::{AppConfig, Profile};

/// A directory-backed profile store.
#[derive(Debug, Clone)]
pub struct ProfileStore {
    root: PathBuf,
}

impl ProfileStore {
    /// Creates a store rooted at `root`.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Returns the store root.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Returns the directory holding the profile files.
    #[must_use]
    pub fn profiles_dir(&self) -> PathBuf {
        self.root.join("profiles")
    }

    /// Returns the path of the application configuration file.
    #[must_use]
    pub fn config_path(&self) -> PathBuf {
        self.root.join("config.json")
    }

    /// Creates the store directories.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Io`] when the directories cannot be created.
    pub fn ensure_dirs(&self) -> Result<()> {
        fs::create_dir_all(self.profiles_dir())?;
        Ok(())
    }

    /// Lists every stored profile, sorted by name.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Io`] when the directory cannot be read and
    /// [`Error::Json`] when a profile file is malformed.
    pub fn list(&self) -> Result<Vec<Profile>> {
        let directory = self.profiles_dir();
        if !directory.exists() {
            return Ok(Vec::new());
        }
        let mut profiles = Vec::new();
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|value| value.to_str()) != Some("json") {
                continue;
            }
            let bytes = fs::read(&path)?;
            profiles.push(serde_json::from_slice(&bytes)?);
        }
        profiles.sort_by(|left: &Profile, right: &Profile| left.name.cmp(&right.name));
        Ok(profiles)
    }

    /// Loads a single profile.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidId`] for an unsafe identifier and
    /// [`Error::ProfileNotFound`] when the file is missing.
    pub fn load(&self, id: &str) -> Result<Profile> {
        let path = self.profile_path(id)?;
        if !path.exists() {
            return Err(Error::ProfileNotFound(id.to_owned()));
        }
        let bytes = fs::read(path)?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    /// Writes a profile atomically.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidId`] for an unsafe identifier and
    /// [`Error::Io`] when the write or rename fails.
    pub fn save(&self, profile: &Profile) -> Result<()> {
        let path = self.profile_path(&profile.id)?;
        let bytes = serde_json::to_vec_pretty(profile)?;
        write_atomic(&path, &bytes)
    }

    /// Deletes a profile.
    ///
    /// # Errors
    ///
    /// Returns [`Error::ProfileNotFound`] when the file is missing.
    pub fn delete(&self, id: &str) -> Result<()> {
        let path = self.profile_path(id)?;
        if !path.exists() {
            return Err(Error::ProfileNotFound(id.to_owned()));
        }
        fs::remove_file(path)?;
        Ok(())
    }

    /// Loads the application configuration, falling back to defaults.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Json`] when the file exists but is malformed.
    pub fn load_config(&self) -> Result<AppConfig> {
        let path = self.config_path();
        if !path.exists() {
            return Ok(AppConfig::default());
        }
        let bytes = fs::read(path)?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    /// Writes the application configuration atomically.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Io`] when the write or rename fails.
    pub fn save_config(&self, config: &AppConfig) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(config)?;
        write_atomic(&self.config_path(), &bytes)
    }

    fn profile_path(&self, id: &str) -> Result<PathBuf> {
        if !is_safe_id(id) {
            return Err(Error::InvalidId(id.to_owned()));
        }
        Ok(self.profiles_dir().join(format!("{id}.json")))
    }
}

fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '-' || character == '_'
        })
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension("json.tmp");
    {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    fs::rename(&temporary, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Lighting;
    use rawm_protocol::mouse::MouseParam;

    fn temp_store(name: &str) -> ProfileStore {
        // The workspace `target/` directory is always writable, unlike the
        // platform temp directory which may be redirected by the sandbox.
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-tmp")
            .join(format!("profiles-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        ProfileStore::new(root)
    }

    #[test]
    fn save_and_load_round_trip() {
        let store = temp_store("round-trip");
        store.ensure_dirs().expect("dirs");
        let mut profile = Profile::new("gaming", "Gaming", "sa-mh01-wired");
        profile.mouse = Some(MouseParam::default());
        profile.lighting = Some(Lighting::default());
        store.save(&profile).expect("save");
        assert_eq!(store.load("gaming").expect("load"), profile);
        let _ = fs::remove_dir_all(store.root());
    }

    #[test]
    fn list_is_sorted_by_name() {
        let store = temp_store("list");
        store.ensure_dirs().expect("dirs");
        store
            .save(&Profile::new("b", "Beta", "sa-mh01-wired"))
            .expect("save");
        store
            .save(&Profile::new("a", "Alpha", "sa-mh01-wired"))
            .expect("save");
        let names: Vec<String> = store
            .list()
            .expect("list")
            .into_iter()
            .map(|profile| profile.name)
            .collect();
        assert_eq!(names, vec!["Alpha".to_owned(), "Beta".to_owned()]);
        let _ = fs::remove_dir_all(store.root());
    }

    #[test]
    fn unsafe_ids_are_rejected() {
        let store = temp_store("unsafe");
        assert!(matches!(store.load("../escape"), Err(Error::InvalidId(_))));
        assert!(matches!(store.load(""), Err(Error::InvalidId(_))));
    }

    #[test]
    fn missing_profile_is_reported() {
        let store = temp_store("missing");
        store.ensure_dirs().expect("dirs");
        assert!(matches!(store.load("nope"), Err(Error::ProfileNotFound(_))));
        let _ = fs::remove_dir_all(store.root());
    }

    #[test]
    fn config_defaults_when_absent() {
        let store = temp_store("config");
        assert_eq!(store.load_config().expect("config"), AppConfig::default());
        let _ = fs::remove_dir_all(store.root());
    }

    #[test]
    fn config_round_trips() {
        let store = temp_store("config-rt");
        let config = AppConfig {
            auto_profiles_default: Some("gaming".to_owned()),
            ..AppConfig::default()
        };
        store.save_config(&config).expect("save");
        assert_eq!(store.load_config().expect("load"), config);
        let _ = fs::remove_dir_all(store.root());
    }

    #[test]
    fn delete_removes_the_file() {
        let store = temp_store("delete");
        store.ensure_dirs().expect("dirs");
        store
            .save(&Profile::new("temp", "Temp", "sa-mh01-wired"))
            .expect("save");
        store.delete("temp").expect("delete");
        assert!(matches!(store.load("temp"), Err(Error::ProfileNotFound(_))));
        let _ = fs::remove_dir_all(store.root());
    }
}
