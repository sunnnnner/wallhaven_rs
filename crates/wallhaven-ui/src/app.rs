use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use cpui::{
    App, AppControl, Appearance, Bitmap, Frame, Key, Options, Rect, Tone, Ui, Waker, Window,
};

use wallhaven_core::{
    config, library, network, Config, FitMode, Http, Library, ListingKind, NamingRule, SavedSearch,
    SettingsTab, SortMode, ThemeMode, TopRange, WallQuery, Wallpaper, WallpaperDetail,
    WallpaperPage,
};

pub(crate) const PREVIEW_TAG: u32 = 1;
pub(crate) const THUMB_TAG_BASE: u32 = 1000;
pub(crate) const EXPORT_DIALOG: &str = "export-png";
const MAX_THUMB_INFLIGHT: usize = 6;
static TIMESTAMP_FILE_SEQUENCE: AtomicU64 = AtomicU64::new(0);
type DownloadBatchQueue = Arc<Mutex<VecDeque<(Wallpaper, String)>>>;

pub(crate) fn settings_window() -> Window {
    Window::named("settings")
}

pub(crate) fn settings_options() -> Options {
    Options::new("应用设置")
        .size(860, 680)
        .min_size(640, 520)
        .parent(Window::MAIN)
        .app_id(crate::APP_ID)
}

