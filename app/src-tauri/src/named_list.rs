//! What the user keeps by name in a file of the app's data folder: the templates and the packages. Read from the file
//! each time and written whole, so that two windows, or two versions of the app, never work on lists of their own.

use std::fmt::Display;
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::Failure;

/// The longest name something kept is given, in characters.
const LONGEST_NAME: usize = 50;

/// Something kept that way.
pub(crate) trait Named: Serialize + DeserializeOwned {
    /// The key its file has the list under.
    const LIST: &'static str;
    /// The most of them kept.
    const MOST: usize;

    fn name(&self) -> &str;

    /// Why the file could not be read or written.
    fn no_file(reason: String) -> Failure;
    /// Why one more is not kept, `MOST` of them being kept already.
    fn full() -> Failure;
    /// Why one is not called `name`, as another is.
    fn taken(name: &str) -> Failure;
}

/// One of the list. What this version cannot read, such as something of a later one, stays in the file as it is.
#[derive(Debug, Clone, PartialEq)]
enum Entry<T> {
    Read(Box<T>),
    Unread(serde_json::Value),
}

/// The list, as the file keeps it, in the order they were saved.
#[derive(Debug)]
pub(crate) struct NamedList<T>(Vec<Entry<T>>);

impl<T> Default for NamedList<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T: Named> NamedList<T> {
    /// What the file at `path` holds; nothing where it is not there, or what `earlier` says then. One that is no such
    /// list (cut short, or changed by hand) is put aside under another name for an empty one, as the next save would
    /// write over it. Refused where a file that is there cannot be read.
    pub(crate) fn read(path: Option<&Path>, earlier: impl FnOnce(&Path) -> Option<Self>) -> Result<Self, Failure> {
        let Some(path) = path else { return Ok(Self::default()) };
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(earlier(path).unwrap_or_default()),
            Err(err) => return Err(T::no_file(err.to_string())),
        };
        if let Some(read) = Self::parse(&bytes) {
            return Ok(read);
        }
        let aside = path.with_extension("unreadable.json");
        std::fs::rename(path, aside).map_err(|err| T::no_file(err.to_string()))?;
        let none = Self::default();
        none.write(Some(path))?;
        Ok(none)
    }

    /// The list in `bytes`, a file's; none where they are no such list.
    pub(crate) fn parse(bytes: &[u8]) -> Option<Self> {
        let mut whole: serde_json::Value = serde_json::from_slice(bytes).ok()?;
        let entries = match whole.as_object_mut()?.remove(T::LIST) {
            Some(serde_json::Value::Array(entries)) => entries,
            Some(_) => return None,
            None => Vec::new(),
        };
        let read = |entry: serde_json::Value| match serde_json::from_value(entry.clone()) {
            Ok(one) => Entry::Read(Box::new(one)),
            Err(_) => Entry::Unread(entry),
        };
        Some(Self(entries.into_iter().map(read).collect()))
    }

    /// Writes it whole to `path`, through a file beside it.
    pub(crate) fn write(&self, path: Option<&Path>) -> Result<(), Failure> {
        let failed = |err: &dyn Display| T::no_file(err.to_string());
        let path = path.ok_or_else(|| failed(&"The app has no data folder."))?;
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|err| failed(&err))?;
        }
        let entries = self.0.iter().map(|entry| match entry {
            Entry::Read(one) => serde_json::to_value(one),
            Entry::Unread(value) => Ok(value.clone()),
        });
        let entries: Result<Vec<_>, _> = entries.collect();
        let entries = entries.map_err(|err| failed(&err))?;
        let bytes = serde_json::to_vec_pretty(&serde_json::json!({ T::LIST: entries })).map_err(|err| failed(&err))?;
        let part = path.with_extension("json.part");
        std::fs::write(&part, bytes).map_err(|err| failed(&err))?;
        std::fs::rename(&part, path).map_err(|err| failed(&err))
    }

    /// Those this version reads.
    pub(crate) fn all(self) -> Vec<T> {
        let read = self.0.into_iter().filter_map(|entry| match entry {
            Entry::Read(one) => Some(*one),
            Entry::Unread(_) => None,
        });
        read.collect()
    }

    /// The place of the one called `name`, case aside.
    fn place(&self, name: &str) -> Option<usize> {
        let name = name.to_lowercase();
        self.0.iter().position(|entry| matches!(entry, Entry::Read(kept) if kept.name().to_lowercase() == name))
    }

    /// Keeps `one`, in place of the one that has its name already (case aside). Refused once `MOST` are kept and the
    /// name is a new one.
    pub(crate) fn keep(&mut self, one: T) -> Result<(), Failure> {
        match self.place(one.name()) {
            Some(place) => self.0[place] = Entry::Read(Box::new(one)),
            None if self.0.len() >= T::MOST => return Err(T::full()),
            None => self.0.push(Entry::Read(Box::new(one))),
        }
        Ok(())
    }

    /// Keeps `one` as an edit of the one called `instead_of`, or as a new one without that. Refused where another has
    /// its name already.
    pub(crate) fn change(&mut self, one: T, instead_of: Option<&str>) -> Result<(), Failure> {
        let edited = instead_of.and_then(|name| self.place(name));
        if self.place(one.name()).is_some_and(|taken| Some(taken) != edited) {
            return Err(T::taken(one.name()));
        }
        match edited {
            Some(place) => {
                self.0[place] = Entry::Read(Box::new(one));
                Ok(())
            }
            None => self.keep(one),
        }
    }

    pub(crate) fn delete(&mut self, name: &str) {
        self.0.retain(|entry| !matches!(entry, Entry::Read(kept) if kept.name() == name));
    }
}

