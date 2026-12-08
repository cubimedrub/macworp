//! The desktop user's AI providers: the list lives in the settings file (`[llm]`), the keys in the
//! operating system's keychain. Where the keychain is not available (a Linux desktop without a
//! secret service, for example) the keys go to a file in the app data directory that only the
//! user can read. The backend reads the list through [`LocalProviders`].

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use macworp_backend::llm::{
    check_new_provider, LocalProviders, LocalProvidersError as Error, Provider, UserProviders,
};
use macworp_core::llm::{AddLocalProviderRequest, LocalProviderEntry, LocalProvidersResponse};

use crate::settings::{Settings, StoredProvider};

/// Name the keychain entries are filed under.
const KEYCHAIN_SERVICE: &str = "MAcWorP";

/// Name of the file that holds the keys when there is no keychain.
const KEY_FILE_NAME: &str = "llm-keys.toml";

/// Somewhere to keep the API keys, by provider name.
pub trait KeyStore: Send + Sync {
    /// The key of a provider, `None` when none is stored.
    ///
    /// # Arguments
    /// * `name` - the provider's name
    fn get(&self, name: &str) -> Result<Option<String>, String>;

    /// Stores the key of a provider, replacing an older one.
    ///
    /// # Arguments
    /// * `name` - the provider's name
    /// * `key` - the API key
    fn set(&self, name: &str, key: &str) -> Result<(), String>;

    /// Removes the key of a provider; no error when there is none.
    ///
    /// # Arguments
    /// * `name` - the provider's name
    fn delete(&self, name: &str) -> Result<(), String>;

    /// Whether the keys are kept in the operating system's keychain.
    fn is_keychain(&self) -> bool;
}

/// The operating system's keychain (macOS Keychain, Windows Credential Manager, the Secret
/// Service on Linux).
pub struct Keychain;

impl Keychain {
    /// The keychain entry of a provider.
    ///
    /// # Arguments
    /// * `name` - the provider's name
    fn entry(name: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(KEYCHAIN_SERVICE, &format!("llm-provider:{name}"))
            .map_err(|error| error.to_string())
    }
}