pub(crate) enum AppEvent {
    PageLoaded {
        epoch: u64,
        kind: ListingKind,
        page: u32,
        result: Result<WallpaperPage, String>,
    },
    DetailLoaded {
        id: String,
        result: Result<Box<WallpaperDetail>, String>,
    },
    WallpaperActivated {
        id: String,
        result: Result<Box<Wallpaper>, String>,
    },
    ThumbnailLoaded {
        url: String,
        request_id: u64,
        result: Result<Bitmap, String>,
    },
    PreviewLoaded {
        url: String,
        result: Result<Bitmap, String>,
    },
    DownloadDone {
        file_name: String,
        result: Result<(), String>,
        batch: Option<u64>,
    },
    WallpaperDone {
        file_name: String,
        result: Result<(), String>,
    },
    ProxyTested(Result<u64, String>),
    ExportDone(Result<PathBuf, String>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImageState {
    Loading,
    Ready,
    Failed,
}

pub(crate) struct ThumbEntry {
    pub(crate) bitmap: Option<Bitmap>,
    pub(crate) state: ImageState,
    pub(crate) last_used: u64,
    pub(crate) revision: u64,
    pub(crate) request_id: u64,
}

pub(crate) struct PreviewScaled {
    revision: u64,
    fit: FitMode,
    width: u32,
    height: u32,
    bitmap: Bitmap,
}

pub(crate) struct ScaledThumb {
    bitmap: Bitmap,
    last_used: u64,
}

pub(crate) enum ThumbView {
    Loading,
    Ready,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LocalView {
    Explore,
    Favorites,
    History,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ExportMode {
    #[default]
    Crop,
    Fit,
}

#[derive(Clone, Debug)]
pub(crate) struct ExportDraft {
    pub(crate) width: String,
    pub(crate) height: String,
    pub(crate) mode: ExportMode,
    pub(crate) exporting: bool,
    pub(crate) error: Option<String>,
    pub(crate) last_path: Option<String>,
}

impl Default for ExportDraft {
    fn default() -> Self {
        Self {
            width: "1920".to_string(),
            height: "1080".to_string(),
            mode: ExportMode::Crop,
            exporting: false,
            error: None,
            last_path: None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct BatchState {
    pub(crate) id: u64,
    pub(crate) total: usize,
    pub(crate) success: usize,
    pub(crate) failed: usize,
    pub(crate) cancelled: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct SettingsDraft {
    pub(crate) download_path: String,
    pub(crate) enable_proxy: bool,
    pub(crate) proxy: String,
    pub(crate) naming_rule: NamingRule,
    pub(crate) custom_prefix: String,
    pub(crate) open_folder_after_download: bool,
    pub(crate) theme: ThemeMode,
    pub(crate) thumbnail_size: i32,
    pub(crate) sidebar_width: i32,
    pub(crate) show_resolution: bool,
    pub(crate) show_size: bool,
    pub(crate) show_views: bool,
    pub(crate) concurrent_downloads: i32,
    pub(crate) auto_deduplicate: bool,
    pub(crate) download_notification: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FilterDraft {
    pub(crate) general: bool,
    pub(crate) anime: bool,
    pub(crate) people: bool,
    pub(crate) sfw: bool,
    pub(crate) sketchy: bool,
    pub(crate) sorting: SortMode,
    pub(crate) sort_descending: bool,
    pub(crate) top_range: TopRange,
    pub(crate) atleast: String,
    pub(crate) resolutions: String,
    pub(crate) ratios: String,
    pub(crate) colors: String,
}

impl Default for FilterDraft {
    fn default() -> Self {
        Self {
            general: true,
            anime: true,
            people: true,
            sfw: true,
            sketchy: true,
            sorting: SortMode::Default,
            sort_descending: true,
            top_range: TopRange::SixMonths,
            atleast: String::new(),
            resolutions: String::new(),
            ratios: String::new(),
            colors: String::new(),
        }
    }
}

impl FilterDraft {
    pub(crate) fn category_mask(&self) -> i64 {
        i64::from(self.general) * 100 + i64::from(self.anime) * 10 + i64::from(self.people)
    }

    pub(crate) fn purity_mask(&self) -> i64 {
        i64::from(self.sfw) * 100 + i64::from(self.sketchy) * 10
    }

    pub(crate) fn from_saved(search: &SavedSearch) -> Self {
        Self {
            general: search.categories & 100 != 0,
            anime: search.categories & 10 != 0,
            people: search.categories & 1 != 0,
            sfw: search.purity & 100 != 0,
            sketchy: search.purity & 10 != 0,
            sorting: search.sorting,
            sort_descending: search.sort_descending,
            top_range: search.top_range,
            atleast: search.atleast.clone(),
            resolutions: search.resolutions.clone(),
            ratios: search.ratios.clone(),
            colors: search.colors.clone(),
        }
    }

    pub(crate) fn to_saved(
        &self,
        name: String,
        query: String,
        listing: ListingKind,
    ) -> SavedSearch {
        SavedSearch {
            name,
            query,
            listing,
            categories: self.category_mask(),
            purity: self.purity_mask(),
            sorting: self.sorting,
            sort_descending: self.sort_descending,
            top_range: self.top_range,
            atleast: self.atleast.clone(),
            resolutions: self.resolutions.clone(),
            ratios: self.ratios.clone(),
            colors: self.colors.clone(),
        }
    }
}

impl SettingsDraft {
    pub(crate) fn defaults(theme: ThemeMode) -> Self {
        Self {
            download_path: config::default_download_path(),
            enable_proxy: false,
            proxy: String::new(),
            naming_rule: NamingRule::Original,
            custom_prefix: String::new(),
            open_folder_after_download: false,
            theme,
            thumbnail_size: 180,
            sidebar_width: 320,
            show_resolution: true,
            show_size: false,
            show_views: false,
            concurrent_downloads: 3,
            auto_deduplicate: true,
            download_notification: true,
        }
    }

    pub(crate) fn from_config(config: &Config, theme: ThemeMode) -> Self {
        let mut draft = Self::defaults(theme);
        draft.download_path = config.download_path.clone();
        if let Some(proxy) = &config.proxy {
            draft.enable_proxy = !proxy.trim().is_empty();
            draft.proxy = proxy.clone();
        }
        draft.theme = config.theme;
        draft.thumbnail_size = config.thumbnail_size;
        draft.sidebar_width = config.sidebar_width;
        draft.show_resolution = config.show_resolution;
        draft.show_size = config.show_size;
        draft.show_views = config.show_views;
        draft.naming_rule = config.naming_rule;
        draft.custom_prefix = config.custom_prefix.clone();
        draft.open_folder_after_download = config.open_folder_after_download;
        draft.concurrent_downloads = config.concurrent_downloads;
        draft.auto_deduplicate = config.auto_deduplicate;
        draft.download_notification = config.download_notification;
        draft
    }
}

pub struct WallhavenApp {
    pub(crate) config: Config,
    pub(crate) draft: SettingsDraft,
    pub(crate) theme_mode: ThemeMode,
    pub(crate) settings_tab: SettingsTab,
    pub(crate) settings_error: Option<String>,
    pub(crate) settings_snapshot: Option<(SettingsDraft, ThemeMode)>,
    pub(crate) main_toasts: Vec<(String, Tone)>,
    pub(crate) pending_appearance: Option<Appearance>,
    pub(crate) testing_proxy: bool,
    pub(crate) proxy_latency: Option<u64>,
    pub(crate) proxy_test_error: Option<String>,
    pub(crate) http: Http,
    pub(crate) tx: Sender<AppEvent>,
    rx: Receiver<AppEvent>,
    pub(crate) library: Library,
    pub(crate) local_view: LocalView,
    pub(crate) export: Option<ExportDraft>,

    pub(crate) current_kind: ListingKind,
    pub(crate) images: Vec<Wallpaper>,
    pub(crate) next_page: u32,
    pub(crate) page_loading: bool,
    pub(crate) ended: bool,
    pub(crate) page_error: Option<String>,
    pub(crate) total_results: u64,
    listing_epoch: u64,

    pub(crate) selected: HashSet<String>,
    pub(crate) preview_name: Option<String>,
    pub(crate) preview_url: Option<String>,
    pub(crate) preview_bitmap: Option<Bitmap>,
    pub(crate) preview_scaled: Option<PreviewScaled>,
    pub(crate) preview_revision: u64,
    pub(crate) preview_loading: bool,
    pub(crate) preview_error: Option<String>,
    pub(crate) preview_mockup: bool,
    pub(crate) fit: FitMode,

    pub(crate) thumbs: HashMap<String, ThumbEntry>,
    pub(crate) thumb_scaled: HashMap<(String, u32, u32), ScaledThumb>,
    pub(crate) thumb_queue: VecDeque<String>,
    pub(crate) thumb_inflight: usize,
    thumb_seq: u64,
    pub(crate) render_tick: u64,
    pub(crate) search: String,
    pub(crate) applied_search: String,
    pub(crate) filters: FilterDraft,
    pub(crate) show_filters: bool,
    pub(crate) filter_error: Option<String>,
    pub(crate) random_seed: String,
    pub(crate) logo: Option<Bitmap>,

    pub(crate) details: HashMap<String, WallpaperDetail>,
    pub(crate) detail_pending: HashSet<String>,
    pub(crate) detail_errors: HashMap<String, String>,
    activation_pending: HashSet<String>,
    pub(crate) downloading: HashSet<String>,
    pub(crate) setting_wallpaper: HashSet<String>,
    pub(crate) batch: Option<BatchState>,
    batch_queue: Option<DownloadBatchQueue>,
    batch_seq: u64,
}

impl WallhavenApp {
    pub fn new(config: Config) -> Self {
        let (tx, rx) = channel();
        let http = Http::new(config.proxy.clone());
        let theme_mode = config.theme;
        let draft = SettingsDraft::from_config(&config, theme_mode);
        let logo = Bitmap::from_png(include_bytes!("../../../assets/icons/128x128.png")).ok();
        let (library, library_warning) = match library::load() {
            Ok(library) => (library, None),
            Err(error) => {
                eprintln!("读取本地资料库失败，使用空资料库: {error}");
                (
                    Library::default(),
                    Some((format!("读取本地收藏失败：{error}"), Tone::Danger)),
                )
            }
        };
        let main_toasts = library_warning.into_iter().collect();
        Self {
            config,
            draft,
            theme_mode,
            settings_tab: SettingsTab::Basic,
            settings_error: None,
            settings_snapshot: None,
            main_toasts,
            pending_appearance: None,
            testing_proxy: false,
            proxy_latency: None,
            proxy_test_error: None,
            http,
            tx,
            rx,
            library,
            local_view: LocalView::Explore,
            export: None,
            current_kind: ListingKind::Latest,
            images: Vec::new(),
            next_page: 1,
            page_loading: false,
            ended: false,
            page_error: None,
            total_results: 0,
            listing_epoch: 0,
            selected: HashSet::new(),
            preview_name: None,
            preview_url: None,
            preview_bitmap: None,
            preview_scaled: None,
            preview_revision: 0,
            preview_loading: false,
            preview_error: None,
            preview_mockup: false,
            fit: FitMode::Contain,
            thumbs: HashMap::new(),
            thumb_scaled: HashMap::new(),
            thumb_queue: VecDeque::new(),
            thumb_inflight: 0,
            thumb_seq: 0,
            render_tick: 0,
            search: String::new(),
            applied_search: String::new(),
            filters: FilterDraft::default(),
            show_filters: false,
            filter_error: None,
            random_seed: String::new(),
            logo,
            details: HashMap::new(),
            detail_pending: HashSet::new(),
            detail_errors: HashMap::new(),
            activation_pending: HashSet::new(),
            downloading: HashSet::new(),
            setting_wallpaper: HashSet::new(),
            batch: None,
            batch_queue: None,
            batch_seq: 0,
        }
    }

    pub fn activate(&mut self, argument: &str, waker: Waker) {
        let Some(id) = network::wallpaper_id_from_url(argument) else {
            return;
        };
        self.open_wallpaper_id(id, waker);
    }

    fn open_wallpaper_id(&mut self, id: String, waker: Waker) {
        if let Some(name) = self
            .images
            .iter()
            .find(|item| item.id == id)
            .map(|item| item.name.clone())
        {
            self.open_preview(name, waker);
            return;
        }
        if !self.activation_pending.insert(id.clone()) {
            return;
        }
        let http = self.http.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = network::fetch_wallpaper(&http, &id).map(Box::new);
            let _ = tx.send(AppEvent::WallpaperActivated { id, result });
            waker.wake();
        });
    }

    pub(crate) fn drain_events(&mut self, waker: Waker) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                AppEvent::PageLoaded {
                    epoch,
                    kind,
                    page,
                    result,
                } => {
                    if epoch != self.listing_epoch || kind != self.current_kind {
                        continue;
                    }
                    self.page_loading = false;
                    match result {
                        Ok(page_result) => {
                            let exhausted = merge_page(&mut self.images, page_result.items);
                            self.total_results = page_result.total;
                            if let Some(seed) = page_result.seed {
                                self.random_seed = seed;
                            }
                            self.ended = if page_result.last_page > 0 {
                                u64::from(page) >= page_result.last_page
                            } else {
                                exhausted
                            };
                            self.next_page = page + 1;
                            self.page_error = None;
                        }
                        Err(error) => {
                            self.page_error = Some(error);
                        }
                    }
                }
                AppEvent::DetailLoaded { id, result } => {
                    self.detail_pending.remove(&id);
                    match result {
                        Ok(detail) => {
                            self.detail_errors.remove(&id);
                            self.details.insert(id, *detail);
                        }
                        Err(error) => {
                            self.detail_errors.insert(id, error);
                        }
                    }
                }
                AppEvent::WallpaperActivated { id, result } => {
                    self.activation_pending.remove(&id);
                    match result {
                        Ok(wallpaper) => {
                            if !self.images.iter().any(|item| item.id == wallpaper.id) {
                                self.images.insert(0, *wallpaper);
                                self.total_results = self.total_results.saturating_add(1);
                            }
                            if let Some(name) = self
                                .images
                                .iter()
                                .find(|item| item.id == id)
                                .map(|item| item.name.clone())
                            {
                                self.open_preview(name, waker.clone());
                            }
                        }
                        Err(error) => {
                            self.main_toasts
                                .push((format!("打开壁纸失败：{error}"), Tone::Danger));
                        }
                    }
                }
                AppEvent::ThumbnailLoaded {
                    url,
                    request_id,
                    result,
                } => {
                    let mut matched = false;
                    if let Some(entry) = self.thumbs.get_mut(&url) {
                        if entry.request_id == request_id {
                            match result {
                                Ok(bitmap) => {
                                    entry.bitmap = Some(bitmap);
                                    entry.state = ImageState::Ready;
                                }
                                Err(_) => {
                                    entry.bitmap = None;
                                    entry.state = ImageState::Failed;
                                }
                            }
                            entry.revision = entry.revision.wrapping_add(1);
                            matched = true;
                        }
                    }
                    if matched {
                        self.thumb_scaled.retain(|(key, _, _), _| key != &url);
                    }
                    if matched {
                        self.thumb_inflight = self.thumb_inflight.saturating_sub(1);
                    }
                }
                AppEvent::PreviewLoaded { url, result } => {
                    if self.preview_url.as_deref() != Some(url.as_str()) {
                        continue;
                    }
                    self.preview_loading = false;
                    match result {
                        Ok(bitmap) => {
                            self.preview_bitmap = Some(bitmap);
                            self.preview_scaled = None;
                            self.preview_revision = self.preview_revision.wrapping_add(1);
                            self.preview_error = None;
                        }
                        Err(error) => {
                            self.preview_bitmap = None;
                            self.preview_scaled = None;
                            self.preview_revision = self.preview_revision.wrapping_add(1);
                            self.preview_error = Some(error);
                        }
                    }
                }
                AppEvent::DownloadDone {
                    file_name,
                    result,
                    batch,
                } => {
                    self.downloading.remove(&file_name);
                    if batch.is_some()
                        && result.is_err()
                        && self.images.iter().any(|image| image.name == file_name)
                    {
                        self.selected.insert(file_name.clone());
                    }
                    if let Some(id) = batch {
                        let mut report = None;
                        if let Some(state) = self.batch.as_mut() {
                            if state.id == id {
                                if result.is_ok() {
                                    state.success += 1;
                                } else {
                                    state.failed += 1;
                                }
                                if state.success + state.failed >= state.total {
                                    report = self.batch.take();
                                }
                            }
                        }
                        if let Some(report) = report {
                            self.batch_queue = None;
                            let message = if report.cancelled {
                                format!(
                                    "批量下载已取消！已完成: {} 张, 失败: {} 张",
                                    report.success, report.failed
                                )
                            } else {
                                format!(
                                    "下载完成！成功: {} 张, 失败: {} 张",
                                    report.success, report.failed
                                )
                            };
                            if report.failed == 0 && !report.cancelled {
                                if self.config.download_notification {
                                    self.main_toasts.push((message, Tone::Success));
                                }
                            } else {
                                self.main_toasts.push((message, Tone::Warning));
                            }
                            if self.config.open_folder_after_download {
                                if let Err(error) = open::that(&self.config.download_path) {
                                    self.main_toasts
                                        .push((format!("打开下载目录失败：{error}"), Tone::Danger));
                                }
                            }
                        }
                    } else {
                        match result {
                            Ok(()) => {
                                if self.config.download_notification {
                                    self.main_toasts
                                        .push(("图片下载成功！".to_string(), Tone::Success));
                                }
                                if self.config.open_folder_after_download {
                                    if let Err(error) = open::that(&self.config.download_path) {
                                        self.main_toasts.push((
                                            format!("打开下载目录失败：{error}"),
                                            Tone::Danger,
                                        ));
                                    }
                                }
                            }
                            Err(error) => {
                                self.main_toasts
                                    .push((format!("图片下载失败：{error}"), Tone::Danger));
                            }
                        }
                    }
                }
                AppEvent::WallpaperDone { file_name, result } => {
                    self.setting_wallpaper.remove(&file_name);
                    match result {
                        Ok(()) => {
                            self.main_toasts
                                .push(("已成功设置为桌面壁纸！".to_string(), Tone::Success));
                        }
                        Err(error) => {
                            self.main_toasts
                                .push((format!("设置壁纸失败：{error}"), Tone::Danger));
                        }
                    }
                }
                AppEvent::ProxyTested(result) => {
                    self.testing_proxy = false;
                    match result {
                        Ok(latency) => {
                            self.proxy_latency = Some(latency);
                            self.proxy_test_error = None;
                        }
                        Err(error) => {
                            self.proxy_latency = None;
                            self.proxy_test_error = Some(error);
                        }
                    }
                }
                AppEvent::ExportDone(result) => {
                    if let Some(export) = self.export.as_mut() {
                        export.exporting = false;
                        match result {
                            Ok(path) => {
                                export.error = None;
                                export.last_path = Some(path.display().to_string());
                            }
                            Err(error) => {
                                export.last_path = None;
                                export.error = Some(error);
                            }
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn start_page_load(&mut self, waker: Waker) {
        if self.local_view != LocalView::Explore || self.page_loading || self.ended {
            return;
        }
        let page = self.next_page;
        let query = self.build_query(page);
        let http = self.http.clone();
        let tx = self.tx.clone();
        let epoch = self.listing_epoch;
        let kind = self.current_kind;
        self.page_loading = true;
        self.page_error = None;
        thread::spawn(move || {
            let result = network::fetch_page(&http, &query);
            let _ = tx.send(AppEvent::PageLoaded {
                epoch,
                kind,
                page,
                result,
            });
            waker.wake();
        });
    }

    pub(crate) fn build_query(&self, page: u32) -> WallQuery {
        let mut query = self.current_kind.query(page);
        query.q = self.applied_search.trim().to_string();
        query.categories = self.filters.category_mask();
        query.purity = self.filters.purity_mask();
        query.atleast = self.filters.atleast.trim().to_string();
        query.resolutions = self.filters.resolutions.trim().to_string();
        query.ratios = self.filters.ratios.trim().to_string();
        query.colors = self.filters.colors.trim().to_string();
        if let Some(sorting) = self.filters.sorting.api_value() {
            query.sorting = sorting.to_string();
            query.order = if self.filters.sort_descending {
                "desc".to_string()
            } else {
                "asc".to_string()
            };
        } else if !query.q.is_empty() && self.current_kind == ListingKind::Latest {
            query.sorting = "relevance".to_string();
            query.order = "desc".to_string();
        }
        if query.sorting == "toplist" {
            query.top_range = self.filters.top_range.value().to_string();
        } else {
            query.top_range.clear();
        }
        if query.sorting == "random" {
            query.seed = self.random_seed.clone();
        }
        query
    }

    pub(crate) fn apply_query(&mut self, ui: &mut Ui<'_>, query: String) -> bool {
        self.search = query.trim().to_string();
        self.apply_filters(ui)
    }

    pub(crate) fn apply_filters(&mut self, ui: &mut Ui<'_>) -> bool {
        let validation = (|| -> Result<(), String> {
            if self.filters.category_mask() == 0 {
                return Err("请至少选择一种壁纸类型".to_string());
            }
            if self.filters.purity_mask() == 0 {
                return Err("请至少选择 SFW 或 Sketchy".to_string());
            }
            self.filters.atleast =
                normalize_dimensions(&self.filters.atleast, "最低分辨率", "例如 2560x1440")?;
            self.filters.resolutions =
                normalize_dimensions(&self.filters.resolutions, "精确分辨率", "例如 3840x2160")?;
            self.filters.ratios =
                normalize_dimensions(&self.filters.ratios, "画幅比例", "例如 16x9")?;
            self.filters.colors = normalize_colors(&self.filters.colors)?;
            Ok(())
        })();
        match validation {
            Ok(()) => {
                self.applied_search = self.search.trim().to_string();
                self.filter_error = None;
                self.reset_listing(ui.waker());
                true
            }
            Err(error) => {
                self.filter_error = Some(error.clone());
                ui.toast(error).warning();
                false
            }
        }
    }

    pub(crate) fn clear_filters(&mut self, ui: &mut Ui<'_>) {
        self.search.clear();
        self.applied_search.clear();
        self.filters = FilterDraft::default();
        self.filter_error = None;
        self.reset_listing(ui.waker());
    }

    pub(crate) fn active_filter_count(&self) -> usize {
        let mut count = usize::from(!self.applied_search.trim().is_empty());
        count += usize::from(self.filters.category_mask() != 111);
        count += usize::from(self.filters.purity_mask() != 110);
        count += usize::from(self.filters.sorting != SortMode::Default);
        let uses_top_range =
            self.current_kind == ListingKind::Top || self.filters.sorting == SortMode::Toplist;
        count += usize::from(uses_top_range && self.filters.top_range != TopRange::SixMonths);
        count += usize::from(!self.filters.atleast.trim().is_empty());
        count += usize::from(!self.filters.resolutions.trim().is_empty());
        count += usize::from(!self.filters.ratios.trim().is_empty());
        count += usize::from(!self.filters.colors.trim().is_empty());
        count
    }

    pub(crate) fn reset_listing(&mut self, waker: Waker) {
        self.random_seed.clear();
        self.local_view = LocalView::Explore;
        self.listing_epoch = self.listing_epoch.wrapping_add(1);
        self.images.clear();
        self.total_results = 0;
        self.selected.clear();
        self.thumbs.clear();
        self.thumb_scaled.clear();
        self.thumb_queue.clear();
        self.thumb_inflight = 0;
        self.next_page = 1;
        self.page_loading = false;
        self.ended = false;
        self.page_error = None;
        self.close_preview();
        self.start_page_load(waker);
    }

    pub(crate) fn retry_page(&mut self, waker: Waker) {
        self.page_error = None;
        self.start_page_load(waker);
    }

    pub(crate) fn ensure_initial_page(&mut self, waker: Waker) {
        if self.local_view == LocalView::Explore
            && self.images.is_empty()
            && !self.page_loading
            && !self.ended
            && self.page_error.is_none()
            && self.next_page == 1
        {
            self.start_page_load(waker);
        }
    }

    pub(crate) fn show_local(&mut self, view: LocalView) {
        self.local_view = view;
        self.listing_epoch = self.listing_epoch.wrapping_add(1);
        self.page_loading = false;
        self.page_error = None;
        self.next_page = 1;
        self.ended = true;
        self.selected.clear();
        self.thumb_queue.clear();
        self.close_preview();
        self.images = match view {
            LocalView::Favorites => self.library.favorites.clone(),
            LocalView::History => self.library.history.clone(),
            LocalView::Explore => Vec::new(),
        };
        self.total_results = self.images.len() as u64;
    }

    pub(crate) fn refresh_current_view(&mut self, waker: Waker) {
        if self.local_view == LocalView::Explore {
            self.reset_listing(waker);
        } else {
            self.show_local(self.local_view);
        }
    }

    fn remember_current_history(&mut self) {
        let Some(image) = self.current_image().cloned() else {
            return;
        };
        self.library.record_history(&image);
        if let Err(error) = library::save(&self.library) {
            eprintln!("保存浏览历史失败: {error}");
        }
    }

    pub(crate) fn toggle_favorite(&mut self, name: &str) -> Result<bool, String> {
        let Some(image) = self.images.iter().find(|item| item.name == name).cloned() else {
            return Err("找不到要收藏的壁纸".to_string());
        };
        let favorite = self.library.toggle_favorite(&image);
        if let Err(error) = library::save(&self.library) {
            self.library.toggle_favorite(&image);
            return Err(error);
        }
        if self.local_view == LocalView::Favorites && !favorite {
            self.images.retain(|item| item.name != name);
            self.selected.remove(name);
            self.total_results = self.images.len() as u64;
            if self.preview_name.as_deref() == Some(name) {
                self.close_preview();
            }
        }
        Ok(favorite)
    }

    pub(crate) fn clear_history(&mut self) -> Result<(), String> {
        let previous = self.library.history.clone();
        self.library.clear_history();
        if let Err(error) = library::save(&self.library) {
            self.library.history = previous;
            return Err(error);
        }
        if self.local_view == LocalView::History {
            self.show_local(LocalView::History);
        }
        Ok(())
    }

    pub(crate) fn open_export_dialog(&mut self, ui: &mut Ui<'_>) {
        self.export = Some(ExportDraft::default());
        ui.open_dialog(EXPORT_DIALOG);
    }

    pub(crate) fn close_export_dialog(&mut self, ui: &mut Ui<'_>) {
        self.export = None;
        ui.close_dialog(EXPORT_DIALOG);
    }

    pub(crate) fn start_export(&mut self, ui: &mut Ui<'_>) {
        let Some(export) = self.export.as_ref() else {
            return;
        };
        if export.exporting {
            return;
        }
        let (width, height) = match parse_export_dimensions(&export.width, &export.height) {
            Ok(size) => size,
            Err(error) => {
                self.set_export_error(error);
                return;
            }
        };
        let mode = export.mode;
        let Some(image) = self.current_image().cloned() else {
            self.set_export_error("当前没有可导出的壁纸".to_string());
            return;
        };
        let Some(source) = self.preview_bitmap.clone() else {
            self.set_export_error("高清原图尚未加载完成，请稍后再试".to_string());
            return;
        };
        let destination =
            PathBuf::from(&self.config.download_path).join(export_file_name(&image, width, height));
        if let Some(export) = self.export.as_mut() {
            export.exporting = true;
            export.error = None;
            export.last_path = None;
        }
        let tx = self.tx.clone();
        let waker = ui.waker();
        thread::spawn(move || {
            let result = write_export_png(&source, width, height, mode, &destination);
            let _ = tx.send(AppEvent::ExportDone(result));
            waker.wake();
        });
    }

    fn set_export_error(&mut self, error: String) {
        if let Some(export) = self.export.as_mut() {
            export.exporting = false;
            export.last_path = None;
            export.error = Some(error);
        }
    }

    pub(crate) fn save_current_search(&mut self, ui: &mut Ui<'_>) -> Result<(), String> {
        if !self.apply_filters(ui) {
            return Err("当前搜索条件无效".to_string());
        }
        let name = self.saved_search_name();
        let search = self
            .filters
            .to_saved(name, self.applied_search.clone(), self.current_kind);
        let previous = self.library.saved_searches.clone();
        self.library.save_search(search);
        if let Err(error) = library::save(&self.library) {
            self.library.saved_searches = previous;
            return Err(error);
        }
        Ok(())
    }

    pub(crate) fn load_saved_search(&mut self, index: usize, ui: &mut Ui<'_>) {
        let Some(saved) = self.library.saved_searches.get(index).cloned() else {
            return;
        };
        self.filters = FilterDraft::from_saved(&saved);
        self.search = saved.query.clone();
        self.applied_search = saved.query;
        self.current_kind = saved.listing;
        let _ = self.apply_filters(ui);
    }

    pub(crate) fn delete_saved_search(&mut self, index: usize) -> Result<(), String> {
        let previous = self.library.saved_searches.clone();
        if self.library.remove_search(index).is_none() {
            return Err("找不到要删除的已保存搜索".to_string());
        }
        if let Err(error) = library::save(&self.library) {
            self.library.saved_searches = previous;
            return Err(error);
        }
        Ok(())
    }

    fn saved_search_name(&self) -> String {
        let query = self.applied_search.trim();
        if !query.is_empty() {
            let mut name: String = query.chars().take(24).collect();
            if query.chars().count() > 24 {
                name.push('…');
            }
            return name;
        }
        if !self.filters.colors.trim().is_empty() {
            return format!("颜色 {}", self.filters.colors.trim());
        }
        if !self.filters.atleast.trim().is_empty() {
            return format!("{} 以上", self.filters.atleast.trim());
        }
        "自定义搜索".to_string()
    }

    pub(crate) fn current_image(&self) -> Option<&Wallpaper> {
        let name = self.preview_name.as_deref()?;
        self.images.iter().find(|item| item.name == name)
    }

    pub(crate) fn current_image_index(&self) -> Option<usize> {
        let name = self.preview_name.as_deref()?;
        self.images.iter().position(|item| item.name == name)
    }

    pub(crate) fn open_preview(&mut self, name: String, waker: Waker) {
        self.preview_name = Some(name);
        self.preview_mockup = false;
        self.remember_current_history();
        self.request_preview(waker.clone());
        self.request_current_detail(waker);
    }

    pub(crate) fn request_preview(&mut self, waker: Waker) {
        let Some(image) = self.current_image() else {
            return;
        };
        let url = image.full_url.clone();
        if self.preview_url.as_deref() == Some(url.as_str())
            && (self.preview_bitmap.is_some() || self.preview_loading)
        {
            return;
        }
        self.preview_url = Some(url.clone());
        self.preview_bitmap = None;
        self.preview_scaled = None;
        self.preview_revision = self.preview_revision.wrapping_add(1);
        self.preview_error = None;
        self.preview_loading = true;
        let http = self.http.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = fetch_bitmap(&http, &url);
            let _ = tx.send(AppEvent::PreviewLoaded { url, result });
            waker.wake();
        });
    }

    pub(crate) fn close_preview(&mut self) {
        self.export = None;
        self.preview_name = None;
        self.preview_url = None;
        self.preview_bitmap = None;
        self.preview_scaled = None;
        self.preview_revision = self.preview_revision.wrapping_add(1);
        self.preview_loading = false;
        self.preview_error = None;
        self.preview_mockup = false;
    }

    pub(crate) fn navigate_preview(&mut self, delta: i32, waker: Waker) {
        let Some(index) = self.current_image_index() else {
            return;
        };
        let target = index as i32 + delta;
        if target < 0 || target >= self.images.len() as i32 {
            return;
        }
        let name = self.images[target as usize].name.clone();
        self.preview_name = Some(name);
        self.preview_mockup = false;
        self.remember_current_history();
        self.request_preview(waker.clone());
        self.request_current_detail(waker);
    }

    pub(crate) fn request_current_detail(&mut self, waker: Waker) {
        let Some(id) = self.current_image().map(|image| image.id.clone()) else {
            return;
        };
        if id.is_empty()
            || self.details.contains_key(&id)
            || !self.detail_pending.insert(id.clone())
        {
            return;
        }
        if self.detail_errors.contains_key(&id) || self.detail_pending.len() > 1 {
            self.detail_pending.remove(&id);
            return;
        }
        let http = self.http.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = network::fetch_detail(&http, &id).map(Box::new);
            let event_id = id.clone();
            let _ = tx.send(AppEvent::DetailLoaded {
                id: event_id,
                result,
            });
            waker.wake();
        });
    }

    pub(crate) fn thumbnail_view(&mut self, url: &str) -> ThumbView {
        if url.is_empty() {
            return ThumbView::Failed;
        }
        let tick = self.render_tick;
        match self.thumbs.get_mut(url) {
            Some(entry) => {
                entry.last_used = tick;
                match entry.state {
                    ImageState::Ready => ThumbView::Ready,
                    ImageState::Failed => ThumbView::Failed,
                    ImageState::Loading => ThumbView::Loading,
                }
            }
            None => ThumbView::Loading,
        }
    }

    pub(crate) fn request_thumbnail(&mut self, url: &str) {
        if url.is_empty()
            || self.thumbs.contains_key(url)
            || self.thumb_queue.iter().any(|queued| queued == url)
        {
            return;
        }
        self.thumb_queue.push_back(url.to_string());
    }

    pub(crate) fn pump_thumbnail_queue(&mut self, waker: Waker) {
        while self.thumb_inflight < MAX_THUMB_INFLIGHT {
            let Some(url) = self.thumb_queue.pop_front() else {
                break;
            };
            if self.thumbs.contains_key(&url) {
                continue;
            }
            let last_used = self.render_tick;
            self.thumb_seq = self.thumb_seq.wrapping_add(1);
            let request_id = self.thumb_seq;
            self.thumbs.insert(
                url.clone(),
                ThumbEntry {
                    bitmap: None,
                    state: ImageState::Loading,
                    last_used,
                    revision: 0,
                    request_id,
                },
            );
            self.thumb_inflight += 1;
            let http = self.http.clone();
            let tx = self.tx.clone();
            let key = url;
            let waker = waker.clone();
            thread::spawn(move || {
                let result = fetch_bitmap(&http, &key);
                let _ = tx.send(AppEvent::ThumbnailLoaded {
                    url: key,
                    request_id,
                    result,
                });
                waker.wake();
            });
        }
    }

    pub(crate) fn thumbnail_revision(&self, url: &str) -> u64 {
        let epoch = self.listing_epoch.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        match self.thumbs.get(url) {
            Some(entry) => epoch
                .wrapping_add(entry.request_id.wrapping_mul(1_000_003))
                .wrapping_add(entry.revision),
            None => epoch,
        }
    }

    pub(crate) fn prune_thumbnails(&mut self) {
        if self.thumbs.len() > 80 {
            let mut stale: Vec<(String, u64)> = self
                .thumbs
                .iter()
                .filter(|(_, entry)| entry.state != ImageState::Loading)
                .map(|(url, entry)| (url.clone(), entry.last_used))
                .collect();
            stale.sort_by_key(|(_, used)| *used);
            for (url, _) in stale {
                if self.thumbs.len() <= 64 {
                    break;
                }
                self.thumbs.remove(&url);
            }
        }
        let tick = self.render_tick;
        self.thumb_scaled
            .retain(|_, entry| entry.last_used.saturating_add(8) >= tick);
        if self.thumb_scaled.len() > 400 {
            let mut stale: Vec<((String, u32, u32), u64)> = self
                .thumb_scaled
                .iter()
                .map(|(key, entry)| (key.clone(), entry.last_used))
                .collect();
            stale.sort_by_key(|(_, used)| *used);
            for (key, _) in stale {
                if self.thumb_scaled.len() <= 320 {
                    break;
                }
                self.thumb_scaled.remove(&key);
            }
        }
    }

    pub(crate) fn toggle_selection(&mut self, name: &str) {
        if !self.selected.remove(name) {
            self.selected.insert(name.to_string());
        }
    }

    pub(crate) fn output_file_name(&self, image: &Wallpaper) -> String {
        let original = sanitize_file_name(&image.name);
        match self.config.naming_rule {
            NamingRule::Original => original,
            NamingRule::Timestamp => {
                let extension = Path::new(&original)
                    .extension()
                    .and_then(|value| value.to_str())
                    .filter(|value| !value.is_empty())
                    .map(str::to_ascii_lowercase)
                    .unwrap_or_else(|| extension_for_type(&image.file_type));
                let timestamp = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis();
                let sequence = TIMESTAMP_FILE_SEQUENCE.fetch_add(1, Ordering::Relaxed) + 1;
                format!("{timestamp}-{sequence}.{extension}")
            }
            NamingRule::Custom => {
                let prefix = self.config.custom_prefix.trim();
                if prefix.is_empty() {
                    original
                } else {
                    format!("{}{}", sanitize_prefix(prefix), original)
                }
            }
        }
    }

    pub(crate) fn queue_download(
        &mut self,
        image: &Wallpaper,
        batch: Option<u64>,
        waker: Waker,
    ) -> bool {
        if !self.downloading.insert(image.name.clone()) {
            return false;
        }
        let file_name = self.output_file_name(image);
        let destination = PathBuf::from(&self.config.download_path).join(file_name);
        if self.config.auto_deduplicate && destination.exists() {
            self.downloading.remove(&image.name);
            self.main_toasts
                .push((format!("文件已存在，已跳过：{}", image.name), Tone::Warning));
            return false;
        }
        let client = self.http.client();
        let url = image.full_url.clone();
        let tx = self.tx.clone();
        let key = image.name.clone();
        thread::spawn(move || {
            let result = network::download_to(&client, &url, &destination);
            let _ = tx.send(AppEvent::DownloadDone {
                file_name: key,
                result,
                batch,
            });
            waker.wake();
        });
        true
    }

    pub(crate) fn download_selected(&mut self, waker: Waker) {
        if self.batch.is_some() {
            return;
        }
        let candidates: Vec<Wallpaper> = self
            .images
            .iter()
            .filter(|image| self.selected.contains(&image.name))
            .filter(|image| !self.downloading.contains(&image.name))
            .cloned()
            .collect();
        let root = PathBuf::from(&self.config.download_path);
        let mut pending = Vec::new();
        let mut skipped = 0usize;
        for image in candidates {
            let file_name = self.output_file_name(&image);
            if self.config.auto_deduplicate && root.join(&file_name).exists() {
                skipped += 1;
                continue;
            }
            pending.push((image, file_name));
        }
        if pending.is_empty() {
            self.selected.clear();
            if skipped > 0 {
                self.main_toasts
                    .push((format!("已跳过 {skipped} 个已存在的文件"), Tone::Warning));
            }
            return;
        }
        if skipped > 0 {
            self.main_toasts
                .push((format!("已跳过 {skipped} 个已存在的文件"), Tone::Warning));
        }
        self.batch_seq = self.batch_seq.wrapping_add(1);
        let id = self.batch_seq;
        self.batch = Some(BatchState {
            id,
            total: pending.len(),
            success: 0,
            failed: 0,
            cancelled: false,
        });
        for (image, _) in &pending {
            self.downloading.insert(image.name.clone());
        }
        self.selected.clear();
        let concurrency = self.config.concurrent_downloads.clamp(1, 10) as usize;
        let worker_count = concurrency.min(pending.len());
        let queue = Arc::new(Mutex::new(VecDeque::from(pending)));
        self.batch_queue = Some(Arc::clone(&queue));
        let client = self.http.client();
        let tx = self.tx.clone();
        for _ in 0..worker_count {
            let queue = Arc::clone(&queue);
            let root = root.clone();
            let client = client.clone();
            let tx = tx.clone();
            let worker_waker = waker.clone();
            thread::spawn(move || loop {
                let next = queue
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .pop_front();
                let Some((image, file_name)) = next else {
                    break;
                };
                let destination = root.join(file_name);
                let result = network::download_to(&client, &image.full_url, &destination);
                let _ = tx.send(AppEvent::DownloadDone {
                    file_name: image.name,
                    result,
                    batch: Some(id),
                });
                worker_waker.wake();
            });
        }
    }

    pub(crate) fn cancel_batch(&mut self, ui: &mut Ui<'_>) {
        let Some(batch) = self.batch.as_ref() else {
            return;
        };
        if batch.cancelled {
            return;
        }
        let removed = self
            .batch_queue
            .as_ref()
            .map(|queue| {
                queue
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .drain(..)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if removed.is_empty() {
            ui.toast("没有可取消的排队任务，当前任务正在下载").warning();
            return;
        }
        for (image, _) in &removed {
            self.downloading.remove(&image.name);
        }
        if let Some(batch) = self.batch.as_mut() {
            batch.cancelled = true;
            batch.total = batch.total.saturating_sub(removed.len());
        }
        let finished = self
            .batch
            .as_ref()
            .is_none_or(|batch| batch.success + batch.failed >= batch.total);
        if finished {
            self.batch = None;
            self.batch_queue = None;
            ui.toast("已取消批量下载").warning();
        } else {
            ui.toast("正在取消剩余任务，等待已开始的任务结束").warning();
        }
    }

    pub(crate) fn set_as_wallpaper(&mut self, image: &Wallpaper, waker: Waker) {
        if !self.setting_wallpaper.insert(image.name.clone()) {
            return;
        }
        let file_name = self.output_file_name(image);
        let destination = PathBuf::from(&self.config.download_path).join(file_name);
        let client = self.http.client();
        let url = image.full_url.clone();
        let tx = self.tx.clone();
        let key = image.name.clone();
        thread::spawn(move || {
            let result = (|| -> Result<(), String> {
                if !destination.exists() {
                    network::download_to(&client, &url, &destination)?;
                }
                apply_wallpaper(&destination)
            })();
            let _ = tx.send(AppEvent::WallpaperDone {
                file_name: key,
                result,
            });
            waker.wake();
        });
    }

    pub(crate) fn start_proxy_test(&mut self, ui: &mut Ui<'_>) {
        if self.testing_proxy {
            return;
        }
        let proxy = self.draft.proxy.trim().to_string();
        if proxy.is_empty() {
            ui.toast("请先输入代理服务器地址").warning();
            return;
        }
        self.testing_proxy = true;
        self.proxy_latency = None;
        self.proxy_test_error = None;
        let tx = self.tx.clone();
        let waker = ui.waker();
        thread::spawn(move || {
            let result = network::test_proxy(&proxy);
            let _ = tx.send(AppEvent::ProxyTested(result));
            waker.wake();
        });
    }

    pub fn open_settings(&mut self, ui: &mut Ui<'_>) {
        let window = settings_window();
        if !ui.is_window_open(window) {
            self.draft = SettingsDraft::from_config(&self.config, self.theme_mode);
            self.settings_tab = SettingsTab::Basic;
            self.settings_error = None;
            self.proxy_latency = None;
            self.proxy_test_error = None;
            self.settings_snapshot = Some((self.draft.clone(), self.theme_mode));
            ui.set_appearance(crate::theme::appearance(self.theme_mode));
        }
        ui.open_window(window, settings_options());
    }

    pub(crate) fn cancel_settings(&mut self, ui: &mut Ui<'_>) {
        self.revert_settings();
        ui.set_appearance(crate::theme::appearance(self.theme_mode));
    }

    fn revert_settings(&mut self) {
        if let Some((draft, theme)) = self.settings_snapshot.take() {
            self.draft = draft;
            self.theme_mode = theme;
        } else {
            self.draft = SettingsDraft::from_config(&self.config, self.theme_mode);
        }
    }

    pub(crate) fn save_settings(&mut self, ui: &mut Ui<'_>) -> bool {
        let path = self.draft.download_path.trim().to_string();
        if path.is_empty() {
            self.settings_error = Some("请先输入或选择下载保存路径".to_string());
            self.settings_tab = SettingsTab::Basic;
            return false;
        }
        let proxy = if self.draft.enable_proxy {
            let value = self.draft.proxy.trim().to_string();
            if value.is_empty() {
                self.settings_error = Some("请输入代理服务器地址".to_string());
                self.settings_tab = SettingsTab::Network;
                return false;
            }
            if let Err(error) = network::validate_proxy(&value) {
                self.settings_error = Some(error);
                self.settings_tab = SettingsTab::Network;
                return false;
            }
            Some(value)
        } else {
            None
        };

        let next = Config {
            download_path: path,
            proxy: proxy.clone(),
            theme: self.draft.theme,
            thumbnail_size: self.draft.thumbnail_size,
            sidebar_width: self.draft.sidebar_width,
            show_resolution: self.draft.show_resolution,
            show_size: self.draft.show_size,
            show_views: self.draft.show_views,
            naming_rule: self.draft.naming_rule,
            custom_prefix: self.draft.custom_prefix.clone(),
            open_folder_after_download: self.draft.open_folder_after_download,
            concurrent_downloads: self.draft.concurrent_downloads,
            auto_deduplicate: self.draft.auto_deduplicate,
            download_notification: self.draft.download_notification,
        }
        .normalized();
        if let Err(error) = self.http.set_proxy(proxy.as_deref()) {
            self.settings_error = Some(format!("代理配置失败：{error}"));
            return false;
        }
        if let Err(error) = config::save(&next) {
            let _ = self.http.set_proxy(self.config.proxy.as_deref());
            self.settings_error = Some(format!("设置保存失败：{error}"));
            return false;
        }
        self.config = next;
        self.theme_mode = self.draft.theme;
        self.settings_snapshot = None;
        ui.set_appearance(crate::theme::appearance(self.theme_mode));
        self.settings_error = None;
        self.main_toasts
            .push(("设置已保存".to_string(), Tone::Success));
        ui.waker().wake();
        true
    }

    pub(crate) fn reset_settings_draft(&mut self) {
        self.draft = SettingsDraft::defaults(ThemeMode::Dark);
        self.settings_error = None;
        self.proxy_latency = None;
        self.proxy_test_error = None;
    }
}

impl App for WallhavenApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.render(ui);
    }

    fn close_requested(&mut self, window: Window) -> bool {
        if window == settings_window() {
            self.revert_settings();
            self.pending_appearance = Some(crate::theme::appearance(self.theme_mode));
        }
        true
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        if !app.windows().contains(&Window::MAIN) {
            app.quit();
        }
    }

    fn paint(&mut self, tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        if tag == PREVIEW_TAG {
            let Some(source) = self.preview_bitmap.clone() else {
                return;
            };
            let (source_w, source_h) = source.size();
            if source_w == 0 || source_h == 0 || rect.w <= 0.0 || rect.h <= 0.0 {
                return;
            }
            let (w, h) = (source_w as f32, source_h as f32);
            let contain = (rect.w / w).min(rect.h / h);
            let (dest, area) = match self.fit {
                FitMode::Contain | FitMode::ScaleDown => {
                    let scale = if self.fit == FitMode::ScaleDown {
                        contain.min(1.0)
                    } else {
                        contain
                    };
                    let (dest_w, dest_h) = (w * scale, h * scale);
                    (
                        Rect::new(
                            rect.x + (rect.w - dest_w) / 2.0,
                            rect.y + (rect.h - dest_h) / 2.0,
                            dest_w,
                            dest_h,
                        ),
                        (0, 0, source_w, source_h),
                    )
                }
                FitMode::Cover => (rect, cover_crop(source_w, source_h, rect.w, rect.h)),
                FitMode::Fill => (rect, (0, 0, source_w, source_h)),
            };
            let scale = frame.scale().max(0.1);
            let dest_px = (
                ((dest.w * scale).round() as u32).max(1),
                ((dest.h * scale).round() as u32).max(1),
            );
            let cached = self.preview_scaled.as_ref().is_some_and(|scaled| {
                scaled.revision == self.preview_revision
                    && scaled.fit == self.fit
                    && (scaled.width, scaled.height) == dest_px
            });
            if !cached {
                let Some(bitmap) = scaled_bitmap(&source, area, dest_px) else {
                    return;
                };
                self.preview_scaled = Some(PreviewScaled {
                    revision: self.preview_revision,
                    fit: self.fit,
                    width: dest_px.0,
                    height: dest_px.1,
                    bitmap,
                });
            }
            if let Some(scaled) = self.preview_scaled.as_ref() {
                frame.pixels_scaled(
                    dest,
                    scaled.width,
                    scaled.height,
                    scaled.bitmap.rgba(),
                    rect,
                );
            }
            return;
        }
        if tag < THUMB_TAG_BASE {
            return;
        }
        let index = (tag - THUMB_TAG_BASE) as usize;
        let Some(url) = self.images.get(index).map(|image| image.url.clone()) else {
            return;
        };
        let Some(source) = self.thumbs.get(&url).and_then(|entry| entry.bitmap.clone()) else {
            return;
        };
        let (source_w, source_h) = source.size();
        if source_w == 0 || source_h == 0 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let scale = frame.scale().max(0.1);
        let size = (
            ((rect.w * scale).round() as u32).max(1),
            ((rect.h * scale).round() as u32).max(1),
        );
        let key = (url, size.0, size.1);
        let tick = self.render_tick;
        if let Some(scaled) = self.thumb_scaled.get_mut(&key) {
            scaled.last_used = tick;
        } else {
            let area = cover_crop(source_w, source_h, rect.w, rect.h);
            let Some(bitmap) = scaled_bitmap(&source, area, size) else {
                return;
            };
            self.thumb_scaled.insert(
                key.clone(),
                ScaledThumb {
                    bitmap,
                    last_used: tick,
                },
            );
        }
        if let Some(scaled) = self.thumb_scaled.get(&key) {
            frame.pixels_scaled(
                rect,
                scaled.bitmap.size().0,
                scaled.bitmap.size().1,
                scaled.bitmap.rgba(),
                rect,
            );
        }
    }
}

fn fetch_bitmap(http: &Http, url: &str) -> Result<Bitmap, String> {
    let bytes = network::fetch_image(http, url)?;
    decode_image(&bytes)
}

fn decode_image(bytes: &[u8]) -> Result<Bitmap, String> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Bitmap::from_png(bytes).map_err(|error| error.to_string());
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Bitmap::from_webp(bytes).map_err(|error| error.to_string());
    }
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        return Bitmap::from_jpeg(bytes).map_err(|error| error.to_string());
    }
    Bitmap::from_png(bytes).map_err(|error| format!("无法识别的图片格式: {error}"))
}

fn cover_crop(width: u32, height: u32, target_w: f32, target_h: f32) -> (u32, u32, u32, u32) {
    let target_aspect = (target_w / target_h).max(f32::EPSILON);
    let source_aspect = width as f32 / height as f32;
    if source_aspect > target_aspect {
        let crop_w = ((height as f32 * target_aspect).round() as u32).clamp(1, width);
        ((width - crop_w) / 2, 0, crop_w, height)
    } else {
        let crop_h = ((width as f32 / target_aspect).round() as u32).clamp(1, height);
        (0, (height - crop_h) / 2, width, crop_h)
    }
}

fn scaled_bitmap(source: &Bitmap, area: (u32, u32, u32, u32), size: (u32, u32)) -> Option<Bitmap> {
    let (source_w, _) = source.size();
    let rgba = cpui_render::scale_rgba(source.rgba(), source_w, area, size);
    Bitmap::from_rgba(size.0, size.1, rgba)
}

fn sanitize_file_name(name: &str) -> String {
    let file = name
        .rsplit(['/', '\\'])
        .next()
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != "." && *value != "..")
        .unwrap_or("wallpaper");
    file.to_string()
}

fn sanitize_prefix(prefix: &str) -> String {
    prefix
        .trim()
        .chars()
        .map(|character| {
            if character.is_control()
                || matches!(
                    character,
                    '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*'
                )
            {
                '_'
            } else {
                character
            }
        })
        .collect()
}

fn parse_export_dimensions(width: &str, height: &str) -> Result<(u32, u32), String> {
    let width = width
        .trim()
        .parse::<u32>()
        .map_err(|_| "导出宽度必须是正整数".to_string())?;
    let height = height
        .trim()
        .parse::<u32>()
        .map_err(|_| "导出高度必须是正整数".to_string())?;
    if !(16..=8192).contains(&width) || !(16..=8192).contains(&height) {
        return Err("导出尺寸需在 16–8192 像素之间".to_string());
    }
    if u64::from(width) * u64::from(height) > 40_000_000 {
        return Err("导出尺寸过大，请降低分辨率后重试".to_string());
    }
    Ok((width, height))
}

fn export_file_name(image: &Wallpaper, width: u32, height: u32) -> String {
    let original = sanitize_file_name(&image.name);
    let stem = Path::new(&original)
        .file_stem()
        .and_then(|value| value.to_str())
        .filter(|value| !value.is_empty())
        .unwrap_or("wallpaper");
    format!("{stem}-{width}x{height}.png")
}

fn write_export_png(
    source: &Bitmap,
    width: u32,
    height: u32,
    mode: ExportMode,
    destination: &Path,
) -> Result<PathBuf, String> {
    let (source_width, source_height) = source.size();
    if source_width == 0 || source_height == 0 {
        return Err("原图尺寸无效，无法导出".to_string());
    }
    let rgba = render_export_rgba(
        source.rgba(),
        source_width,
        source_height,
        width,
        height,
        mode,
    )?;
    let png = cpui_render::png::encode(width, height, &rgba);
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("创建导出目录失败: {error}"))?;
    }
    let file_name = destination
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| "导出文件名无效".to_string())?;
    let temp = destination.with_file_name(format!(".{file_name}.part"));
    std::fs::write(&temp, png).map_err(|error| format!("写入导出文件失败: {error}"))?;
    match std::fs::rename(&temp, destination) {
        Ok(()) => Ok(destination.to_path_buf()),
        Err(_) if destination.exists() => {
            std::fs::remove_file(destination)
                .map_err(|error| format!("替换已有导出文件失败: {error}"))?;
            std::fs::rename(&temp, destination).map_err(|error| {
                let _ = std::fs::remove_file(&temp);
                format!("保存导出文件失败: {error}")
            })?;
            Ok(destination.to_path_buf())
        }
        Err(error) => {
            let _ = std::fs::remove_file(&temp);
            Err(format!("保存导出文件失败: {error}"))
        }
    }
}

