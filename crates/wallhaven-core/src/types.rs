use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Wallpaper {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub full_url: String,
    #[serde(default)]
    pub width: i32,
    #[serde(default)]
    pub height: i32,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub page_url: String,
    #[serde(default)]
    pub short_url: String,
    #[serde(default)]
    pub uploader: String,
    #[serde(default)]
    pub uploader_group: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub purity: String,
    #[serde(default)]
    pub ratio: String,
    #[serde(default)]
    pub file_size: u64,
    #[serde(default)]
    pub file_type: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub colors: Vec<String>,
    #[serde(default)]
    pub views: u64,
    #[serde(default)]
    pub favorites: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct WallpaperTag {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub name: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct WallpaperDetail {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub uploader: String,
    #[serde(default)]
    pub uploader_group: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub purity: String,
    #[serde(default)]
    pub ratio: String,
    #[serde(default)]
    pub file_size: u64,
    #[serde(default)]
    pub file_type: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub colors: Vec<String>,
    #[serde(default)]
    pub views: u64,
    #[serde(default)]
    pub favorites: u64,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub tags: Vec<WallpaperTag>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WallpaperPage {
    pub items: Vec<Wallpaper>,
    pub total: u64,
    pub last_page: u64,
    pub seed: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WallQuery {
    pub q: String,
    pub categories: i64,
    pub purity: i64,
    pub top_range: String,
    pub sorting: String,
    pub order: String,
    pub atleast: String,
    pub resolutions: String,
    pub ratios: String,
    pub colors: String,
    pub seed: String,
    pub page: i64,
}

impl WallQuery {
    fn endpoint(&self, base: &str) -> String {
        let mut url = reqwest::Url::parse(base).expect("valid Wallhaven endpoint");
        {
            let mut pairs = url.query_pairs_mut();
            pairs.append_pair("categories", &self.categories.to_string());
            pairs.append_pair("purity", &self.purity.to_string());
            pairs.append_pair("sorting", &self.sorting);
            pairs.append_pair("order", &self.order);
            pairs.append_pair("page", &self.page.to_string());
            for (name, value) in [
                ("q", self.q.as_str()),
                ("topRange", self.top_range.as_str()),
                ("atleast", self.atleast.as_str()),
                ("resolutions", self.resolutions.as_str()),
                ("ratios", self.ratios.as_str()),
                ("colors", self.colors.as_str()),
                ("seed", self.seed.as_str()),
            ] {
                if !value.trim().is_empty() {
                    pairs.append_pair(name, value.trim());
                }
            }
        }
        url.into()
    }

    pub fn url(&self) -> String {
        self.endpoint("https://wallhaven.cc/search")
    }

    pub fn api_url(&self) -> String {
        self.endpoint("https://wallhaven.cc/api/v1/search")
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum ListingKind {
    #[default]
    Latest,
    Top,
    Hot,
    Random,
}

impl ListingKind {
    pub const ALL: [ListingKind; 4] = [
        ListingKind::Latest,
        ListingKind::Top,
        ListingKind::Hot,
        ListingKind::Random,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ListingKind::Latest => "最新",
            ListingKind::Top => "排行榜",
            ListingKind::Hot => "热门",
            ListingKind::Random => "随机",
        }
    }

    pub fn query(self, page: u32) -> WallQuery {
        match self {
            ListingKind::Latest => WallQuery {
                categories: 111,
                purity: 110,
                sorting: "date_added".into(),
                order: "desc".into(),
                page: i64::from(page),
                ..Default::default()
            },
            ListingKind::Top => WallQuery {
                categories: 111,
                purity: 110,
                top_range: "6M".into(),
                sorting: "toplist".into(),
                order: "desc".into(),
                page: i64::from(page),
                ..Default::default()
            },
            ListingKind::Hot => WallQuery {
                categories: 111,
                purity: 110,
                sorting: "hot".into(),
                order: "asc".into(),
                page: i64::from(page),
                ..Default::default()
            },
            ListingKind::Random => WallQuery {
                categories: 111,
                purity: 110,
                sorting: "random".into(),
                order: "desc".into(),
                page: i64::from(page),
                ..Default::default()
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum SortMode {
    #[default]
    Default,
    Relevance,
    DateAdded,
    Views,
    Favorites,
    Random,
    Toplist,
    Hot,
}

impl SortMode {
    pub const ALL: [SortMode; 8] = [
        SortMode::Default,
        SortMode::Relevance,
        SortMode::DateAdded,
        SortMode::Views,
        SortMode::Favorites,
        SortMode::Random,
        SortMode::Toplist,
        SortMode::Hot,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SortMode::Default => "默认",
            SortMode::Relevance => "相关",
            SortMode::DateAdded => "最新",
            SortMode::Views => "浏览",
            SortMode::Favorites => "收藏",
            SortMode::Random => "随机",
            SortMode::Toplist => "排行",
            SortMode::Hot => "热门",
        }
    }

    pub fn api_value(self) -> Option<&'static str> {
        match self {
            SortMode::Default => None,
            SortMode::Relevance => Some("relevance"),
            SortMode::DateAdded => Some("date_added"),
            SortMode::Views => Some("views"),
            SortMode::Favorites => Some("favorites"),
            SortMode::Random => Some("random"),
            SortMode::Toplist => Some("toplist"),
            SortMode::Hot => Some("hot"),
        }
    }

    pub fn order(self) -> Option<&'static str> {
        match self {
            SortMode::Default => None,
            SortMode::Hot => Some("asc"),
            _ => Some("desc"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum TopRange {
    Day,
    ThreeDays,
    Week,
    Month,
    ThreeMonths,
    #[default]
    SixMonths,
    Year,
}

impl TopRange {
    pub const ALL: [TopRange; 7] = [
        TopRange::Day,
        TopRange::ThreeDays,
        TopRange::Week,
        TopRange::Month,
        TopRange::ThreeMonths,
        TopRange::SixMonths,
        TopRange::Year,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TopRange::Day => "1 天",
            TopRange::ThreeDays => "3 天",
            TopRange::Week => "1 周",
            TopRange::Month => "1 月",
            TopRange::ThreeMonths => "3 月",
            TopRange::SixMonths => "6 月",
            TopRange::Year => "1 年",
        }
    }

    pub fn value(self) -> &'static str {
        match self {
            TopRange::Day => "1d",
            TopRange::ThreeDays => "3d",
            TopRange::Week => "1w",
            TopRange::Month => "1M",
            TopRange::ThreeMonths => "3M",
            TopRange::SixMonths => "6M",
            TopRange::Year => "1y",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FitMode {
    Contain,
    Cover,
    Fill,
    ScaleDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    Basic,
    Network,
    Appearance,
    Download,
    About,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum NamingRule {
    #[default]
    Original,
    Timestamp,
    Custom,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    #[default]
    Dark,
    Auto,
}