impl KeyStore for Keychain {
    fn get(&self, name: &str) -> Result<Option<String>, String> {
        match Self::entry(name)?.get_password() {
            Ok(key) => Ok(Some(key)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    fn set(&self, name: &str, key: &str) -> Result<(), String> {
        Self::entry(name)?
            .set_password(key)
            .map_err(|error| error.to_string())
    }

    fn delete(&self, name: &str) -> Result<(), String> {
        match Self::entry(name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }

    fn is_keychain(&self) -> bool {
        // Creating the store connects to nothing, so it also succeeds without a running secret
        // service. Reading an entry that does not exist tells: "not found" means the keychain
        // answered, any other error means it cannot be used.
        if keyring::Entry::store_status().is_err() {
            return false;
        }
        match Self::entry("availability-check").map(|entry| entry.get_password()) {
            Ok(Ok(_)) | Ok(Err(keyring::Error::NoEntry)) => true,
            Ok(Err(error)) => {
                tracing::debug!("The keychain does not answer: {error}");
                false
            }
            Err(error) => {
                tracing::debug!("The keychain does not answer: {error}");
                false
            }
        }
    }
}

/// Keys in a TOML file that only the user can read (mode 0600 on Unix; on Windows the folder's
/// permissions in the user's profile apply).
pub struct KeyFile {
    /// The file
    path: PathBuf,
    /// Serialises read-modify-write cycles
    lock: Mutex<()>,
}

impl KeyFile {
    /// A key file in the app data directory.
    ///
    /// # Arguments
    /// * `directory` - the app data directory
    pub fn in_directory(directory: &Path) -> Self {
        Self {
            path: directory.join(KEY_FILE_NAME),
            lock: Mutex::new(()),
        }
    }

    /// Reads the keys, none when the file does not exist.
    fn read(&self) -> Result<BTreeMap<String, String>, String> {
        match std::fs::read_to_string(&self.path) {
            Ok(text) => toml::from_str(&text).map_err(|error| error.to_string()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(error) => Err(error.to_string()),
        }
    }

    /// Writes all keys; the file is created readable by the user only.
    ///
    /// # Arguments
    /// * `keys` - every key by provider name
    fn write(&self, keys: &BTreeMap<String, String>) -> Result<(), String> {
        use std::io::Write;
        let text = toml::to_string_pretty(keys).map_err(|error| error.to_string())?;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options
            .open(&self.path)
            .map_err(|error| error.to_string())?;
        #[cfg(unix)]
        {
            // A file that existed before keeps its old mode when opened
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(0o600))
                .map_err(|error| error.to_string())?;
        }
        file.write_all(text.as_bytes())
            .map_err(|error| error.to_string())
    }
}

impl KeyStore for KeyFile {
    fn get(&self, name: &str) -> Result<Option<String>, String> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        Ok(self.read()?.get(name).cloned())
    }

    fn set(&self, name: &str, key: &str) -> Result<(), String> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut keys = self.read()?;
        keys.insert(name.to_string(), key.to_string());
        self.write(&keys)
    }

    fn delete(&self, name: &str) -> Result<(), String> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut keys = self.read()?;
        if keys.remove(name).is_some() {
            self.write(&keys)?;
        }
        Ok(())
    }

    fn is_keychain(&self) -> bool {
        false
    }
}

/// The keychain, with the key file as the place for what the keychain refuses.
pub struct KeychainOrFile<P: KeyStore, F: KeyStore> {
    /// The preferred store
    primary: P,
    /// Where keys go when the preferred store fails
    fallback: F,
}

impl<P: KeyStore, F: KeyStore> KeychainOrFile<P, F> {
    /// Combines a preferred store with a fallback.
    ///
    /// # Arguments
    /// * `primary` - the keychain
    /// * `fallback` - the key file
    pub fn new(primary: P, fallback: F) -> Self {
        Self { primary, fallback }
    }
}

impl<P: KeyStore, F: KeyStore> KeyStore for KeychainOrFile<P, F> {
    fn get(&self, name: &str) -> Result<Option<String>, String> {
        match self.primary.get(name) {
            Ok(Some(key)) => Ok(Some(key)),
            Ok(None) => self.fallback.get(name),
            Err(error) => {
                tracing::debug!("The keychain cannot be read, trying the key file: {error}");
                self.fallback.get(name)
            }
        }
    }

    fn set(&self, name: &str, key: &str) -> Result<(), String> {
        match self.primary.set(name, key) {
            Ok(()) => {
                // A key must not stay in the file once the keychain holds it
                self.fallback.delete(name)
            }
            Err(error) => {
                tracing::warn!("The keychain cannot store the key, using a private file: {error}");
                self.fallback.set(name, key)
            }
        }
    }

    fn delete(&self, name: &str) -> Result<(), String> {
        let from_keychain = self.primary.delete(name);
        let from_file = self.fallback.delete(name);
        if let Err(error) = &from_keychain {
            tracing::warn!("The keychain entry could not be removed: {error}");
        }
        from_file
    }

    fn is_keychain(&self) -> bool {
        self.primary.is_keychain()
    }
}

/// A settings file that cannot be written is a storage failure.
impl From<crate::settings::Error> for Error {
    fn from(error: crate::settings::Error) -> Self {
        Error::Storage(error.to_string())
    }
}

/// The desktop user's providers: the list in the settings, the keys in a [`KeyStore`].
pub struct DesktopProviders {
    /// The settings file
    settings: Settings,
    /// Where the keys are
    keys: Arc<dyn KeyStore>,
}

impl DesktopProviders {
    /// Creates the list on top of the settings and a key store.
    ///
    /// # Arguments
    /// * `settings` - the settings file
    /// * `keys` - where the keys are kept
    pub fn new(settings: Settings, keys: Arc<dyn KeyStore>) -> Self {
        Self { settings, keys }
    }

    /// The keys in the keychain of the operating system, with a private file as fallback.
    ///
    /// # Arguments
    /// * `settings` - the settings file
    pub fn with_keychain(settings: Settings) -> Self {
        let file = KeyFile::in_directory(settings.directory());
        Self::new(settings, Arc::new(KeychainOrFile::new(Keychain, file)))
    }