fn render_export_rgba(
    rgba: &[u8],
    source_width: u32,
    source_height: u32,
    target_width: u32,
    target_height: u32,
    mode: ExportMode,
) -> Result<Vec<u8>, String> {
    let expected = source_width as usize * source_height as usize * 4;
    if rgba.len() != expected {
        return Err("原图像素数据不完整，无法导出".to_string());
    }
    match mode {
        ExportMode::Crop => {
            let area = cover_crop(
                source_width,
                source_height,
                target_width as f32,
                target_height as f32,
            );
            Ok(cpui_render::scale_rgba(
                rgba,
                source_width,
                area,
                (target_width, target_height),
            ))
        }
        ExportMode::Fit => Ok(render_fit_rgba(
            rgba,
            source_width,
            source_height,
            target_width,
            target_height,
        )),
    }
}

fn render_fit_rgba(
    rgba: &[u8],
    source_width: u32,
    source_height: u32,
    target_width: u32,
    target_height: u32,
) -> Vec<u8> {
    let scale = (target_width as f64 / source_width as f64)
        .min(target_height as f64 / source_height as f64);
    let draw_width = ((source_width as f64 * scale).round() as u32).clamp(1, target_width);
    let draw_height = ((source_height as f64 * scale).round() as u32).clamp(1, target_height);
    let scaled = cpui_render::scale_rgba(
        rgba,
        source_width,
        (0, 0, source_width, source_height),
        (draw_width, draw_height),
    );
    let mut canvas = vec![0_u8; target_width as usize * target_height as usize * 4];
    for pixel in canvas.as_chunks_mut::<4>().0 {
        pixel[3] = 255;
    }
    let offset_x = (target_width - draw_width) / 2;
    let offset_y = (target_height - draw_height) / 2;
    for row in 0..draw_height {
        let source_start = row as usize * draw_width as usize * 4;
        let destination_start =
            ((offset_y + row) as usize * target_width as usize + offset_x as usize) * 4;
        let length = draw_width as usize * 4;
        canvas[destination_start..destination_start + length]
            .copy_from_slice(&scaled[source_start..source_start + length]);
    }
    canvas
}

