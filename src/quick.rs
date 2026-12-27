//! Makes Nuvio start faster. Java can keep the classes of a program in an archive, ready for use, and Nuvio comes
//! without one. A run in which a video was open writes down the classes that it used, the archive is made after that
//! run, and the next ones start with it.
//!
//! Java looks whether an archive fits before it uses it. If Nuvio does not start with one, it is not made again.
//! It needs the files of Nuvio in the place where they were when the archive was made, so there is none for an AppImage
//! or the Flatpak. Nuvigo's own copies are unpacked.

use crate::nuvio::{self, Nuvio};
use crate::paths::Paths;
use anyhow::{Context, Result, bail};
use std::ffi::{CString, c_char, c_void};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

pub struct Quick {
    folder: PathBuf,
    /// Another one for every copy of Nuvio.
    name: String,
    /// The classes of this run are written down here.
    list: Option<PathBuf>,
}

impl Quick {
    pub fn of(paths: &Paths, nuvio: &Nuvio) -> Option<Self> {
        let folder = paths.cache.join("quick");
        let mut quick = Self { folder, name: nuvio.print()?, list: None };
        if !quick.archive().exists() && !quick.refused().exists() && std::fs::create_dir_all(&quick.folder).is_ok() {
            quick.list = Some(quick.folder.join(format!("{}-{}.classes", quick.name, std::process::id())));
        }
        Some(quick)
    }

    fn archive(&self) -> PathBuf {
        self.folder.join(format!("{}.jsa", self.name))
    }

    fn refused(&self) -> PathBuf {
        self.folder.join(format!("{}.refused", self.name))
    }

    /// Whether Nuvio starts with an archive.
    pub fn ready(&self) -> bool {
        self.archive().exists()
    }

    /// What Java is told.
    pub fn option(&self) -> Option<(&'static str, PathBuf)> {
        if self.ready() {
            Some(("-XX:SharedArchiveFile=", self.archive()))
        } else {
            Some(("-XX:DumpLoadedClassList=", self.list.clone()?))
        }
    }

    /// Without it every start is as slow as Nuvio's own, and the disk has its space back.
    pub fn forget(paths: &Paths) {
        for folder in ["quick", "home"] {
            let _ = std::fs::remove_dir_all(paths.cache.join(folder));
        }
    }

    /// Nuvio did not start with the archive.
    pub fn refuse(&self) {
        crate::log!("Nuvio did not start with its prepared classes, and does without them from now on");
        let _ = std::fs::write(self.refused(), "");
        let _ = std::fs::remove_file(self.archive());
    }

    /// After a run. `complete` says that it used what most runs use.
    pub async fn finish(&self, nuvio: &Nuvio, complete: bool) {
        let Some(list) = self.list.as_ref().filter(|l| l.exists()) else { return };
        if complete && let Err(e) = self.make(nuvio, list).await {
            crate::log!("the classes of Nuvio could not be prepared: {e:#}");
            let _ = std::fs::write(self.refused(), "");
        }
        let _ = std::fs::remove_file(list);
    }

    async fn make(&self, nuvio: &Nuvio, list: &Path) -> Result<()> {
        let started = std::time::Instant::now();
        let part = list.with_extension("part");
        let app = nuvio::app_folder(&nuvio.path).context("its files are not there")?;
        let mut command = std::process::Command::new(std::env::current_exe()?);
        crate::desktop::in_background(&mut command).arg("worker").arg("classes").args([app.as_path(), list, part.as_path()]);
        // Agents are not for this Java.
        command.env_remove("JAVA_TOOL_OPTIONS");
        if cfg!(windows) {
            // The libraries that Java needs are not next to it.
            let bin = app.with_file_name("runtime").join("bin");
            let places = std::env::var_os("PATH").unwrap_or_default();
            command.env("PATH", std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(&places)))?);
        }
        let mut command = tokio::process::Command::from(command);
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).kill_on_drop(true);
        let ended = tokio::time::timeout(Duration::from_secs(300), command.output()).await;
        let made = std::fs::metadata(&part).is_ok_and(|m| m.len() > 1_000_000);
        match ended {
            Ok(Ok(output)) if output.status.success() && made => {
                // Only the one of the copy that is in use is worth its space.
                for entry in std::fs::read_dir(&self.folder).into_iter().flatten().flatten() {
                    if entry.path() != part && entry.path() != list && entry.path() != self.refused() {
                        let _ = std::fs::remove_file(entry.path());
                    }
                }
                std::fs::rename(&part, self.archive())?;
                crate::log!("Nuvio starts faster from now on. Preparing its classes took {:.0} s", started.elapsed().as_secs_f64());
                Ok(())
            }
            other => {
                let _ = std::fs::remove_file(&part);
                match other {
                    Ok(output) => bail!("{}", String::from_utf8_lossy(&output?.stderr).lines().last().unwrap_or("no archive")),
                    Err(_) => bail!("it took too long"),
                }
            }
        }
    }
}

