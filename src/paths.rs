//! Where things are kept on each system.

use anyhow::{Context, Result};
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Paths {
    pub config: PathBuf,
    pub data: PathBuf,
    pub cache: PathBuf,
    /// Short and private to the user: sockets go here.
    pub run: PathBuf,
}

impl Paths {
    pub fn find() -> Result<Self> {
        // Everything in one folder, for tests and portable copies.
        if let Some(home) = std::env::var_os("NUVIO_MEMENTO_HOME").filter(|h| !h.is_empty()) {
            let home = std::path::absolute(PathBuf::from(home))?;
            return Ok(Self { config: home.join("config"), data: home.join("data"), cache: home.join("cache"), run: home.join("run") });
        }
        let name = "nuvio-memento";
        let config = dirs::config_dir().context("no config folder")?.join(name);
        let data = dirs::data_local_dir().context("no data folder")?.join(name);
        let cache = dirs::cache_dir().context("no cache folder")?.join(name);
        let run = dirs::runtime_dir().map_or_else(|| std::env::temp_dir().join(name), |d| d.join(name));
        // On macOS config and data share a folder, on Windows data and cache do.
        let cache = if cache == data { cache.join("cache") } else { cache };
        Ok(Self { config, data, cache, run })
    }

    pub fn config_file(&self) -> PathBuf {
        self.config.join("config.toml")
    }

    /// Dictionary archives dropped here are added by themselves.
    pub fn inbox(&self) -> PathBuf {
        self.config.join("dictionaries")
    }

    pub fn dictionaries(&self) -> PathBuf {
        self.data.join("dictionaries")
    }

    pub fn create(&self) -> Result<()> {
        for folder in [&self.config, &self.data, &self.cache, &self.run, &self.inbox(), &self.dictionaries()] {
            std::fs::create_dir_all(folder).with_context(|| format!("could not create {}", folder.display()))?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&self.run, std::fs::Permissions::from_mode(0o700))?;
        }
        Ok(())
    }
}