fn extension_for_type(file_type: &str) -> String {
    match file_type {
        "image/png" => "png".to_string(),
        "image/webp" => "webp".to_string(),
        _ => "jpg".to_string(),
    }
}

fn normalize_dimensions(input: &str, label: &str, example: &str) -> Result<String, String> {
    let mut normalized = Vec::new();
    for value in input
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let value = value.to_ascii_lowercase().replace(' ', "");
        let Some((width, height)) = value.split_once('x') else {
            return Err(format!("{label}格式错误，{example}"));
        };
        let Ok(width) = width.parse::<u32>() else {
            return Err(format!("{label}格式错误，{example}"));
        };
        let Ok(height) = height.parse::<u32>() else {
            return Err(format!("{label}格式错误，{example}"));
        };
        if width == 0 || height == 0 {
            return Err(format!("{label}必须大于 0，{example}"));
        }
        normalized.push(format!("{width}x{height}"));
    }
    Ok(normalized.join(","))
}

fn normalize_colors(input: &str) -> Result<String, String> {
    let mut normalized = Vec::new();
    for value in input
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let value = value.trim_start_matches('#').to_ascii_lowercase();
        if value.len() != 6 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("颜色格式错误，请输入 6 位十六进制，例如 336699".to_string());
        }
        normalized.push(value);
    }
    Ok(normalized.join(","))
}