/// `name` without what no line of text holds, and no longer than a name is; none where that leaves nothing.
pub(crate) fn clean_name(name: &str) -> Option<String> {
    let name: String = name.trim().chars().filter(|c| !c.is_control()).take(LONGEST_NAME).collect();
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// The name of the file something called `name` is exported to, without its extension: what it is (`kind`), then the
/// name's letters and digits, with dashes between them.
pub(crate) fn file_stem(kind: &str, name: &str) -> String {
    let plain: String = name.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    let words: Vec<&str> = plain.split('-').filter(|word| !word.is_empty()).collect();
    if words.is_empty() { kind.to_owned() } else { format!("{kind}-{}", words.join("-")) }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;
    use crate::tests::test_folder;

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Thing {
        name: String,
        value: i64,
    }

    impl Named for Thing {
        const LIST: &'static str = "things";
        const MOST: usize = 5;

        fn name(&self) -> &str {
            &self.name
        }

        fn no_file(reason: String) -> Failure {
            Failure::new("thing.files", reason)
        }

        fn full() -> Failure {
            Failure::new("thing.full", "")
        }

        fn taken(_: &str) -> Failure {
            Failure::new("thing.taken", "")
        }
    }

    fn thing(name: &str, value: i64) -> Thing {
        Thing { name: name.to_owned(), value }
    }

    fn read(path: &Path) -> NamedList<Thing> {
        NamedList::read(Some(path), |_| None).expect("read")
    }

    #[test]
    fn they_are_kept_by_name_and_read_back() {
        let folder = test_folder("named-list");
        let path = folder.join("things.json");
        let mut kept = read(&path);
        assert!(kept.0.is_empty());
        kept.keep(thing("Quick winger", 16)).expect("kept");
        kept.keep(thing("Target man", 8)).expect("kept");
        // The same name, case aside, takes the place of the one kept.
        kept.keep(thing("quick winger", 19)).expect("kept");
        kept.write(Some(&path)).expect("written");
        assert_eq!(read(&path).all(), [thing("quick winger", 19), thing("Target man", 8)]);
        // A file that is no list of them is put aside, not written over.
        std::fs::write(&path, r#"{ "things": [{ "name": "Quick"#).expect("written");
        assert!(read(&path).0.is_empty());
        let aside = std::fs::read_to_string(folder.join("things.unreadable.json")).expect("put aside");
        assert!(aside.contains("Quick"));
        // No more than the app keeps, but a name that is kept can still be replaced.
        let mut full = NamedList::default();
        for number in 0..Thing::MOST {
            full.keep(thing(&format!("t{number}"), 1)).expect("kept");
        }
        assert_eq!(full.keep(thing("one more", 1)).expect_err("refused").code, "thing.full");
        assert!(full.keep(thing("T0", 2)).is_ok());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn an_edited_one_keeps_its_place_and_takes_no_other_s_name() {
        let mut kept = NamedList::default();
        for name in ["One", "Two", "Three"] {
            kept.keep(thing(name, 10)).expect("kept");
        }
        kept.change(thing("Second", 12), Some("Two")).expect("renamed");
        kept.change(thing("THREE", 13), Some("Three")).expect("its own name, in capitals");
        kept.change(thing("Four", 14), None).expect("a new one");
        let code = |result: Result<(), Failure>| result.expect_err("refused").code;
        assert_eq!(code(kept.change(thing("one", 1), Some("Second"))), "thing.taken");
        assert_eq!(code(kept.change(thing("One", 1), None)), "thing.taken");
        kept.delete("One");
        let names: Vec<String> = kept.all().into_iter().map(|one| one.name).collect();
        assert_eq!(names, ["Second", "THREE", "Four"]);
    }

    #[test]
    fn what_a_later_version_wrote_stays_in_the_file() {
        let folder = test_folder("named-list-later");
        std::fs::create_dir_all(&folder).expect("a folder");
        let path = folder.join("things.json");
        let later = r#"{ "things": [{ "name": "New", "teleport": true }, { "name": "Old", "value": 12 }] }"#;
        std::fs::write(&path, later).expect("written");
        let mut kept = read(&path);
        kept.keep(thing("Mine", 14)).expect("kept");
        kept.write(Some(&path)).expect("written");
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(text.contains("teleport"), "{text}");
        assert_eq!(read(&path).all(), [thing("Old", 12), thing("Mine", 14)]);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_file_is_named_after_what_it_holds() {
        assert_eq!(file_stem("template", "Youth plan"), "template-Youth-plan");
        assert_eq!(file_stem("package", r"Genç: 21/yaş \ altı"), "package-Genç-21-yaş-altı");
        assert_eq!(file_stem("template", "../.."), "template");
        assert_eq!(clean_name("  Youth\tplan \n").as_deref(), Some("Youthplan"));
        assert_eq!(clean_name(" \n "), None);
        assert_eq!(clean_name(&"x".repeat(80)).map(|name| name.len()), Some(LONGEST_NAME));
    }
}
