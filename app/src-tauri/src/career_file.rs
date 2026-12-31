//! What the app keeps for one career in a JSON file of its own: its watch lists (`watching.rs`) and its automations
//! (`automations.rs`), each in a folder of the app's data folder, in a file named as the career's history is.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::history_file_name;

/// The name of such a file of the career `save`.
pub(crate) fn career_file_name(save: &str) -> String {
    history_file_name(save).replace(".jsonl", ".json")
}

/// What is kept for the career the game has loaded, and the file it is in.
#[derive(Default)]
pub(crate) struct CareerFile<T> {
    /// None without a data folder or a known career: then nothing can be made, as it would be lost.
    pub(crate) path: Option<PathBuf>,
    pub(crate) kept: T,
    /// How often it changed since the app read it: the window asks for it again when this has moved on.
    pub(crate) revision: u32,
    /// Whether the file is behind, as it could not be written.
    pub(crate) unsaved: bool,
}

/// What the file at `path` holds; nothing where there is no file. One whose content does not read is set aside under
/// another name, for the user to have, and it begins anew.
fn read<T: Default + DeserializeOwned>(path: &Path) -> std::io::Result<T> {
    // Another program may hold the file for a moment.
    let mut read = std::fs::read(path);
    for _ in 0..5 {
        if !read.as_ref().is_err_and(|err| err.kind() != ErrorKind::NotFound) {
            break;
        }
        std::thread::sleep(Duration::from_millis(40));
        read = std::fs::read(path);
    }
    let bytes = match read {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(T::default()),
        Err(err) => return Err(err),
    };
    if let Ok(kept) = serde_json::from_slice(&bytes) {
        return Ok(kept);
    }
    let aside = (1..).map(|n| path.with_extension(format!("unreadable-{n}.json"))).find(|aside| !aside.exists());
    std::fs::rename(path, aside.unwrap_or_else(|| path.with_extension("unreadable.json")))?;
    Ok(T::default())
}

impl<T: Clone + Default + PartialEq + Serialize + DeserializeOwned> CareerFile<T> {
    /// What is kept of the career `save` in `folder`. Where its file is there but cannot be read, nothing can be kept
    /// either: the file is left as it is.
    pub(crate) fn open(folder: Option<&Path>, save: Option<&str>) -> Self {
        let path = folder.zip(save).map(|(folder, save)| folder.join(career_file_name(save)));
        let read = path.as_deref().map(read).transpose();
        let (path, kept) = read.map_or((None, None), |kept| (path, kept));
        Self { path, kept: kept.unwrap_or_default(), revision: 0, unsaved: false }
    }

    /// Whether there is a file to keep it in.
    pub(crate) fn is_kept(&self) -> bool {
        self.path.is_some()
    }

    /// Makes what the file `from` of an earlier career holds this career's; `join` adds what this one has already.
    pub(crate) fn continue_from(&mut self, from: &Path, join: impl FnOnce(&mut T, T)) -> std::io::Result<()> {
        if self.path.is_none() || !from.exists() {
            return Ok(());
        }
        let mut earlier = read(from)?;
        join(&mut earlier, self.kept.clone());
        self.keep(earlier)?;
        if from.exists() { std::fs::remove_file(from) } else { Ok(()) }
    }

    /// Writes it whole to its file, through one beside it, so that a write cut short never leaves half a file.
    fn write(&self, kept: &T) -> std::io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let part = path.with_extension("json.part");
        std::fs::write(&part, serde_json::to_vec(kept)?)?;
        std::fs::rename(&part, path)
    }

    /// Keeps `changed` in place of what there is, unless it is the same. Where it cannot be written all stays as it was.
    pub(crate) fn keep(&mut self, changed: T) -> std::io::Result<()> {
        if changed == self.kept && !self.unsaved {
            return Ok(());
        }
        self.write(&changed)?;
        self.unsaved = false;
        if changed != self.kept {
            self.kept = changed;
            self.revision += 1;
        }
        Ok(())
    }

    /// Keeps what the app found by itself, in the app alone where it cannot be written: the next change writes it too.
    pub(crate) fn keep_found(&mut self, found: T) {
        if self.keep(found.clone()).is_err() && found != self.kept {
            self.kept = found;
            self.revision += 1;
            self.unsaved = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_kept_for_each_career() {
        type Names = CareerFile<Vec<String>>;
        let folder = std::env::temp_dir().join(format!("fmlibre-career-file-{}", std::process::id()));
        let named = |name: &str| vec![name.to_owned()];
        assert_eq!(career_file_name("Steam:1@00ff"), "Steam-1-00ff.json");
        let mut file = Names::open(Some(&folder), Some("Steam:1"));
        assert!(file.kept.is_empty() && file.is_kept());
        file.keep(named("Stars")).expect("written");
        assert_eq!((file.revision, &file.kept), (1, &named("Stars")));
        // The same again is no change.
        file.keep(named("Stars")).expect("nothing to write");
        assert_eq!(file.revision, 1);
        assert_eq!(Names::open(Some(&folder), Some("Steam:1")).kept, named("Stars"));
        assert!(Names::open(Some(&folder), Some("Steam:2")).kept.is_empty());
        // Without a career there is nowhere to keep it; a file that does not read is set aside.
        assert!(!Names::open(Some(&folder), None).is_kept());
        std::fs::write(folder.join("Steam-1.json"), b"[\"Sta").expect("written");
        assert!(Names::open(Some(&folder), Some("Steam:1")).kept.is_empty());
        assert_eq!(std::fs::read(folder.join("Steam-1.unreadable-1.json")).expect("set aside"), b"[\"Sta");

        // What an earlier career had goes on in this one, and its file goes.
        Names::open(Some(&folder), Some("Steam:3")).keep(named("Earlier")).expect("written");
        let mut file = Names::open(Some(&folder), Some("Steam:4"));
        file.keep(named("New")).expect("written");
        file.continue_from(&folder.join("Steam-3.json"), |earlier, now| earlier.extend(now)).expect("continued");
        assert_eq!(file.kept, ["Earlier", "New"]);
        assert_eq!(Names::open(Some(&folder), Some("Steam:4")).kept, ["Earlier", "New"]);
        assert!(!folder.join("Steam-3.json").exists());

        // A change that cannot be written is not kept; what the app found is, and is written with the next change.
        file.path = Some(folder.join("Steam-4.json").join("under a file.json"));
        file.keep(named("Lost")).expect_err("no such folder");
        assert_eq!(file.kept, ["Earlier", "New"]);
        file.keep_found(named("Found"));
        assert_eq!((&file.kept, file.unsaved), (&named("Found"), true));
        file.path = Some(folder.join("Steam-4.json"));
        file.keep(named("Found")).expect("written");
        assert_eq!(Names::open(Some(&folder), Some("Steam:4")).kept, named("Found"));
        let _ = std::fs::remove_dir_all(folder);
    }
}