fn merge_page(images: &mut Vec<Wallpaper>, incoming: Vec<Wallpaper>) -> bool {
    let page_ended = incoming.is_empty();
    let mut seen: HashSet<String> = images.iter().map(|item| item.name.clone()).collect();
    images.extend(
        incoming
            .into_iter()
            .filter(|item| seen.insert(item.name.clone())),
    );
    page_ended
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
fn apply_wallpaper(path: &std::path::Path) -> Result<(), String> {
    let path = path
        .to_str()
        .ok_or_else(|| "无效的壁纸文件路径".to_string())?;
    wallpaper::set_from_path(path).map_err(|error| format!("设置壁纸失败: {error:?}"))?;
    let _ = wallpaper::set_mode(wallpaper::Mode::Crop);
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn apply_wallpaper(_path: &std::path::Path) -> Result<(), String> {
    Err("当前平台不支持设置桌面壁纸".to_string())
}

impl WallhavenApp {
    pub(crate) fn handle_shortcuts(&mut self, ui: &mut Ui<'_>) {
        if self.export.is_some() {
            return;
        }
        let mut changed = false;
        if self.preview_name.is_some() {
            if ui.key_pressed(Key::Escape) || ui.key_pressed(Key::Space) {
                self.close_preview();
                changed = true;
            } else if ui.key_pressed(Key::Left) {
                let before = self.preview_name.clone();
                self.navigate_preview(-1, ui.waker());
                changed = self.preview_name != before;
            } else if ui.key_pressed(Key::Right) {
                let before = self.preview_name.clone();
                self.navigate_preview(1, ui.waker());
                changed = self.preview_name != before;
            }
        } else if ui.key_pressed(Key::Space) && !ui.is_window_open(settings_window()) {
            if let Some(first) = self.images.first() {
                let name = first.name.clone();
                self.open_preview(name, ui.waker());
                changed = true;
            }
        }
        if changed {
            ui.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wallpaper(name: &str) -> Wallpaper {
        Wallpaper {
            name: name.into(),
            ..Default::default()
        }
    }

    #[test]
    fn merges_pages_without_duplicates_or_early_termination() {
        let mut images = vec![wallpaper("one.jpg")];
        let ended = merge_page(
            &mut images,
            vec![
                wallpaper("one.jpg"),
                wallpaper("two.jpg"),
                wallpaper("two.jpg"),
            ],
        );
        assert!(!ended);
        assert_eq!(
            images
                .iter()
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>(),
            ["one.jpg", "two.jpg"]
        );
        assert!(!merge_page(&mut images, vec![wallpaper("one.jpg")]));
        assert!(merge_page(&mut images, Vec::new()));
    }

    #[test]
    fn sanitizes_download_file_names() {
        assert_eq!(sanitize_file_name("../evil.jpg"), "evil.jpg");
        assert_eq!(sanitize_file_name(".."), "wallpaper");
        assert_eq!(sanitize_file_name("   "), "wallpaper");
        assert_eq!(sanitize_file_name("folder\\photo.png"), "photo.png");
    }

    #[test]
    fn normalizes_and_validates_advanced_filters() {
        assert_eq!(
            normalize_dimensions(" 2560 X 1440 , 3840x2160 ", "分辨率", "").unwrap(),
            "2560x1440,3840x2160"
        );
        assert!(normalize_dimensions("big", "分辨率", "").is_err());
        assert!(normalize_dimensions("0x1440", "分辨率", "").is_err());
        assert_eq!(
            normalize_colors("#ABCDEF, 123456").unwrap(),
            "abcdef,123456"
        );
        assert!(normalize_colors("#12345").is_err());
        assert!(normalize_colors("zzzzzz").is_err());
    }

    #[test]
    fn builds_query_from_ui_filters() {
        let mut app = WallhavenApp::new(config::default_config());
        app.search = "cyberpunk +city".into();
        app.applied_search = app.search.clone();
        app.filters.general = true;
        app.filters.anime = false;
        app.filters.people = true;
        app.filters.sfw = true;
        app.filters.sketchy = false;
        app.filters.sorting = SortMode::Views;
        app.filters.atleast = "2560x1440".into();
        app.filters.ratios = "16x9".into();
        app.filters.colors = "336699".into();
        let query = app.build_query(3);
        assert_eq!(query.q, "cyberpunk +city");
        assert_eq!(query.categories, 101);
        assert_eq!(query.purity, 100);
        assert_eq!(query.sorting, "views");
        assert_eq!(query.order, "desc");
        assert_eq!(query.atleast, "2560x1440");
        assert_eq!(query.ratios, "16x9");
        assert_eq!(query.colors, "336699");
        assert_eq!(query.page, 3);
        app.filters.sort_descending = false;
        assert_eq!(app.build_query(3).order, "asc");
    }

    #[test]
    fn applies_download_naming_rules() {
        let mut config = config::default_config();
        let image = Wallpaper {
            name: "wallhaven-abcdef.png".into(),
            file_type: "image/png".into(),
            ..Default::default()
        };
        let mut app = WallhavenApp::new(config.clone());
        assert_eq!(app.output_file_name(&image), "wallhaven-abcdef.png");

        config.naming_rule = NamingRule::Custom;
        config.custom_prefix = "desktop/".into();
        app.config = config.clone();
        assert_eq!(app.output_file_name(&image), "desktop_wallhaven-abcdef.png");

        config.naming_rule = NamingRule::Timestamp;
        app.config = config;
        let timestamp_name = app.output_file_name(&image);
        assert!(timestamp_name.ends_with(".png"));
        assert!(timestamp_name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '.')));
    }

    #[test]
    fn switches_between_local_favorites_and_history() {
        let mut app = WallhavenApp::new(config::default_config());
        app.library = Library::default();
        let favorite = Wallpaper {
            id: "fav001".into(),
            name: "wallhaven-fav001.jpg".into(),
            ..Default::default()
        };
        let visited = Wallpaper {
            id: "his001".into(),
            name: "wallhaven-his001.jpg".into(),
            ..Default::default()
        };
        app.library.favorites.push(favorite);
        app.library.record_history(&visited);

        app.show_local(LocalView::Favorites);
        assert_eq!(app.local_view, LocalView::Favorites);
        assert_eq!(app.images[0].id, "fav001");
        assert!(app.ended);
        assert!(!app.page_loading);

        app.show_local(LocalView::History);
        assert_eq!(app.images[0].id, "his001");
        assert_eq!(app.total_results, 1);
    }

    #[test]
    fn round_trips_saved_search_filter_draft() {
        let filters = FilterDraft {
            anime: false,
            sketchy: false,
            sorting: SortMode::Favorites,
            sort_descending: false,
            top_range: TopRange::Week,
            atleast: "3840x2160".into(),
            colors: "336699".into(),
            ..Default::default()
        };
        let saved = filters.to_saved("暗色 4K".into(), "cyberpunk".into(), ListingKind::Top);
        assert_eq!(saved.listing, ListingKind::Top);
        assert_eq!(FilterDraft::from_saved(&saved), filters);
    }

    #[test]
    fn validates_export_dimensions_and_builds_output_name() {
        assert_eq!(
            parse_export_dimensions(" 1920 ", "1080").unwrap(),
            (1920, 1080)
        );
        assert!(parse_export_dimensions("0", "1080").is_err());
        assert!(parse_export_dimensions("99999", "1080").is_err());
        assert!(parse_export_dimensions("8000", "8000").is_err());
        let image = Wallpaper {
            name: "wallhaven-abc123.jpg".into(),
            ..Default::default()
        };
        assert_eq!(
            export_file_name(&image, 2560, 1440),
            "wallhaven-abc123-2560x1440.png"
        );
    }

    #[test]
    fn exports_fit_and_crop_png() {
        let source =
            Bitmap::from_rgba(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).expect("sample bitmap");
        let fitted =
            render_export_rgba(source.rgba(), 2, 1, 4, 4, ExportMode::Fit).expect("fit export");
        assert_eq!(fitted.len(), 4 * 4 * 4);
        assert_eq!(&fitted[0..4], &[0, 0, 0, 255]);
        assert!(fitted[16..48]
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[0] > 200 || pixel[2] > 200));
        assert!(fitted[48..64]
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| *pixel == [0, 0, 0, 255]));

        let cropped =
            render_export_rgba(source.rgba(), 2, 1, 2, 2, ExportMode::Crop).expect("crop export");
        assert_eq!(cropped.len(), 2 * 2 * 4);

        let path =
            std::env::temp_dir().join(format!("wallhaven-export-test-{}.png", std::process::id()));
        let _ = std::fs::remove_file(&path);
        write_export_png(&source, 4, 4, ExportMode::Fit, &path).expect("PNG should export");
        let bytes = std::fs::read(&path).expect("exported file should exist");
        let (width, height, _) =
            cpui_render::png::decode(&bytes, 16).expect("exported PNG should decode");
        assert_eq!((width, height), (4, 4));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn cover_crop_stays_inside_the_source() {
        assert_eq!(cover_crop(1920, 1080, 1920.0, 1080.0), (0, 0, 1920, 1080));
        for (w, h, tw, th) in [
            (1920, 1080, 300.0, 232.0),
            (1080, 1920, 300.0, 232.0),
            (1, 1, 100.0, 50.0),
            (100, 1, 1.0, 100.0),
        ] {
            let (x, y, cw, ch) = cover_crop(w, h, tw, th);
            assert!(x + cw <= w);
            assert!(y + ch <= h);
            assert!(cw > 0 && ch > 0);
            let got = cw as f32 / ch as f32;
            let want = tw / th;
            if cw >= 20 && ch >= 20 {
                assert!((got - want).abs() / want < 0.01);
            }
        }
    }
}
