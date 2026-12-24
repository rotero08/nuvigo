//! Where things are kept on each system.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Paths {
    pub config: PathBuf,
    pub data: PathBuf,
    pub cache: PathBuf,
    /// Short and private to the user: sockets go here.
    pub run: PathBuf,
}

/// The name of a socket can only have about a hundred letters, so a home deep down gets a place with a short name.
fn run_of(home: &Path) -> PathBuf {
    use sha2::Digest;
    let run = home.join("run");
    if cfg!(windows) || run.as_os_str().len() <= 85 {
        return run;
    }
    let hash = hex::encode(sha2::Sha256::digest(home.as_os_str().as_encoded_bytes()));
    dirs::runtime_dir().unwrap_or_else(std::env::temp_dir).join(format!("nuvigo-{}", &hash[..8]))
}

impl Paths {
    pub fn find() -> Result<Self> {
        let Some(home) = Self::portable() else { return Self::named("nuvigo") };
        let home = std::path::absolute(home)?;
        Ok(Self { config: home.join("config"), data: home.join("data"), cache: home.join("cache"), run: run_of(&home) })
    }

    /// Everything in one folder, for tests and portable copies.
    pub fn portable() -> Option<PathBuf> {
        std::env::var_os("STUDY_TOOLS_HOME").filter(|h| !h.is_empty()).map(PathBuf::from)
    }

    /// The usual folders for a program with this name.
    pub fn named(name: &str) -> Result<Self> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sockets_have_short_names() {
        assert_eq!(run_of(Path::new("/home/me/portable")), Path::new("/home/me/portable/run"));
        let deep = run_of(&Path::new("/home/me").join("a/long/folder/".repeat(9)));
        assert!(cfg!(windows) || deep.as_os_str().len() <= 85, "{}", deep.display());
    }
}