    /// Wraps a failure to reach the keys or the settings.
    ///
    /// # Arguments
    /// * `reason` - what failed
    fn storage(reason: impl std::fmt::Display) -> Error {
        Error::Storage(reason.to_string())
    }

    /// The provider of a stored entry, with its key.
    ///
    /// # Arguments
    /// * `entry` - the entry of the settings file
    fn build(&self, entry: &StoredProvider) -> Result<Provider, Error> {
        let key = self.keys.get(&entry.name).map_err(Self::storage)?;
        Provider::new(
            entry.kind,
            &entry.model,
            key.as_deref(),
            entry.base_url.as_deref(),
        )
        .map_err(|error| Error::Invalid(error.to_string()))
    }
}

impl LocalProviders for DesktopProviders {
    fn list(&self) -> Result<LocalProvidersResponse, Error> {
        let settings = self.settings.llm();
        let mut providers = Vec::new();
        for entry in &settings.providers {
            // A key that cannot be read shows as missing, the test connection says why
            let key = self.keys.get(&entry.name).unwrap_or_else(|error| {
                tracing::warn!("The key of a provider cannot be read: {error}");
                None
            });
            providers.push(LocalProviderEntry {
                name: entry.name.clone(),
                kind: entry.kind,
                model: entry.model.clone(),
                base_url: entry.base_url.clone(),
                has_key: key.is_some(),
                key_hint: key.as_deref().map(UserProviders::hint).unwrap_or_default(),
                selected: settings.selected.as_deref() == Some(entry.name.as_str()),
            });
        }
        Ok(LocalProvidersResponse {
            providers,
            keychain: self.keys.is_keychain(),
        })
    }

    fn add(&self, request: AddLocalProviderRequest) -> Result<(), Error> {
        let (name, _) = check_new_provider(&request)?;
        let key = request
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|key| !key.is_empty());
        let entry = StoredProvider {
            name: name.clone(),
            kind: request.kind,
            model: request.model.trim().to_string(),
            base_url: request
                .base_url
                .as_deref()
                .map(str::trim)
                .filter(|url| !url.is_empty())
                .map(str::to_string),
        };
        if self
            .settings
            .llm()
            .providers
            .iter()
            .any(|existing| existing.name == name)
        {
            return Err(Error::Invalid(
                "A provider with this name exists".to_string(),
            ));
        }
        // The key first: a list entry without its key would be worse than a key without entry
        if let Some(key) = key {
            self.keys.set(&name, key).map_err(Self::storage)?;
        }
        let saved = self.settings.update_llm(|llm| {
            if llm.providers.iter().any(|existing| existing.name == name) {
                return Err(Error::Invalid(
                    "A provider with this name exists".to_string(),
                ));
            }
            llm.providers.push(entry);
            Ok(())
        });
        if matches!(saved, Err(Error::Storage(_))) {
            // The file could not be written: the key must not stay behind
            let _ = self.keys.delete(&name);
        }
        saved
    }

    fn remove(&self, name: &str) -> Result<(), Error> {
        self.settings.update_llm(|llm| {
            let before = llm.providers.len();
            llm.providers.retain(|entry| entry.name != name);
            if llm.providers.len() == before {
                return Err(Error::NotFound);
            }
            if llm.selected.as_deref() == Some(name) {
                llm.selected = None;
            }
            Ok(())
        })?;
        if let Err(error) = self.keys.delete(name) {
            tracing::warn!("The key of a removed provider could not be deleted: {error}");
        }
        Ok(())
    }

    fn select(&self, name: Option<&str>) -> Result<(), Error> {
        self.settings.update_llm(|llm| {
            let unknown =
                name.is_some_and(|name| !llm.providers.iter().any(|entry| entry.name == name));
            if unknown {
                return Err(Error::NotFound);
            }
            llm.selected = name.map(str::to_string);
            Ok(())
        })
    }