#[repr(C)]
struct JavaOption {
    text: *const c_char,
    extra: *mut c_void,
}

#[repr(C)]
struct JavaOptions {
    version: i32,
    count: i32,
    options: *const JavaOption,
    ignore_unknown: u8,
}

unsafe extern "C" {
    fn _exit(code: std::ffi::c_int) -> !;
}

type CreateJava = unsafe extern "system" fn(*mut *mut c_void, *mut *mut c_void, *mut JavaOptions) -> i32;

/// In a process of its own: has the Java of Nuvio make the archive, without starting Nuvio.
pub fn prepare(app: &str, list: &str, archive: &str) -> Result<()> {
    let app = Path::new(app);
    let mut options = started_with(&std::fs::read_to_string(app.join("Nuvio.cfg"))?, app);
    // The agent brings this module, and an archive only fits the same modules.
    options.extend(["-Xshare:dump", "--add-modules=java.instrument", "-Xlog:disable", "-Xlog:all=error:stderr"].map(String::from));
    options.extend([format!("-XX:SharedClassListFile={list}"), format!("-XX:SharedArchiveFile={archive}")]);
    let library = ["runtime/lib/server/libjvm.so", "runtime/bin/server/jvm.dll", "runtime/Contents/Home/lib/server/libjvm.dylib"]
        .iter()
        .filter_map(|part| Some(app.parent()?.join(part)))
        .find(|file| file.exists())
        .context("its Java is not there")?;
    // Java wants more room than the first thread of a program has.
    let made = std::thread::Builder::new().stack_size(64 << 20).spawn(move || -> Result<i32> {
        let texts = options.into_iter().map(CString::new).collect::<Result<Vec<_>, _>>()?;
        let options: Vec<JavaOption> = texts.iter().map(|t| JavaOption { text: t.as_ptr(), extra: std::ptr::null_mut() }).collect();
        let mut all = JavaOptions { version: 0x0001_0008, count: options.len() as i32, options: options.as_ptr(), ignore_unknown: 1 };
        let (mut java, mut thread) = (std::ptr::null_mut(), std::ptr::null_mut());
        // SAFETY: the library is the one of Nuvio's own Java, and these are the types of its jni.h.
        unsafe {
            let library = std::mem::ManuallyDrop::new(libloading::Library::new(library)?);
            Ok(library.get::<CreateJava>(b"JNI_CreateJavaVM\0")?(&mut java, &mut thread, &mut all))
        }
    })?;
    match made.join() {
        // Java may still be there with threads of its own, so nothing is tidied up.
        Ok(Ok(0)) => unsafe { _exit(0) },
        Ok(Ok(code)) => bail!("Java ended with {code}"),
        Ok(Err(e)) => Err(e),
        Err(_) => bail!("Java did not start"),
    }
}

/// The options that Nuvio's launcher gives to Java, from its settings file.
fn started_with(config: &str, app: &Path) -> Vec<String> {
    let place = app.to_string_lossy();
    let root = app.parent().unwrap_or(app).to_string_lossy();
    let all = |name: &str| -> Vec<String> {
        let lines = config.lines().filter_map(|l| l.trim().strip_prefix(name)?.strip_prefix('='));
        lines.map(|value| value.replace("$APPDIR", &place).replace("$ROOTDIR", &root)).collect()
    };
    let classes = all("app.classpath").join(if cfg!(windows) { ";" } else { ":" });
    std::iter::once(format!("-Djava.class.path={classes}")).chain(all("java-options")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_gets_what_the_launcher_gives_it() {
        let config = "[Application]\napp.classpath=$APPDIR/a.jar\napp.mainclass=x.MainKt\napp.classpath=$APPDIR/b c.jar\n\n[JavaOptions]\njava-options=-Xmx2g\n\
            java-options=-Dskiko.library.path=$APPDIR\n";
        let options = started_with(config, Path::new("/opt/Nuvio/lib/app"));
        let between = if cfg!(windows) { ";" } else { ":" };
        assert_eq!(
            options,
            [&format!("-Djava.class.path=/opt/Nuvio/lib/app/a.jar{between}/opt/Nuvio/lib/app/b c.jar"), "-Xmx2g", "-Dskiko.library.path=/opt/Nuvio/lib/app"]
        );
    }
}
