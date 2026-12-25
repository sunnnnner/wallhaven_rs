use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::types::{ListingKind, SortMode, TopRange, Wallpaper};

const MAX_HISTORY: usize = 200;
const MAX_SAVED_SEARCHES: usize = 20;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedSearch {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub listing: ListingKind,
    #[serde(default)]
    pub categories: i64,
    #[serde(default)]
    pub purity: i64,
    #[serde(default)]
    pub sorting: SortMode,
    #[serde(default)]
    pub sort_descending: bool,
    #[serde(default)]
    pub top_range: TopRange,
    #[serde(default)]
    pub atleast: String,
    #[serde(default)]
    pub resolutions: String,
    #[serde(default)]
    pub ratios: String,
    #[serde(default)]
    pub colors: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Library {
    #[serde(default)]
    pub favorites: Vec<Wallpaper>,
    #[serde(default)]
    pub history: Vec<Wallpaper>,
    #[serde(default)]
    pub saved_searches: Vec<SavedSearch>,
}

impl Library {
    pub fn is_favorite(&self, wallpaper: &Wallpaper) -> bool {
        self.favorites
            .iter()
            .any(|item| same_wallpaper(item, wallpaper))
    }

    pub fn toggle_favorite(&mut self, wallpaper: &Wallpaper) -> bool {
        if let Some(index) = self
            .favorites
            .iter()
            .position(|item| same_wallpaper(item, wallpaper))
        {
            self.favorites.remove(index);
            false
        } else {
            self.favorites.insert(0, wallpaper.clone());
            true
        }
    }

    pub fn record_history(&mut self, wallpaper: &Wallpaper) {
        self.history.retain(|item| !same_wallpaper(item, wallpaper));
        self.history.insert(0, wallpaper.clone());
        self.history.truncate(MAX_HISTORY);
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    pub fn save_search(&mut self, mut search: SavedSearch) {
        if search.name.trim().is_empty() {
            search.name = "未命名搜索".to_string();
        }
        if let Some(index) = self
            .saved_searches
            .iter()
            .position(|item| same_search(item, &search))
        {
            self.saved_searches.remove(index);
        }
        self.saved_searches.insert(0, search);
        self.saved_searches.truncate(MAX_SAVED_SEARCHES);
    }

    pub fn remove_search(&mut self, index: usize) -> Option<SavedSearch> {
        (index < self.saved_searches.len()).then(|| self.saved_searches.remove(index))
    }
}

fn same_wallpaper(left: &Wallpaper, right: &Wallpaper) -> bool {
    if !left.id.is_empty() && !right.id.is_empty() {
        left.id == right.id
    } else {
        left.name == right.name
    }
}

fn same_search(left: &SavedSearch, right: &SavedSearch) -> bool {
    left.query == right.query
        && left.listing == right.listing
        && left.categories == right.categories
        && left.purity == right.purity
        && left.sorting == right.sorting
        && left.sort_descending == right.sort_descending
        && left.top_range == right.top_range
        && left.atleast == right.atleast
        && left.resolutions == right.resolutions
        && left.ratios == right.ratios
        && left.colors == right.colors
}

pub fn library_path() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("liuguang-library.json")
}

fn legacy_library_path() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("wallhaven-library.json")
}

pub fn load() -> Result<Library, String> {
    load_preferred(&library_path(), &legacy_library_path())
}

fn load_preferred(primary: &Path, legacy: &Path) -> Result<Library, String> {
    if primary.exists() {
        load_from(primary)
    } else if legacy.exists() {
        load_from(legacy)
    } else {
        Ok(Library::default())
    }
}

pub fn save(library: &Library) -> Result<(), String> {
    save_to(library, &library_path())
}

fn load_from(path: &Path) -> Result<Library, String> {
    if !path.exists() {
        return Ok(Library::default());
    }
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("读取本地资料库失败: {error}"))?;
    serde_json::from_str(&text).map_err(|error| format!("解析本地资料库失败: {error}"))
}

fn save_to(library: &Library, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("创建资料库目录失败: {error}"))?;
    }
    let text = serde_json::to_string_pretty(library)
        .map_err(|error| format!("序列化本地资料库失败: {error}"))?;
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, text).map_err(|error| format!("写入本地资料库失败: {error}"))?;
    match std::fs::rename(&temp, path) {
        Ok(()) => Ok(()),
        Err(_) if path.exists() => {
            std::fs::remove_file(path).map_err(|error| format!("替换本地资料库失败: {error}"))?;
            std::fs::rename(&temp, path).map_err(|error| {
                let _ = std::fs::remove_file(&temp);
                format!("保存本地资料库失败: {error}")
            })
        }
        Err(error) => {
            let _ = std::fs::remove_file(&temp);
            Err(format!("保存本地资料库失败: {error}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wallpaper(id: &str) -> Wallpaper {
        Wallpaper {
            id: id.to_string(),
            name: format!("wallhaven-{id}.jpg"),
            ..Default::default()
        }
    }

    #[test]
    fn toggles_favorites_and_moves_revisited_items_to_front() {
        let mut library = Library::default();
        let first = wallpaper("aaa111");
        let second = wallpaper("bbb222");
        assert!(library.toggle_favorite(&first));
        assert!(!library.toggle_favorite(&first));
        assert!(!library.is_favorite(&first));

        library.record_history(&first);
        library.record_history(&second);
        library.record_history(&first);
        assert_eq!(
            library
                .history
                .iter()
                .map(|item| item.id.as_str())
                .collect::<Vec<_>>(),
            ["aaa111", "bbb222"]
        );
        library.clear_history();
        assert!(library.history.is_empty());
    }

    #[test]
    fn round_trips_library_file() {
        let mut library = Library::default();
        let item = wallpaper("abc123");
        library.toggle_favorite(&item);
        library.record_history(&item);
        library.save_search(SavedSearch {
            name: "暗色 4K".into(),
            query: "cyberpunk".into(),
            categories: 111,
            purity: 110,
            sort_descending: true,
            atleast: "3840x2160".into(),
            colors: "336699".into(),
            ..Default::default()
        });
        let path = std::env::temp_dir().join(format!(
            "wallhaven-library-test-{}.json",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        save_to(&library, &path).expect("library should save");
        let loaded = load_from(&path).expect("library should load");
        assert_eq!(loaded, library);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn reads_legacy_library_when_new_file_is_missing() {
        let dir =
            std::env::temp_dir().join(format!("liuguang-library-migration-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let primary = dir.join("liuguang-library.json");
        let legacy = dir.join("wallhaven-library.json");
        let mut library = Library::default();
        library.toggle_favorite(&wallpaper("legacy001"));
        save_to(&library, &legacy).expect("legacy library should save");

        let loaded = load_preferred(&primary, &legacy).expect("legacy library should load");
        assert_eq!(loaded, library);
        assert!(!primary.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deduplicates_and_updates_saved_searches() {
        let mut library = Library::default();
        let search = SavedSearch {
            name: "旧名字".into(),
            query: "city".into(),
            categories: 111,
            purity: 110,
            ..Default::default()
        };
        library.save_search(search.clone());
        library.save_search(SavedSearch {
            name: "新名字".into(),
            ..search
        });
        assert_eq!(library.saved_searches.len(), 1);
        assert_eq!(library.saved_searches[0].name, "新名字");
        assert!(library.remove_search(0).is_some());
        assert!(library.remove_search(0).is_none());
    }
}