    fn provider(&self, name: &str) -> Result<Provider, Error> {
        let settings = self.settings.llm();
        let entry = settings
            .providers
            .iter()
            .find(|entry| entry.name == name)
            .ok_or(Error::NotFound)?;
        self.build(entry)
    }

    fn selected(&self) -> Result<Option<Provider>, Error> {
        let settings = self.settings.llm();
        let Some(name) = settings.selected.as_deref() else {
            return Ok(None);
        };
        let Some(entry) = settings.providers.iter().find(|entry| entry.name == name) else {
            return Ok(None);
        };
        self.build(entry).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use macworp_core::llm::ProviderKind;

    use super::*;

    /// Keys in memory, with a switch that makes every call fail like a locked keychain.
    #[derive(Default)]
    struct MemoryKeys {
        /// The keys by name
        keys: Mutex<BTreeMap<String, String>>,
        /// Whether every call fails
        broken: std::sync::atomic::AtomicBool,
    }

    impl MemoryKeys {
        /// Makes every following call fail or work again.
        ///
        /// # Arguments
        /// * `broken` - whether calls fail
        fn set_broken(&self, broken: bool) {
            self.broken
                .store(broken, std::sync::atomic::Ordering::SeqCst);
        }

        /// Fails while the store is switched to broken.
        fn check(&self) -> Result<(), String> {
            if self.broken.load(std::sync::atomic::Ordering::SeqCst) {
                Err("locked".to_string())
            } else {
                Ok(())
            }
        }
    }

    impl KeyStore for MemoryKeys {
        fn get(&self, name: &str) -> Result<Option<String>, String> {
            self.check()?;
            Ok(self.keys.lock().unwrap().get(name).cloned())
        }

        fn set(&self, name: &str, key: &str) -> Result<(), String> {
            self.check()?;
            self.keys
                .lock()
                .unwrap()
                .insert(name.to_string(), key.to_string());
            Ok(())
        }

        fn delete(&self, name: &str) -> Result<(), String> {
            self.check()?;
            self.keys.lock().unwrap().remove(name);
            Ok(())
        }

        fn is_keychain(&self) -> bool {
            true
        }
    }

    /// Lets a shared in-memory store be used as a boxed one.
    impl KeyStore for Arc<MemoryKeys> {
        fn get(&self, name: &str) -> Result<Option<String>, String> {
            (**self).get(name)
        }
        fn set(&self, name: &str, key: &str) -> Result<(), String> {
            (**self).set(name, key)
        }
        fn delete(&self, name: &str) -> Result<(), String> {
            (**self).delete(name)
        }
        fn is_keychain(&self) -> bool {
            (**self).is_keychain()
        }
    }

    /// A request for a hosted provider.
    ///
    /// # Arguments
    /// * `name` - name in the list
    fn hosted(name: &str) -> AddLocalProviderRequest {
        AddLocalProviderRequest {
            name: name.to_string(),
            kind: ProviderKind::Anthropic,
            model: "claude".to_string(),
            base_url: None,
            api_key: Some("sk-ant-0123456789-WXYZ".to_string()),
        }
    }

    /// A list on a fresh settings file and the given key store.
    ///
    /// # Arguments
    /// * `directory` - the app data directory
    /// * `keys` - where the keys go
    fn list(directory: &Path, keys: Arc<dyn KeyStore>) -> DesktopProviders {
        DesktopProviders::new(Settings::load(directory, 3600).unwrap(), keys)
    }

    /// The settings file holds the list but no key; the key store holds the key; everything
    /// survives a restart.
    #[test]
    fn list_is_saved_without_keys() {
        let directory = tempfile::tempdir().unwrap();
        let keys = Arc::new(MemoryKeys::default());
        let providers = list(directory.path(), keys.clone());
        providers.add(hosted("Work")).unwrap();
        providers.select(Some("Work")).unwrap();

        let text = std::fs::read_to_string(directory.path().join("settings.toml")).unwrap();
        assert!(text.contains("[[llm.providers]]"), "{text}");
        assert!(text.contains("Work"), "{text}");
        assert!(!text.contains("sk-ant"), "{text}");
        assert_eq!(
            keys.get("Work").unwrap().as_deref(),
            Some("sk-ant-0123456789-WXYZ")
        );

        let again = list(directory.path(), keys);
        let response = again.list().unwrap();
        assert_eq!(response.providers.len(), 1);
        assert!(response.providers[0].selected && response.providers[0].has_key);
        assert_eq!(response.providers[0].key_hint, "WXYZ");
        assert!(!format!("{response:?}").contains("sk-ant"));
        assert_eq!(
            again.selected().unwrap().unwrap().kind(),
            ProviderKind::Anthropic
        );
    }

    /// A taken name is refused and leaves the first provider's key alone; removing deletes the
    /// key and the choice.
    #[test]
    fn names_are_unique_and_removal_deletes_the_key() {
        let directory = tempfile::tempdir().unwrap();
        let keys = Arc::new(MemoryKeys::default());
        let providers = list(directory.path(), keys.clone());
        providers.add(hosted("Work")).unwrap();
        let mut second = hosted("Work");
        second.api_key = Some("sk-ant-other-other-1234".to_string());
        assert!(matches!(providers.add(second), Err(Error::Invalid(_))));
        assert_eq!(
            keys.get("Work").unwrap().as_deref(),
            Some("sk-ant-0123456789-WXYZ")
        );

        providers.select(Some("Work")).unwrap();
        providers.remove("Work").unwrap();
        assert_eq!(keys.get("Work").unwrap(), None);
        assert!(providers.list().unwrap().providers.is_empty());
        assert!(providers.selected().unwrap().is_none());
        assert_eq!(providers.remove("Work"), Err(Error::NotFound));
        assert_eq!(providers.select(Some("Work")), Err(Error::NotFound));
    }

    /// A key that cannot be stored fails the add and leaves no list entry.
    #[test]
    fn failing_key_store_adds_nothing() {
        let directory = tempfile::tempdir().unwrap();
        let keys = Arc::new(MemoryKeys::default());
        keys.set_broken(true);
        let providers = list(directory.path(), keys);
        assert!(matches!(
            providers.add(hosted("Work")),
            Err(Error::Storage(_))
        ));
        assert!(providers.list().unwrap().providers.is_empty());
    }

    /// Self-hosted servers need no key; their URL is kept.
    #[test]
    fn custom_server_without_key() {
        let directory = tempfile::tempdir().unwrap();
        let providers = list(directory.path(), Arc::new(MemoryKeys::default()));
        providers
            .add(AddLocalProviderRequest {
                name: "llama".to_string(),
                kind: ProviderKind::OpenAiCompatible,
                model: "m".to_string(),
                base_url: Some("http://localhost:8080/v1/".to_string()),
                api_key: None,
            })
            .unwrap();
        let entry = providers.list().unwrap().providers.remove(0);
        assert!(!entry.has_key);
        assert_eq!(entry.base_url.as_deref(), Some("http://localhost:8080/v1/"));
        assert_eq!(
            providers.provider("llama").unwrap().destination(),
            "localhost"
        );
    }

    /// When the keychain fails the key goes to the private file, and is read back from there.
    #[test]
    fn file_is_the_fallback() {
        let directory = tempfile::tempdir().unwrap();
        let keychain = Arc::new(MemoryKeys::default());
        keychain.set_broken(true);
        let store = KeychainOrFile::new(keychain.clone(), KeyFile::in_directory(directory.path()));
        store.set("Work", "secret-value-123456").unwrap();
        assert_eq!(
            store.get("Work").unwrap().as_deref(),
            Some("secret-value-123456")
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(directory.path().join(KEY_FILE_NAME))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // Once the keychain works, a new key goes there and the file no longer holds one
        keychain.set_broken(false);
        store.set("Work", "newer-secret-value-1").unwrap();
        assert_eq!(
            keychain.get("Work").unwrap().as_deref(),
            Some("newer-secret-value-1")
        );
        let file = std::fs::read_to_string(directory.path().join(KEY_FILE_NAME)).unwrap();
        assert!(!file.contains("secret-value"), "{file}");
        store.delete("Work").unwrap();
        assert_eq!(store.get("Work").unwrap(), None);
    }
}
