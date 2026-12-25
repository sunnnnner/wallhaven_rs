use cpui::{
    Bitmap, Color, FileDialog, FileDialogOutcome, IconName, Place, Rect, Scrollbar, Sizing, Ui,
    Window,
};

use crate::app::{
    ExportMode, LocalView, ThumbView, WallhavenApp, EXPORT_DIALOG, PREVIEW_TAG, THUMB_TAG_BASE,
};
use wallhaven_core::{
    FitMode, ListingKind, NamingRule, SettingsTab, SortMode, ThemeMode, TopRange, Wallpaper,
    WallpaperDetail,
};

enum Action {
    SwitchListing(ListingKind),
    Refresh,
    Search(String),
    ToggleFilters,
    ApplyFilters,
    ClearFilters,
    SaveSearch,
    LoadSearch(usize),
    DeleteSearch(usize),
    SearchTag(u64),
    SearchUploader(String),
    SearchColor(String),
    ShowLocal(LocalView),
    ToggleFavorite(String),
    ClearHistory,
    CancelDownloads,
    OpenExport,
    CloseExport,
    StartExport,
    OpenSettings,
    OpenGithub,
    OpenPreview(String),
    ToggleSelect(String),
    Download(String),
    SetWallpaper(String),
    DownloadSelected,
    ClearSelection,
    ClosePreview,
    PreviewDelta(i32),
    ToggleMockup,
    SetFit(FitMode),
    CopyLink(String),
    OpenLink(String),
    RetryPage,
    RetryPreview,
    RetryDetail,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NavSelection {
    Listing(ListingKind),
    Favorites,
    History,
}

const GALLERY_PADDING: f32 = 24.0;
const GALLERY_GAP: f32 = 18.0;
const CARD_IMAGE_RATIO: f32 = 1.5;
const CARD_FOOTER_HEIGHT: f32 = 58.0;

impl WallhavenApp {
    pub(crate) fn render(&mut self, ui: &mut Ui<'_>) {
        self.drain_events(ui.waker());
        self.render_tick = self.render_tick.wrapping_add(1);
        if ui.window() == Window::MAIN {
            if let Some(appearance) = self.pending_appearance.take() {
                ui.set_appearance(appearance);
            }
        }
        if ui.window() == crate::app::settings_window() {
            self.render_settings_window(ui);
            return;
        }
        self.ensure_initial_page(ui.waker());
        for (message, tone) in self.main_toasts.drain(..) {
            ui.toast(message).tone(tone);
        }

        let t = ui.theme();
        let mut actions = Vec::new();
        let (window_width, _) = ui.window_size();
        let sidebar_width = sidebar_width(window_width);
        let content_width = (window_width - sidebar_width - 1.0).max(1.0);
        ui.row().fill().bg(t.background).children(|ui| {
            self.navigation_sidebar(ui, sidebar_width, &mut actions);
            ui.vertical_separator();
            ui.column().fill().w_fill().children(|ui| {
                self.content_header(ui, content_width, &mut actions);
                self.query_bar(ui, content_width, &mut actions);
                if (!self.selected.is_empty() || self.batch.is_some())
                    && self.preview_name.is_none()
                {
                    self.selection_bar(ui, &mut actions);
                }
                self.gallery(ui, content_width, &mut actions);
            });
        });

        if self.preview_name.is_some() {
            self.preview_overlay(ui, &mut actions);
        }
        self.handle_shortcuts(ui);
        if self.export.is_some() {
            self.export_dialog(ui, &mut actions);
        }

        let had_actions = !actions.is_empty();
        self.apply_actions(ui, actions);
        if had_actions {
            ui.request_repaint();
        }
    }

    fn render_settings_window(&mut self, ui: &mut Ui<'_>) {
        let t = ui.theme();
        ui.column().fill().bg(t.background).children(|ui| {
            ui.row()
                .w_fill()
                .px(24)
                .py(18)
                .gap(12)
                .items_center()
                .children(|ui| {
                    if let Some(logo) = self.logo.clone() {
                        ui.image(&logo).size(34, 34);
                    }
                    ui.column().gap(1).children(|ui| {
                        ui.text("应用设置").text_size(18).font_semibold();
                        ui.text("下载、网络与界面设置会持久化并立即生效。")
                            .text_sm()
                            .muted();
                    });
                    ui.spacer();
                    if ui
                        .button("关闭")
                        .icon(IconName::Close)
                        .ghost()
                        .small()
                        .icon_only()
                        .tooltip("关闭设置")
                        .clicked()
                    {
                        self.cancel_settings(ui);
                        ui.close_window();
                    }
                });
            ui.separator();
            ui.column()
                .fill()
                .w_fill()
                .px(24)
                .pt(14)
                .pb(20)
                .gap(14)
                .children(|ui| self.settings_body(ui));
        });

        let reset = ui
            .alert_dialog("reset-settings", "恢复默认设置？")
            .description("当前页面中的设置将恢复为默认值。")
            .confirm("确定")
            .cancel("取消")
            .danger()
            .confirmed();
        if reset {
            self.reset_settings_draft();
            ui.set_appearance(crate::theme::appearance(self.draft.theme));
        }
    }

    fn navigation_sidebar(&mut self, ui: &mut Ui<'_>, width: f32, actions: &mut Vec<Action>) {
        let t = ui.theme();
        let logo = self.logo.clone();
        let favorites_count = self.library.favorites.len();
        let history_count = self.library.history.len();
        let current = match self.local_view {
            LocalView::Explore => NavSelection::Listing(self.current_kind),
            LocalView::Favorites => NavSelection::Favorites,
            LocalView::History => NavSelection::History,
        };
        let mut next = current;
        ui.column()
            .w(width)
            .h_fill()
            .bg(t.surface)
            .px(12)
            .py(16)
            .gap(2)
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .gap(10)
                    .items_center()
                    .px(8)
                    .pb(12)
                    .children(|ui| {
                        if let Some(logo) = logo {
                            ui.image(&logo).size(34, 34);
                        }
                        ui.column().gap(0).children(|ui| {
                            ui.text(crate::BRAND_NAME).font_semibold();
                            ui.text("壁纸图库").text_sm().muted();
                        });
                    });

                ui.sidebar_label("发现");
                for kind in ListingKind::ALL {
                    ui.sidebar_item(&mut next, NavSelection::Listing(kind), kind.label())
                        .icon(listing_icon(kind));
                }

                ui.sidebar_label("我的图库");
                ui.sidebar_item(&mut next, NavSelection::Favorites, "本地收藏")
                    .icon(IconName::Star)
                    .badge(favorites_count);
                ui.sidebar_item(&mut next, NavSelection::History, "浏览历史")
                    .icon(IconName::History)
                    .badge(history_count);

                ui.spacer();
                ui.column()
                    .w_fill()
                    .p(10)
                    .gap(6)
                    .rounded(t.radius)
                    .bg(t.muted)
                    .children(|ui| {
                        ui.text("快捷操作").text_sm().font_medium().muted();
                        shortcut_hint(ui, "打开首张", "Space");
                        shortcut_hint(ui, "切换预览", "← →");
                    });
                ui.row().w_fill().items_center().px(8).pt(6).children(|ui| {
                    ui.text(crate::APP_NAME).text_sm().muted();
                    ui.spacer();
                    ui.text(env!("CARGO_PKG_VERSION")).text_sm().muted();
                });
            });

        if next != current {
            actions.push(match next {
                NavSelection::Listing(kind) => Action::SwitchListing(kind),
                NavSelection::Favorites => Action::ShowLocal(LocalView::Favorites),
                NavSelection::History => Action::ShowLocal(LocalView::History),
            });
        }
    }

    fn content_header(&mut self, ui: &mut Ui<'_>, content_width: f32, actions: &mut Vec<Action>) {
        let t = ui.theme();
        let compact = content_width < 640.0;
        let (title, subtitle) = self.page_copy();
        let count_label = self.page_count_label();
        ui.row()
            .w_fill()
            .px(GALLERY_PADDING)
            .pt(20)
            .pb(14)
            .gap(12)
            .items_center()
            .children(|ui| {
                ui.column().gap(2).children(|ui| {
                    ui.row().gap(10).items_center().children(|ui| {
                        ui.text(title)
                            .text_size(if compact { 18.0 } else { 22.0 })
                            .font_semibold();
                        ui.badge(count_label);
                        if self.page_loading {
                            ui.spinner().size(14);
                            ui.text("加载中").text_sm().muted();
                        } else if self.local_view == LocalView::Explore
                            && self.ended
                            && !self.images.is_empty()
                        {
                            ui.text("已全部加载").text_sm().muted();
                        }
                    });
                    ui.text(subtitle).text_sm().muted();
                });
                ui.spacer();
                if self.local_view == LocalView::History && !self.images.is_empty() {
                    let clear = ui
                        .button("清空历史")
                        .icon(IconName::Trash)
                        .outline()
                        .small()
                        .when(compact, |button| button.icon_only().tooltip("清空浏览历史"));
                    if clear.clicked() {
                        actions.push(Action::ClearHistory);
                    }
                }
                ui.row()
                    .gap(2)
                    .p(3)
                    .rounded_full()
                    .bg(t.surface)
                    .border(1, t.border)
                    .children(|ui| {
                        if ui
                            .button("刷新")
                            .icon(IconName::Refresh)
                            .ghost()
                            .small()
                            .icon_only()
                            .tooltip("刷新当前列表")
                            .clicked()
                        {
                            actions.push(Action::Refresh);
                        }
                        if ui
                            .button("设置")
                            .icon(IconName::Settings)
                            .ghost()
                            .small()
                            .icon_only()
                            .tooltip("应用设置")
                            .clicked()
                        {
                            actions.push(Action::OpenSettings);
                        }
                        if ui
                            .button("GitHub")
                            .icon(IconName::Globe)
                            .ghost()
                            .small()
                            .icon_only()
                            .tooltip("打开 GitHub 仓库")
                            .clicked()
                        {
                            actions.push(Action::OpenGithub);
                        }
                    });
            });
    }

    fn page_copy(&self) -> (&'static str, &'static str) {
        match self.local_view {
            LocalView::Explore => match self.current_kind {
                ListingKind::Latest => ("发现壁纸", "从 Wallhaven 社区发现值得收藏的桌面壁纸"),
                ListingKind::Top => ("排行榜", "按时间范围探索最受喜爱的作品"),
                ListingKind::Hot => ("热门趋势", "看看此刻最受关注的壁纸"),
                ListingKind::Random => ("随机漫游", "每次刷新，都可能遇见新的画面"),
            },
            LocalView::Favorites => ("本地收藏", "保存在这台设备上的壁纸"),
            LocalView::History => ("浏览历史", "最近预览过的壁纸会记录在这里，最多保留 200 条"),
        }
    }

    fn page_count_label(&self) -> String {
        match self.local_view {
            LocalView::Explore if self.total_results > 0 => {
                format!("{} / {} 张", self.images.len(), self.total_results)
            }
            _ => format!("{} 张", self.images.len()),
        }
    }

    fn query_bar(&mut self, ui: &mut Ui<'_>, content_width: f32, actions: &mut Vec<Action>) {
        let t = ui.theme();
        let compact = content_width < 620.0;
        let active = self.active_filter_count();
        let filter_label = if self.show_filters {
            "收起筛选".to_string()
        } else if active > 0 {
            format!("筛选 ({active})")
        } else {
            "筛选".to_string()
        };
        ui.column()
            .w_fill()
            .px(GALLERY_PADDING)
            .pb(14)
            .children(|ui| {
                ui.column()
                    .w_fill()
                    .p(10)
                    .gap(10)
                    .rounded_lg()
                    .bg(t.surface)
                    .border(1, t.border)
                    .shadow(14, 3, t.shadow)
                    .children(|ui| {
                        ui.row().w_fill().gap(8).items_center().children(|ui| {
                            let submitted = ui
                                .text_input(&mut self.search)
                                .placeholder("搜索关键词，支持 +tag / -tag / @上传者")
                                .icon(IconName::Search)
                                .clearable()
                                .large()
                                .w_fill()
                                .submitted();
                            let clicked = ui
                                .button("搜索")
                                .icon(IconName::Search)
                                .primary()
                                .large()
                                .when(compact, |button| button.icon_only().tooltip("搜索壁纸"))
                                .clicked();
                            if submitted || clicked {
                                actions.push(Action::Search(self.search.trim().to_string()));
                            }
                            let filter_active = self.show_filters || active > 0;
                            let filter = ui
                                .button(filter_label)
                                .icon(IconName::Filter)
                                .large()
                                .when(filter_active, |button| button.primary())
                                .when(!filter_active, |button| button.outline());
                            if filter.clicked() {
                                actions.push(Action::ToggleFilters);
                            }
                            if !compact {
                                ui.spacer();
                                ui.badge("匿名 · SFW / Sketchy").icon(IconName::ShieldCheck);
                            }
                        });

                        if active > 0 {
                            ui.row().w_fill().gap(8).items_center().children(|ui| {
                                ui.badge(format!("已启用 {active} 项筛选条件")).primary();
                                if ui.button("清空条件").ghost().small().clicked() {
                                    actions.push(Action::ClearFilters);
                                }
                                if self.local_view == LocalView::Explore
                                    && ui
                                        .button("保存搜索")
                                        .icon(IconName::Bookmark)
                                        .ghost()
                                        .small()
                                        .clicked()
                                {
                                    actions.push(Action::SaveSearch);
                                }
                            });
                        }

                        if !self.library.saved_searches.is_empty() {
                            let saved_searches = self.library.saved_searches.clone();
                            ui.column().w_fill().gap(6).children(|ui| {
                                ui.text("已保存的搜索").text_sm().font_medium().muted();
                                ui.flow().gap(6).children(|ui| {
                                    for (index, saved) in saved_searches.iter().enumerate() {
                                        if ui.button(saved.name.clone()).outline().small().clicked()
                                        {
                                            actions.push(Action::LoadSearch(index));
                                        }
                                        if ui
                                            .button("删除已保存搜索")
                                            .icon(IconName::Close)
                                            .ghost()
                                            .small()
                                            .icon_only()
                                            .tooltip("删除已保存搜索")
                                            .clicked()
                                        {
                                            actions.push(Action::DeleteSearch(index));
                                        }
                                    }
                                });
                            });
                        }
                        if let Some(error) = self.filter_error.clone() {
                            ui.alert(error).danger();
                        }
                        if self.show_filters {
                            self.filter_panel(ui, actions);
                        }
                    });
            });
    }

    fn filter_panel(&mut self, ui: &mut Ui<'_>, actions: &mut Vec<Action>) {
        let t = ui.theme();
        let (_, window_height) = ui.window_size();
        let body_height = (window_height - 330.0).clamp(140.0, 430.0);
        ui.column()
            .w_fill()
            .rounded_lg()
            .bg(t.background)
            .border(1, t.border)
            .children(|ui| {
                ui.scroll()
                    .w_fill()
                    .max_h(body_height)
                    .scrollbar(Scrollbar::Auto)
                    .p(14)
                    .gap(12)
                    .children(|ui| {
                        ui.row().w_fill().gap(8).items_center().children(|ui| {
                            ui.text("筛选条件").font_semibold();
                            ui.text("支持 +tag 必含、-tag 排除、@上传者")
                                .text_sm()
                                .muted();
                        });

                        ui.flow().gap(14).children(|ui| {
                            ui.text("类型").text_sm().font_medium().muted();
                            ui.checkbox(&mut self.filters.general, "通用");
                            ui.checkbox(&mut self.filters.anime, "动漫");
                            ui.checkbox(&mut self.filters.people, "人物");
                            ui.vertical_separator();
                            ui.text("内容").text_sm().font_medium().muted();
                            ui.checkbox(&mut self.filters.sfw, "SFW");
                            ui.checkbox(&mut self.filters.sketchy, "Sketchy");
                        });
                        ui.flow().gap(12).children(|ui| {
                            ui.text("排序").text_sm().font_medium().muted();
                            ui.segmented(&mut self.filters.sorting)
                                .small()
                                .children(|group| {
                                    for mode in SortMode::ALL {
                                        group.item(mode, mode.label());
                                    }
                                });
                            ui.vertical_separator();
                            ui.text("顺序").text_sm().font_medium().muted();
                            ui.segmented(&mut self.filters.sort_descending)
                                .small()
                                .children(|group| {
                                    group.item(true, "降序");
                                    group.item(false, "升序");
                                });
                        });
                        ui.flow().gap(12).children(|ui| {
                            ui.text("榜单范围").text_sm().font_medium().muted();
                            ui.segmented(&mut self.filters.top_range)
                                .small()
                                .children(|group| {
                                    for range in TopRange::ALL {
                                        group.item(range, range.label());
                                    }
                                });
                        });
                        ui.flow().gap(8).children(|ui| {
                            ui.text("最低分辨率").text_sm().font_medium().muted();
                            ui.text_input(&mut self.filters.atleast)
                                .placeholder("例如 2560x1440")
                                .w(150);
                            for resolution in ["1920x1080", "2560x1440", "3840x2160"] {
                                if preset_button(ui, resolution, self.filters.atleast == resolution)
                                {
                                    self.filters.atleast = resolution.to_string();
                                }
                            }
                            if preset_button(ui, "不限", self.filters.atleast.trim().is_empty()) {
                                self.filters.atleast.clear();
                            }
                        });
                        ui.flow().gap(8).children(|ui| {
                            ui.text("精确分辨率").text_sm().font_medium().muted();
                            ui.text_input(&mut self.filters.resolutions)
                                .placeholder("多个用逗号分隔")
                                .w(190);
                            for resolution in ["3840x2160", "1920x1080"] {
                                if preset_button(
                                    ui,
                                    resolution,
                                    self.filters.resolutions == resolution,
                                ) {
                                    self.filters.resolutions = resolution.to_string();
                                }
                            }
                            if preset_button(ui, "不限", self.filters.resolutions.trim().is_empty())
                            {
                                self.filters.resolutions.clear();
                            }
                        });
                        ui.flow().gap(8).children(|ui| {
                            ui.text("画幅比例").text_sm().font_medium().muted();
                            ui.text_input(&mut self.filters.ratios)
                                .placeholder("例如 16x9")
                                .w(130);
                            for ratio in ["16x9", "16x10", "9x16", "10x16"] {
                                if preset_button(ui, ratio, self.filters.ratios == ratio) {
                                    self.filters.ratios = ratio.to_string();
                                }
                            }
                            if preset_button(ui, "不限", self.filters.ratios.trim().is_empty()) {
                                self.filters.ratios.clear();
                            }
                        });
                        ui.flow().gap(8).children(|ui| {
                            ui.text("颜色").text_sm().font_medium().muted();
                            ui.text_input(&mut self.filters.colors)
                                .placeholder("6 位十六进制，如 336699")
                                .w(190);
                            if preset_button(ui, "不限", self.filters.colors.trim().is_empty()) {
                                self.filters.colors.clear();
                            }
                        });
                    });
                ui.separator();
                ui.row()
                    .w_fill()
                    .justify_between()
                    .gap(10)
                    .px(14)
                    .py(10)
                    .children(|ui| {
                        ui.text("修改完成后点击应用筛选").text_sm().muted();
                        ui.row().gap(8).children(|ui| {
                            if ui.button("重置条件").outline().small().clicked() {
                                actions.push(Action::ClearFilters);
                            }
                            if ui
                                .button("应用筛选")
                                .icon(IconName::Search)
                                .primary()
                                .small()
                                .clicked()
                            {
                                actions.push(Action::ApplyFilters);
                            }
                        });
                    });
            });
    }

    fn selection_bar(&mut self, ui: &mut Ui<'_>, actions: &mut Vec<Action>) {
        let t = ui.theme();
        let selected_count = self.selected.len();
        let batch = self.batch;
        ui.column()
            .w_fill()
            .px(GALLERY_PADDING)
            .pb(12)
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .px(14)
                    .py(10)
                    .gap(10)
                    .items_center()
                    .rounded_lg()
                    .bg(t.accent.alpha(0.12))
                    .border(1, t.accent.alpha(0.32))
                    .children(|ui| {
                        if selected_count > 0 {
                            ui.badge(format!("已选择 {selected_count} 项")).primary();
                            let download = ui
                                .button(format!("下载选中 ({selected_count})"))
                                .icon(IconName::Download)
                                .primary()
                                .small()
                                .loading(batch.is_some());
                            if download.clicked() {
                                actions.push(Action::DownloadSelected);
                            }
                        } else if let Some(batch) = batch {
                            ui.badge(format!("批量下载 {} 项", batch.total)).primary();
                        }
                        if let Some(batch) = batch {
                            if batch.cancelled {
                                ui.spinner().size(14);
                                ui.text("正在取消剩余任务...").text_sm().muted();
                            } else {
                                ui.text(format!(
                                    "批量下载中：{}/{}（成功 {}，失败 {}）",
                                    batch.success + batch.failed,
                                    batch.total,
                                    batch.success,
                                    batch.failed
                                ))
                                .text_sm()
                                .muted();
                                if ui.button("取消剩余").outline().small().clicked() {
                                    actions.push(Action::CancelDownloads);
                                }
                            }
                        }
                        ui.spacer();
                        if selected_count > 0 && ui.button("清除").ghost().small().clicked() {
                            actions.push(Action::ClearSelection);
                        }
                    });
            });
    }

    fn gallery(&mut self, ui: &mut Ui<'_>, content_width: f32, actions: &mut Vec<Action>) {
        let inner_width = (content_width - GALLERY_PADDING * 2.0).max(1.0);
        let column_min = self.draft.thumbnail_size.max(150) as f32 + 32.0;
        let columns =
            (((inner_width + GALLERY_GAP) / (column_min + GALLERY_GAP)).floor() as usize).max(1);
        let card_width = ((inner_width - GALLERY_GAP * (columns.saturating_sub(1) as f32))
            / columns as f32)
            .max(120.0);
        let image_height = (card_width / CARD_IMAGE_RATIO).clamp(120.0, 260.0);
        let card_height = image_height + CARD_FOOTER_HEIGHT;
        let row_height = card_height + GALLERY_GAP;
        let row_count = self.images.len().div_ceil(columns);
        let show_resolution = self.draft.show_resolution;
        let show_size = self.draft.show_size;
        let show_views = self.draft.show_views;
        let image_count = self.images.len();
        let page_loading = self.page_loading;
        let page_error = self.page_error.clone();
        let local_view = self.local_view;
        let mut list_response = None;

        ui.column()
            .fill()
            .w_fill()
            .px(GALLERY_PADDING)
            .pt(2)
            .pb(20)
            .gap(10)
            .children(|ui| {
                if image_count == 0 {
                    if page_loading {
                        ui.column().fill().center().gap(12).children(|ui| {
                            ui.spinner().size(30);
                            ui.text("正在加载壁纸").font_semibold();
                            ui.text("正在从 Wallhaven 获取最新内容").text_sm().muted();
                        });
                    } else if let Some(error) = &page_error {
                        ui.row().fill().justify_center().pt(24).children(|ui| {
                            ui.column().w_fill().max_w(560).gap(12).children(|ui| {
                                ui.alert(format_args!("加载壁纸失败：{error}"))
                                    .title("无法获取壁纸列表")
                                    .danger();
                                if ui
                                    .button("重试")
                                    .icon(IconName::Refresh)
                                    .primary()
                                    .clicked()
                                {
                                    actions.push(Action::RetryPage);
                                }
                            });
                        });
                    } else {
                        let (title, description, icon) = match local_view {
                            LocalView::Explore => {
                                ("暂无壁纸", "当前列表没有可显示的壁纸。", IconName::Image)
                            }
                            LocalView::Favorites => (
                                "还没有本地收藏",
                                "打开任意壁纸预览，点击收藏按钮即可保存在这里。",
                                IconName::Star,
                            ),
                            LocalView::History => (
                                "暂无浏览历史",
                                "打开壁纸大图后，会自动记录到本机历史。",
                                IconName::History,
                            ),
                        };
                        ui.column().fill().center().children(|ui| {
                            ui.empty(title).icon(icon).description(description);
                        });
                    }
                } else {
                    if let Some(error) = &page_error {
                        ui.row().w_fill().gap(10).items_center().children(|ui| {
                            ui.alert(format_args!("加载更多失败：{error}"))
                                .title("分页加载失败")
                                .danger();
                            if ui
                                .button("重试")
                                .icon(IconName::Refresh)
                                .primary()
                                .clicked()
                            {
                                actions.push(Action::RetryPage);
                            }
                        });
                    }
                    let list = ui
                        .list(row_count)
                        .row_height(row_height)
                        .fill()
                        .scrollbar(Scrollbar::Scroll)
                        .show(|ui, row| {
                            ui.row()
                                .w_fill()
                                .h(card_height)
                                .gap(GALLERY_GAP)
                                .children(|ui| {
                                    for column in 0..columns {
                                        let index = row * columns + column;
                                        if index >= image_count {
                                            break;
                                        }
                                        let Some(image) = self.images.get(index).cloned() else {
                                            continue;
                                        };
                                        self.request_thumbnail(&image.url);
                                        let view = self.thumbnail_view(&image.url);
                                        let revision = self.thumbnail_revision(&image.url);
                                        let selected = self.selected.contains(&image.name);
                                        thumbnail_card(
                                            ui,
                                            CardSpec {
                                                index,
                                                width: card_width,
                                                height: card_height,
                                                revision,
                                                image: &image,
                                                view: &view,
                                                selected,
                                            },
                                            show_resolution,
                                            show_size,
                                            show_views,
                                            actions,
                                        );
                                    }
                                });
                        });
                    list_response = Some(list);
                }
            });

        self.pump_thumbnail_queue(ui.waker());

        if !self.page_loading && !self.ended && self.page_error.is_none() {
            if let Some(metrics) = list_response
                .as_ref()
                .and_then(|list| ui.scroll_metrics(list))
            {
                if metrics.max_offset() - metrics.offset < 600.0 {
                    self.start_page_load(ui.waker());
                }
            }
        }
        self.prune_thumbnails();
    }

    fn preview_overlay(&mut self, ui: &mut Ui<'_>, actions: &mut Vec<Action>) {
        let Some(image) = self.current_image().cloned() else {
            return;
        };
        let Some(index) = self.current_image_index() else {
            return;
        };
        let total = self.images.len();
        let loading = self.preview_loading;
        let error = self.preview_error.clone();
        let mockup = self.preview_mockup;
        let selected_count = self.selected.len();
        let downloading = self.downloading.contains(&image.name);
        let setting = self.setting_wallpaper.contains(&image.name);
        let is_favorite = self.library.is_favorite(&image);
        let fit_now = self.fit;
        let page_url = if image.page_url.trim().is_empty() {
            image.full_url.clone()
        } else {
            image.page_url.clone()
        };
        self.request_current_detail(ui.waker());
        let detail = self.details.get(&image.id).cloned();
        let detail_error = self.detail_errors.get(&image.id).cloned();
        let detail_loading = self.detail_pending.contains(&image.id);
        let configured_sidebar = self.draft.sidebar_width as f32;
        let preview_theme = crate::theme::themes().1;

        ui.with_theme(preview_theme, |ui| {
            let t = ui.theme();
            let (window_width, _) = ui.window_size();
            let compact = window_width < 1080.0;
            let tiny = window_width < 860.0;
            let sidebar_width = if window_width < 980.0 {
                (window_width * 0.38).max(250.0).min(configured_sidebar)
            } else {
                configured_sidebar
            };
            let resolution = if image.width > 0 && image.height > 0 {
                format!("{} × {}", image.width, image.height)
            } else {
                "原始画质".to_string()
            };
            let preview_meta = format!("{resolution} · {}", purity_label(&image.purity));
            let title_width = if compact { 160.0 } else { 300.0 };

            ui.overlay(Place::Fill)
                .fill()
                .p(16)
                .gap(12)
                .bg(Color::hex(0x05070B))
                .children(|ui| {
                    ui.row().w_fill().gap(8).items_center().children(|ui| {
                        let back = ui
                            .button("返回")
                            .icon(IconName::ArrowLeft)
                            .ghost()
                            .small()
                            .when(compact, |button| {
                                button.icon_only().tooltip("返回画廊 (Esc)")
                            });
                        if back.clicked() {
                            actions.push(Action::ClosePreview);
                        }
                        if !compact {
                            ui.vertical_separator();
                        }
                        ui.column().gap(1).children(|ui| {
                            ui.text(image.name.clone())
                                .font_semibold()
                                .truncate()
                                .w(title_width);
                            ui.text(preview_meta.clone()).text_sm().muted();
                        });
                        ui.spacer();
                        ui.row()
                            .gap(2)
                            .p(3)
                            .rounded_full()
                            .bg(t.surface.alpha(0.72))
                            .border(1, t.border)
                            .children(|ui| {
                                if ui
                                    .button("收藏")
                                    .icon(IconName::Star)
                                    .ghost()
                                    .small()
                                    .icon_only()
                                    .when(is_favorite, |button| button.primary())
                                    .tooltip(if is_favorite {
                                        "取消本地收藏"
                                    } else {
                                        "收藏到本地"
                                    })
                                    .clicked()
                                {
                                    actions.push(Action::ToggleFavorite(image.name.clone()));
                                }
                                let mockup_tip = if mockup {
                                    "退出桌面模拟"
                                } else {
                                    "模拟桌面效果"
                                };
                                if ui
                                    .button("模拟桌面")
                                    .icon(IconName::Monitor)
                                    .ghost()
                                    .small()
                                    .icon_only()
                                    .when(mockup, |button| button.primary())
                                    .tooltip(mockup_tip)
                                    .clicked()
                                {
                                    actions.push(Action::ToggleMockup);
                                }
                                if ui
                                    .button("裁切导出")
                                    .icon(IconName::Crop)
                                    .ghost()
                                    .small()
                                    .icon_only()
                                    .tooltip("裁切 / 缩放导出 PNG")
                                    .clicked()
                                {
                                    actions.push(Action::OpenExport);
                                }
                                if ui
                                    .button("复制 Wallhaven 链接")
                                    .icon(IconName::Copy)
                                    .ghost()
                                    .small()
                                    .icon_only()
                                    .tooltip("复制 Wallhaven 页面链接")
                                    .clicked()
                                {
                                    actions.push(Action::CopyLink(page_url.clone()));
                                }
                                if ui
                                    .button("打开 Wallhaven 页面")
                                    .icon(IconName::ExternalLink)
                                    .ghost()
                                    .small()
                                    .icon_only()
                                    .tooltip("在浏览器中打开 Wallhaven 页面")
                                    .clicked()
                                {
                                    actions.push(Action::OpenLink(page_url.clone()));
                                }
                            });
                        if selected_count > 0 {
                            let label = format!("下载选中 ({selected_count})");
                            let selected = ui
                                .button(label.clone())
                                .icon(IconName::DownloadLine)
                                .outline()
                                .small()
                                .when(compact, |button| button.icon_only().tooltip(label.clone()));
                            if selected.clicked() {
                                actions.push(Action::DownloadSelected);
                            }
                        }
                        let download = ui
                            .button("下载")
                            .icon(IconName::Download)
                            .outline()
                            .small()
                            .loading(downloading)
                            .when(tiny, |button| button.icon_only().tooltip("下载高清原图"));
                        if download.clicked() {
                            actions.push(Action::Download(image.name.clone()));
                        }
                        let set_wallpaper = ui
                            .button("设为壁纸")
                            .icon(IconName::Image)
                            .primary()
                            .small()
                            .loading(setting)
                            .when(tiny, |button| button.icon_only().tooltip("设为桌面壁纸"));
                        if set_wallpaper.clicked() {
                            actions.push(Action::SetWallpaper(image.name.clone()));
                        }
                        if ui
                            .button("关闭预览")
                            .icon(IconName::Close)
                            .ghost()
                            .small()
                            .icon_only()
                            .tooltip("关闭大图预览 (Esc)")
                            .clicked()
                        {
                            actions.push(Action::ClosePreview);
                        }
                    });

                    ui.row().w_fill().h_fill().gap(14).children(|ui| {
                        let area = ui
                            .stack()
                            .w_fill()
                            .h_fill()
                            .rounded_lg()
                            .overflow_hidden()
                            .bg(Color::hex(0x090D14))
                            .border(1, t.border)
                            .children(|ui| {
                                let area = ui
                                    .custom_area(PREVIEW_TAG, Sizing::FILL, Sizing::FILL)
                                    .rounded(14)
                                    .revision(self.preview_revision)
                                    .response();
                                if loading {
                                    ui.column().absolute().inset(0).center().gap(8).children(
                                        |ui| {
                                            ui.spinner().size(36);
                                            ui.text("正在加载高清原图").text_sm().muted();
                                        },
                                    );
                                }
                                if let Some(error) = &error {
                                    ui.column().absolute().inset(0).center().gap(10).children(
                                        |ui| {
                                            ui.text("加载高清原图失败").font_semibold();
                                            ui.text(error.clone()).text_sm().muted();
                                            if ui
                                                .button("重试")
                                                .icon(IconName::Refresh)
                                                .primary()
                                                .clicked()
                                            {
                                                actions.push(Action::RetryPreview);
                                            }
                                        },
                                    );
                                }
                                if mockup {
                                    mockup_overlay(ui);
                                }
                                area
                            });

                        let _ = ui.context_menu(&area).children(|ui| {
                            if ui
                                .menu_item("保存图片到本地")
                                .icon(IconName::Download)
                                .clicked()
                            {
                                actions.push(Action::Download(image.name.clone()));
                            }
                            if ui
                                .menu_item("设置为桌面壁纸")
                                .icon(IconName::Monitor)
                                .clicked()
                            {
                                actions.push(Action::SetWallpaper(image.name.clone()));
                            }
                            if ui
                                .menu_item(if is_favorite {
                                    "取消本地收藏"
                                } else {
                                    "收藏到本地"
                                })
                                .icon(IconName::Star)
                                .clicked()
                            {
                                actions.push(Action::ToggleFavorite(image.name.clone()));
                            }
                            if ui
                                .menu_item("裁切 / 缩放导出 PNG")
                                .icon(IconName::Crop)
                                .clicked()
                            {
                                actions.push(Action::OpenExport);
                            }
                            ui.menu_separator();
                            if ui.menu_item("复制原图链接").icon(IconName::Copy).clicked() {
                                actions.push(Action::CopyLink(image.full_url.clone()));
                            }
                            if ui
                                .menu_item("在浏览器中打开原图")
                                .icon(IconName::ExternalLink)
                                .clicked()
                            {
                                actions.push(Action::OpenLink(image.full_url.clone()));
                            }
                            ui.menu_separator();
                            if ui
                                .menu_item("关闭大图预览 (Esc)")
                                .icon(IconName::Close)
                                .clicked()
                            {
                                actions.push(Action::ClosePreview);
                            }
                        });

                        preview_info(
                            ui,
                            &image,
                            detail.as_ref(),
                            detail_error.as_deref(),
                            detail_loading,
                            sidebar_width,
                            actions,
                        );
                    });

                    ui.row()
                        .w_fill()
                        .gap(10)
                        .items_center()
                        .bg(t.surface.alpha(0.84))
                        .border(1, t.border)
                        .rounded_full()
                        .px(14)
                        .py(8)
                        .children(|ui| {
                            let mut fit = fit_now;
                            let changed = ui.segmented(&mut fit).small().children(|group| {
                                group.item(FitMode::Contain, "适应");
                                group.item(FitMode::Cover, "填充");
                                group.item(FitMode::Fill, "拉伸");
                                group.item(FitMode::ScaleDown, "缩小");
                            });
                            if changed {
                                actions.push(Action::SetFit(fit));
                            }
                            if !compact {
                                ui.text("右键图片可保存或设为壁纸 · 按 Esc 退出预览")
                                    .text_sm()
                                    .muted();
                            }
                            ui.spacer();
                            if ui
                                .button("上一张")
                                .icon(IconName::ChevronLeft)
                                .outline()
                                .small()
                                .icon_only()
                                .tooltip("上一张")
                                .disabled(index == 0)
                                .clicked()
                            {
                                actions.push(Action::PreviewDelta(-1));
                            }
                            ui.text(format_args!("{} / {}", index + 1, total))
                                .text_sm()
                                .font_medium();
                            if ui
                                .button("下一张")
                                .icon(IconName::ChevronRight)
                                .outline()
                                .small()
                                .icon_only()
                                .tooltip("下一张")
                                .disabled(index + 1 >= total)
                                .clicked()
                            {
                                actions.push(Action::PreviewDelta(1));
                            }
                        });
                });
        });
    }

    fn export_dialog(&mut self, ui: &mut Ui<'_>, actions: &mut Vec<Action>) {
        let Some(mut export) = self.export.take() else {
            return;
        };
        let (source_width, source_height) = self
            .preview_bitmap
            .as_ref()
            .map(Bitmap::size)
            .unwrap_or((0, 0));
        ui.dialog(EXPORT_DIALOG)
            .title("裁切 / 缩放导出 PNG")
            .children(|ui| {
                if source_width > 0 && source_height > 0 {
                    ui.text(format!("源图尺寸：{source_width} × {source_height}"))
                        .text_sm()
                        .muted();
                } else {
                    ui.alert("高清原图尚未加载完成，加载完成后才能导出。")
                        .icon(IconName::Info)
                        .title("等待原图");
                }
                ui.field("目标分辨率").children(|ui| {
                    ui.row().gap(8).items_center().children(|ui| {
                        ui.text_input(&mut export.width).placeholder("宽度").w(110);
                        ui.text("×").muted();
                        ui.text_input(&mut export.height).placeholder("高度").w(110);
                        for (width, height) in
                            [("1920", "1080"), ("2560", "1440"), ("3840", "2160")]
                        {
                            if ui
                                .button(format!("{width}×{height}"))
                                .outline()
                                .small()
                                .clicked()
                            {
                                export.width = width.to_string();
                                export.height = height.to_string();
                                export.error = None;
                                export.last_path = None;
                            }
                        }
                    });
                });
                ui.field("缩放方式").children(|ui| {
                    ui.segmented(&mut export.mode).small().children(|group| {
                        group.item(ExportMode::Crop, "裁切填充");
                        group.item(ExportMode::Fit, "等比留边");
                    });
                    let description = match export.mode {
                        ExportMode::Crop => {
                            "居中裁切原图至目标比例，再缩放到指定分辨率，适合铺满屏幕。"
                        }
                        ExportMode::Fit => "完整保留画面并等比缩放，空余区域填充黑色。",
                    };
                    ui.text(description).text_sm().muted();
                });
                if let Some(error) = export.error.clone() {
                    ui.alert(error).title("导出失败").danger();
                }
                if let Some(path) = export.last_path.clone() {
                    ui.alert(format!("已导出：{path}"))
                        .icon(IconName::Success)
                        .title("PNG 导出完成")
                        .success();
                }
                ui.row().w_fill().gap(8).children(|ui| {
                    ui.spacer();
                    if ui.button("关闭").outline().clicked() {
                        actions.push(Action::CloseExport);
                    }
                    if ui
                        .button("导出 PNG")
                        .icon(IconName::DownloadLine)
                        .primary()
                        .loading(export.exporting)
                        .disabled(export.exporting)
                        .clicked()
                    {
                        actions.push(Action::StartExport);
                    }
                });
            });
        if ui.dialog_dismissed(EXPORT_DIALOG) || !ui.is_dialog_open(EXPORT_DIALOG) {
            self.export = None;
        } else {
            self.export = Some(export);
        }
    }

    fn apply_actions(&mut self, ui: &mut Ui<'_>, actions: Vec<Action>) {
        for action in actions {
            match action {
                Action::SwitchListing(kind) => {
                    if self.local_view != LocalView::Explore || kind != self.current_kind {
                        self.current_kind = kind;
                        self.reset_listing(ui.waker());
                    }
                }
                Action::Refresh => self.refresh_current_view(ui.waker()),
                Action::Search(query) => {
                    if self.apply_query(ui, query) {
                        self.show_filters = false;
                    }
                }
                Action::ToggleFilters => self.show_filters = !self.show_filters,
                Action::ApplyFilters => {
                    if self.apply_filters(ui) {
                        self.show_filters = false;
                    }
                }
                Action::ClearFilters => {
                    self.clear_filters(ui);
                    self.show_filters = false;
                }
                Action::SaveSearch => match self.save_current_search(ui) {
                    Ok(()) => {
                        self.show_filters = false;
                        ui.toast("搜索条件已保存到本地").success();
                    }
                    Err(error) => {
                        ui.toast(format_args!("保存搜索失败：{error}")).danger();
                    }
                },
                Action::LoadSearch(index) => {
                    self.load_saved_search(index, ui);
                    self.show_filters = false;
                }
                Action::DeleteSearch(index) => match self.delete_saved_search(index) {
                    Ok(()) => {
                        ui.toast("已删除保存的搜索条件").success();
                    }
                    Err(error) => {
                        ui.toast(format_args!("删除搜索失败：{error}")).danger();
                    }
                },
                Action::SearchTag(id) => {
                    if self.apply_query(ui, format!("id:{id}")) {
                        self.show_filters = false;
                    }
                }
                Action::SearchUploader(uploader) => {
                    if self.apply_query(ui, format!("@{uploader}")) {
                        self.show_filters = false;
                    }
                }
                Action::SearchColor(color) => {
                    self.filters.colors = color.trim_start_matches('#').to_string();
                    if self.apply_filters(ui) {
                        self.show_filters = false;
                    }
                }
                Action::ShowLocal(view) => self.show_local(view),
                Action::ToggleFavorite(name) => match self.toggle_favorite(&name) {
                    Ok(true) => {
                        ui.toast("已加入本地收藏").success();
                    }
                    Ok(false) => {
                        ui.toast("已取消本地收藏").primary();
                    }
                    Err(error) => {
                        ui.toast(format_args!("保存收藏失败：{error}")).danger();
                    }
                },
                Action::ClearHistory => match self.clear_history() {
                    Ok(()) => {
                        ui.toast("浏览历史已清空").success();
                    }
                    Err(error) => {
                        ui.toast(format_args!("清空历史失败：{error}")).danger();
                    }
                },
                Action::CancelDownloads => self.cancel_batch(ui),
                Action::OpenExport => self.open_export_dialog(ui),
                Action::CloseExport => self.close_export_dialog(ui),
                Action::StartExport => self.start_export(ui),
                Action::OpenSettings => self.open_settings(ui),
                Action::OpenGithub => {
                    if let Err(error) = open::that("https://github.com/sunnnnner/wallhaven_rs") {
                        ui.toast(format_args!("打开链接失败：{error}")).danger();
                    }
                }
                Action::OpenPreview(name) => self.open_preview(name, ui.waker()),
                Action::ToggleSelect(name) => self.toggle_selection(&name),
                Action::Download(name) => {
                    if let Some(image) = self.images.iter().find(|item| item.name == name).cloned()
                    {
                        self.queue_download(&image, None, ui.waker());
                    }
                }
                Action::SetWallpaper(name) => {
                    if let Some(image) = self.images.iter().find(|item| item.name == name).cloned()
                    {
                        self.set_as_wallpaper(&image, ui.waker());
                    }
                }
                Action::DownloadSelected => self.download_selected(ui.waker()),
                Action::ClearSelection => self.selected.clear(),
                Action::ClosePreview => {
                    if self.export.is_some() {
                        self.close_export_dialog(ui);
                    }
                    self.close_preview();
                }
                Action::PreviewDelta(delta) => self.navigate_preview(delta, ui.waker()),
                Action::ToggleMockup => self.preview_mockup = !self.preview_mockup,
                Action::SetFit(fit) => {
                    self.fit = fit;
                    self.preview_revision = self.preview_revision.wrapping_add(1);
                }
                Action::CopyLink(url) => {
                    ui.copy_text(url);
                    ui.toast("链接已复制到剪贴板").success();
                }
                Action::OpenLink(url) => {
                    if let Err(error) = open::that(url) {
                        ui.toast(format_args!("打开链接失败：{error}")).danger();
                    }
                }
                Action::RetryPage => self.retry_page(ui.waker()),
                Action::RetryPreview => {
                    self.preview_url = None;
                    self.preview_bitmap = None;
                    self.preview_error = None;
                    self.preview_revision = self.preview_revision.wrapping_add(1);
                    self.request_preview(ui.waker());
                }
                Action::RetryDetail => {
                    if let Some(id) = self.current_image().map(|image| image.id.clone()) {
                        self.detail_errors.remove(&id);
                    }
                    self.request_current_detail(ui.waker());
                }
            }
        }
    }

    fn settings_body(&mut self, ui: &mut Ui<'_>) {
        if let Some(paths) = ui.file_dialog_result("settings-download-path") {
            if let Some(path) = paths.first() {
                self.draft.download_path = path.to_string_lossy().into_owned();
            }
        }
        if matches!(
            ui.file_dialog_outcome("settings-download-path"),
            Some(FileDialogOutcome::Unavailable)
        ) {
            ui.toast("当前系统无法打开目录选择对话框，请手动输入路径。")
                .warning();
        }

        ui.tabs(
            &mut self.settings_tab,
            &[
                (SettingsTab::Basic, "基础设置"),
                (SettingsTab::Network, "网络代理"),
                (SettingsTab::Appearance, "界面设置"),
                (SettingsTab::Download, "下载设置"),
                (SettingsTab::About, "关于"),
            ],
        )
        .line();

        if let Some(error) = self.settings_error.clone() {
            ui.alert(error).title("设置未保存").danger();
        }

        ui.scroll()
            .w_fill()
            .h_fill()
            .px(2)
            .pt(8)
            .pb(4)
            .gap(18)
            .children(|ui| match self.settings_tab {
                SettingsTab::Basic => self.settings_basic(ui),
                SettingsTab::Network => self.settings_network(ui),
                SettingsTab::Appearance => self.settings_appearance(ui),
                SettingsTab::Download => self.settings_download(ui),
                SettingsTab::About => self.settings_about(ui),
            });

        let (cancel, save) = ui
            .row()
            .w_fill()
            .pt(10)
            .gap(8)
            .justify_between()
            .children(|ui| {
                if ui.button("恢复默认").outline().clicked() {
                    ui.open_dialog("reset-settings");
                }
                ui.row().gap(8).children(|ui| {
                    let cancel = ui.button("取消").outline().clicked();
                    let save = ui.button("保存设置").primary().clicked();
                    (cancel, save)
                })
            });

        if cancel {
            self.cancel_settings(ui);
            ui.close_window();
        }
        if save {
            if self.save_settings(ui) {
                ui.close_window();
            } else {
                ui.request_repaint();
            }
        }
    }

    fn settings_basic(&mut self, ui: &mut Ui<'_>) {
        let mut choose = false;
        ui.field("下载保存路径")
            .required()
            .description("下载壁纸时会自动创建并保存到该目录。")
            .children(|ui| {
                ui.row().w_fill().gap(8).children(|ui| {
                    ui.text_input(&mut self.draft.download_path)
                        .placeholder("选择或输入保存路径")
                        .clearable();
                    if ui
                        .button("选择路径")
                        .icon(IconName::FolderOpen)
                        .outline()
                        .clicked()
                    {
                        choose = true;
                    }
                });
            });
        if choose {
            let dialog = FileDialog::open_folder()
                .title("选择下载保存路径")
                .directory(self.draft.download_path.clone());
            ui.show_file_dialog("settings-download-path", dialog);
        }

        ui.flow().gap(8).children(|ui| {
            ui.text("常用位置:").text_sm().muted();
            if let Some(path) = dirs::picture_dir() {
                if ui.button("图片相册").outline().small().clicked() {
                    self.draft.download_path = path.to_string_lossy().into_owned();
                }
            }
            if let Some(path) = dirs::download_dir() {
                if ui.button("下载目录").outline().small().clicked() {
                    self.draft.download_path = path.to_string_lossy().into_owned();
                }
            }
            if let Some(path) = dirs::desktop_dir() {
                if ui.button("桌面").outline().small().clicked() {
                    self.draft.download_path = path.to_string_lossy().into_owned();
                }
            }
        });

        ui.field("文件命名规则").children(|ui| {
            ui.radio_group(&mut self.draft.naming_rule)
                .children(|group| {
                    group.item(NamingRule::Original, "原始文件名");
                    group.item(NamingRule::Timestamp, "时间戳命名");
                    group.item(NamingRule::Custom, "自定义前缀");
                });
        });
        if self.draft.naming_rule == NamingRule::Custom {
            ui.field("自定义前缀").children(|ui| {
                ui.text_input(&mut self.draft.custom_prefix)
                    .placeholder("例如: wallpaper_")
                    .clearable();
            });
        }
        ui.switch(
            &mut self.draft.open_folder_after_download,
            "下载完成后自动打开保存目录",
        );
    }

    fn settings_network(&mut self, ui: &mut Ui<'_>) {
        ui.switch(&mut self.draft.enable_proxy, "启用代理");
        if self.draft.enable_proxy {
            let mut test = false;
            ui.field("代理服务器")
                .required()
                .description("支持 HTTP、HTTPS 与 SOCKS5，例如 http://127.0.0.1:7890 或 socks5://127.0.0.1:1080。")
                .children(|ui| {
                    ui.row().w_fill().gap(8).children(|ui| {
                        let changed = ui
                            .text_input(&mut self.draft.proxy)
                            .placeholder("http://127.0.0.1:7890")
                            .clearable()
                            .changed();
                        if changed {
                            self.proxy_latency = None;
                            self.proxy_test_error = None;
                        }
                        if ui
                            .button("测试连接")
                            .icon(IconName::Globe)
                            .outline()
                            .loading(self.testing_proxy)
                            .clicked()
                        {
                            test = true;
                        }
                    });
                });
            if test {
                self.start_proxy_test(ui);
            }
            if let Some(latency) = self.proxy_latency {
                ui.alert(format_args!("连通性良好，响应耗时: {latency} ms"))
                    .icon(IconName::Success)
                    .success();
            }
            if let Some(error) = &self.proxy_test_error {
                ui.alert(format_args!("代理连接测试失败：{error}"))
                    .icon(IconName::Error)
                    .title("连接测试失败")
                    .danger();
            }
            ui.flow().gap(8).children(|ui| {
                ui.text("快速填入:").text_sm().muted();
                for (label, value) in [
                    ("Clash (7890)", "http://127.0.0.1:7890"),
                    ("v2ray (10808)", "http://127.0.0.1:10808"),
                    ("SOCKS5 (1080)", "socks5://127.0.0.1:1080"),
                ] {
                    if ui.button(label).outline().small().clicked() {
                        self.draft.proxy = value.to_string();
                    }
                }
            });
        }
        ui.alert("配置的代理将用于壁纸列表查询、缩略图加载与高清原图下载。")
            .icon(IconName::Info)
            .title("代理范围");
    }

    fn settings_appearance(&mut self, ui: &mut Ui<'_>) {
        let mut theme_changed = false;
        ui.field("主题外观").children(|ui| {
            theme_changed = ui.radio_group(&mut self.draft.theme).children(|group| {
                group.item(ThemeMode::Light, "浅色");
                group.item(ThemeMode::Dark, "深色");
                group.item(ThemeMode::Auto, "跟随系统");
            });
        });
        if theme_changed {
            ui.set_appearance(crate::theme::appearance(self.draft.theme));
        }
        ui.field("缩略图尺寸").children(|ui| {
            ui.row().w_fill().gap(10).children(|ui| {
                ui.slider(&mut self.draft.thumbnail_size, 150..=300)
                    .step(10)
                    .w(300);
                ui.text(format_args!("{} px", self.draft.thumbnail_size))
                    .text_sm()
                    .muted();
            });
        });
        ui.field("侧边栏宽度").children(|ui| {
            ui.row().w_fill().gap(10).children(|ui| {
                ui.slider(&mut self.draft.sidebar_width, 250..=500)
                    .step(10)
                    .w(300);
                ui.text(format_args!("{} px", self.draft.sidebar_width))
                    .text_sm()
                    .muted();
            });
        });
        ui.field("图片信息显示").children(|ui| {
            ui.row().gap(16).children(|ui| {
                ui.checkbox(&mut self.draft.show_resolution, "分辨率");
                ui.checkbox(&mut self.draft.show_size, "文件大小");
                ui.checkbox(&mut self.draft.show_views, "浏览次数");
            });
        });
        ui.alert("CPUI 使用纯 CPU 软件渲染，不依赖 GPU 或系统 WebView。")
            .icon(IconName::Cpu)
            .title("图形渲染")
            .success();
    }

    fn settings_download(&mut self, ui: &mut Ui<'_>) {
        ui.field("并发下载数").children(|ui| {
            ui.row().w_fill().gap(10).children(|ui| {
                ui.slider(&mut self.draft.concurrent_downloads, 1..=10)
                    .w(300);
                ui.text(format_args!("{} 个任务", self.draft.concurrent_downloads))
                    .text_sm()
                    .muted();
            });
        });
        ui.switch(&mut self.draft.auto_deduplicate, "自动跳过已存在的文件");
        ui.switch(&mut self.draft.download_notification, "显示下载完成提示");
        ui.alert("并发下载、跳过已有文件、命名规则和完成提示均会应用到实际下载任务。")
            .icon(IconName::Info)
            .title("下载行为");
    }

    fn settings_about(&mut self, ui: &mut Ui<'_>) {
        ui.column().w_fill().items_center().gap(10).children(|ui| {
            if let Some(logo) = self.logo.clone() {
                ui.image(&logo).size(72, 72);
            }
            ui.heading(crate::APP_NAME);
            ui.text("基于 Rust 与 CPUI 构建的原生壁纸浏览、下载与桌面管理工具。")
                .text_sm()
                .muted();
            if ui
                .button("GitHub 源码")
                .icon(IconName::Globe)
                .primary()
                .small()
                .clicked()
            {
                if let Err(error) = open::that("https://github.com/sunnnnner/wallhaven_rs") {
                    ui.toast(format_args!("打开链接失败：{error}")).danger();
                }
            }
        });
        ui.card().children(|ui| {
            info_row(ui, "框架", "Rust + CPUI");
            info_row(ui, "界面渲染", "纯 CPU 软件渲染");
            info_row(ui, "原生能力", "网络抓取、下载、配置与桌面壁纸");
            info_row(ui, "开源仓库", "GitHub 公开仓库");
            info_row(ui, "开源协议", "MIT");
            info_row(ui, "版本", env!("CARGO_PKG_VERSION"));
        });
    }
}

struct CardSpec<'a> {
    index: usize,
    width: f32,
    height: f32,
    revision: u64,
    image: &'a Wallpaper,
    view: &'a ThumbView,
    selected: bool,
}

fn thumbnail_card(
    ui: &mut Ui<'_>,
    spec: CardSpec<'_>,
    show_resolution: bool,
    show_size: bool,
    show_views: bool,
    actions: &mut Vec<Action>,
) {
    let CardSpec {
        index,
        width,
        height,
        revision,
        image,
        view,
        selected,
    } = spec;
    let t = ui.theme();
    let image_height = (height - CARD_FOOTER_HEIGHT).max(1.0);
    let card = ui.key(&image.name, |ui| {
        ui.column()
            .w(width)
            .h(height)
            .rounded_lg()
            .bg(t.surface)
            .border(
                if selected { 2 } else { 1 },
                if selected { t.accent } else { t.border },
            )
            .overflow_hidden()
            .hover(move |style| {
                let style = style.shadow(18, 5, t.shadow);
                if selected {
                    style.border(2, t.accent)
                } else {
                    style.border(1, t.border_strong)
                }
            })
            .children_with_response(|ui| {
                ui.stack()
                    .w_fill()
                    .h(image_height)
                    .bg(t.muted)
                    .children(|ui| {
                        let _ = ui
                            .custom_area(THUMB_TAG_BASE + index as u32, Sizing::FILL, Sizing::FILL)
                            .revision(revision)
                            .rounded(0)
                            .pointer_events_none();

                        match view {
                            ThumbView::Loading => {
                                ui.row().absolute().inset(0).center().children(|ui| {
                                    ui.spinner().size(24);
                                });
                            }
                            ThumbView::Failed => {
                                ui.column()
                                    .absolute()
                                    .inset(0)
                                    .center()
                                    .gap(6)
                                    .children(|ui| {
                                        ui.icon(IconName::Image)
                                            .size(26)
                                            .text_color(t.muted_foreground);
                                        ui.text("缩略图加载失败").text_sm().muted();
                                    });
                            }
                            ThumbView::Ready => {}
                        }
                    });

                ui.row()
                    .w_fill()
                    .h(CARD_FOOTER_HEIGHT)
                    .px(10)
                    .gap(8)
                    .items_center()
                    .children(|ui| {
                        let mut checked = selected;
                        if ui
                            .checkbox(&mut checked, "")
                            .aria_label(format_args!("选择 {}", image.name))
                            .changed()
                        {
                            actions.push(Action::ToggleSelect(image.name.clone()));
                        }
                        ui.column().w_fill().gap(1).children(|ui| {
                            ui.text(image.name.clone())
                                .text_sm()
                                .font_medium()
                                .truncate()
                                .w_fill();
                            let mut metadata = Vec::new();
                            if show_resolution && image.width > 0 && image.height > 0 {
                                metadata.push(format!("{}×{}", image.width, image.height));
                            }
                            if show_size && image.file_size > 0 {
                                metadata.push(format_card_size(image.file_size));
                            }
                            if show_views && image.views > 0 {
                                metadata.push(format_card_views(image.views));
                            }
                            if !metadata.is_empty() {
                                ui.text(metadata.join(" · "))
                                    .text_sm()
                                    .muted()
                                    .truncate()
                                    .w_fill();
                            }
                        });
                        if ui
                            .button("快速下载")
                            .icon(IconName::Download)
                            .ghost()
                            .small()
                            .icon_only()
                            .tooltip("下载原图")
                            .clicked()
                        {
                            actions.push(Action::Download(image.name.clone()));
                        }
                    });
            })
            .1
    });
    if card.clicked() {
        actions.push(Action::OpenPreview(image.name.clone()));
    }
}

fn preview_info(
    ui: &mut Ui<'_>,
    image: &Wallpaper,
    detail: Option<&WallpaperDetail>,
    detail_error: Option<&str>,
    detail_loading: bool,
    sidebar_width: f32,
    actions: &mut Vec<Action>,
) {
    let uploader = detail
        .map(|detail| detail.uploader.as_str())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(image.uploader.as_str());
    let category = detail
        .map(|detail| detail.category.as_str())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(image.category.as_str());
    let purity = detail
        .map(|detail| detail.purity.as_str())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(image.purity.as_str());
    let file_type = detail
        .map(|detail| detail.file_type.as_str())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(image.file_type.as_str());
    let file_size = detail
        .map(|detail| detail.file_size)
        .filter(|value| *value > 0)
        .unwrap_or(image.file_size);
    let created_at = detail
        .map(|detail| detail.created_at.as_str())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(image.created_at.as_str());
    let views = detail
        .map(|detail| detail.views)
        .filter(|value| *value > 0)
        .unwrap_or(image.views);
    let favorites = detail
        .map(|detail| detail.favorites)
        .filter(|value| *value > 0)
        .unwrap_or(image.favorites);
    let colors = detail
        .map(|detail| detail.colors.as_slice())
        .filter(|colors| !colors.is_empty())
        .unwrap_or(image.colors.as_slice());
    let ratio = if !image.ratio.trim().is_empty() {
        image.ratio.clone()
    } else if image.width > 0 && image.height > 0 {
        format!("{:.2}", image.width as f32 / image.height as f32)
    } else {
        "—".to_string()
    };
    let resolution = if image.width > 0 && image.height > 0 {
        format!("{} × {}", image.width, image.height)
    } else {
        "—".to_string()
    };
    let id = if image.id.is_empty() {
        "—"
    } else {
        image.id.as_str()
    };
    let t = ui.theme();
    let file_size_label = format_file_size(file_size);
    let file_type_label = format_file_type(file_type);
    let purity_text = purity_label(purity);
    let category_text = category_label(category);
    let views_label = if views > 0 {
        views.to_string()
    } else {
        "—".to_string()
    };
    let favorites_label = if favorites > 0 {
        favorites.to_string()
    } else {
        "—".to_string()
    };

    ui.column()
        .w(sidebar_width.clamp(250.0, 500.0))
        .h_fill()
        .rounded_lg()
        .overflow_hidden()
        .bg(t.surface)
        .border(1, t.border)
        .children(|ui| {
            ui.scroll().w_fill().h_fill().p(16).gap(12).children(|ui| {
                ui.row().w_fill().items_center().children(|ui| {
                    ui.text("壁纸信息").font_semibold();
                    ui.spacer();
                    if detail_loading {
                        ui.spinner().size(14);
                        ui.text("加载详情中").text_sm().muted();
                    }
                });

                ui.column()
                    .w_fill()
                    .p(12)
                    .gap(6)
                    .rounded(t.radius)
                    .bg(t.muted)
                    .children(|ui| {
                        ui.text(resolution.clone()).text_size(20).font_semibold();
                        ui.row().w_fill().gap(6).items_center().children(|ui| {
                            if purity_text != "—" {
                                ui.badge(purity_text);
                            }
                            if category_text != "—" {
                                ui.badge(category_text);
                            }
                            ui.spacer();
                            ui.text(format!("{file_type_label} · {file_size_label}"))
                                .text_sm()
                                .muted();
                        });
                        ui.text(format!("画幅比例 {ratio}")).text_sm().muted();
                    });

                if let Some(error) = detail_error {
                    ui.alert(format!("详情加载失败：{error}")).danger();
                    if ui
                        .button("重试加载详情")
                        .icon(IconName::Refresh)
                        .outline()
                        .small()
                        .clicked()
                    {
                        actions.push(Action::RetryDetail);
                    }
                }

                ui.text("统计信息").text_sm().font_medium().muted();
                info_row(ui, "浏览次数", &views_label);
                info_row(ui, "收藏次数", &favorites_label);
                if !created_at.trim().is_empty() {
                    info_row(ui, "添加时间", created_at);
                }
                info_row(ui, "壁纸 ID", id);

                ui.separator();
                if !uploader.trim().is_empty() {
                    ui.row().w_fill().gap(8).items_center().children(|ui| {
                        ui.text("上传者").text_sm().muted();
                        ui.spacer();
                        if ui
                            .button(format!("@{uploader}"))
                            .icon(IconName::User)
                            .ghost()
                            .small()
                            .clicked()
                        {
                            actions.push(Action::SearchUploader(uploader.to_string()));
                        }
                    });
                }

                ui.column().w_fill().gap(6).children(|ui| {
                    ui.text("标签").text_sm().font_medium().muted();
                    if let Some(detail) = detail {
                        if detail.tags.is_empty() {
                            ui.text("暂无标签").text_sm().muted();
                        } else {
                            ui.flow().gap(6).children(|ui| {
                                for tag in &detail.tags {
                                    if ui
                                        .button(format!("#{}", tag.name))
                                        .ghost()
                                        .small()
                                        .clicked()
                                    {
                                        actions.push(Action::SearchTag(tag.id));
                                    }
                                }
                            });
                        }
                    } else if detail_loading {
                        ui.text("正在加载标签...").text_sm().muted();
                    } else {
                        ui.text("标签暂不可用").text_sm().muted();
                    }
                });

                if !colors.is_empty() {
                    ui.column().w_fill().gap(6).children(|ui| {
                        ui.text("提取色板").text_sm().font_medium().muted();
                        ui.flow().gap(4).children(|ui| {
                            for color in colors {
                                let swatch = swatch_color(color);
                                ui.row().gap(3).items_center().children(|ui| {
                                    ui.canvas(14, 14).paint(move |p| {
                                        p.rounded(Rect::new(0.0, 0.0, 14.0, 14.0), 7.0, swatch);
                                    });
                                    if ui.button(color.clone()).ghost().small().clicked() {
                                        actions.push(Action::SearchColor(color.clone()));
                                    }
                                });
                            }
                        });
                    });
                }

                if let Some(source) = detail.and_then(|detail| detail.source.as_deref()) {
                    ui.separator();
                    if ui
                        .button("打开来源页面")
                        .icon(IconName::ExternalLink)
                        .outline()
                        .small()
                        .clicked()
                    {
                        actions.push(Action::OpenLink(source.to_string()));
                    }
                }
            });
        });
}

fn format_file_size(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    if bytes == 0 {
        "—".to_string()
    } else if bytes >= 1024 * 1024 {
        format!("{:.2} MiB", bytes as f64 / MIB)
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / KIB)
    } else {
        format!("{bytes} B")
    }
}

fn format_card_size(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    if bytes >= 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / MIB)
    } else if bytes >= 1024 {
        format!("{:.0} KiB", bytes as f64 / KIB)
    } else {
        format!("{bytes} B")
    }
}

fn format_card_views(views: u64) -> String {
    if views >= 1_000_000 {
        format!("{:.1}M", views as f64 / 1_000_000.0)
    } else if views >= 1_000 {
        format!("{:.1}k", views as f64 / 1_000.0)
    } else {
        views.to_string()
    }
}

fn format_file_type(value: &str) -> String {
    match value {
        "image/jpeg" => "JPEG".to_string(),
        "image/png" => "PNG".to_string(),
        "image/webp" => "WebP".to_string(),
        "" => "—".to_string(),
        other => other.to_string(),
    }
}

fn category_label(value: &str) -> &str {
    match value {
        "general" => "通用",
        "anime" => "动漫",
        "people" => "人物",
        "" => "—",
        other => other,
    }
}

fn purity_label(value: &str) -> &str {
    match value {
        "sfw" => "SFW",
        "sketchy" => "Sketchy",
        "" => "—",
        other => other,
    }
}

fn mockup_overlay(ui: &mut Ui<'_>) {
    let white = Color::hex(0xFFFFFF);
    ui.row()
        .absolute()
        .inset_x(18)
        .top(18)
        .h(36)
        .px(16)
        .gap(14)
        .bg(Color::hex(0x000000).alpha(0.48))
        .border(1, white.alpha(0.16))
        .rounded_full()
        .children(|ui| {
            ui.text("流光桌面").font_semibold().text_color(white);
            ui.text("访达   文件   窗口")
                .text_sm()
                .text_color(white.alpha(0.75));
            ui.spacer();
            ui.text("100%   Wi-Fi   09:41 周三")
                .text_sm()
                .mono()
                .text_color(white.alpha(0.82));
        });
    ui.column()
        .absolute()
        .inset(0)
        .center()
        .gap(6)
        .children(|ui| {
            ui.text("09:41")
                .text_size(72)
                .font_light()
                .text_color(white);
            ui.text("10月29日 星期三 · 晴 21°C")
                .text_color(white.alpha(0.82));
        });
    ui.row()
        .absolute()
        .inset_x(0)
        .bottom(16)
        .justify_center()
        .gap(10)
        .children(|ui| {
            for label in ["图片", "网络", "音乐", "设置", "壁纸", "消息"] {
                ui.badge(label);
            }
        });
}

fn info_row(ui: &mut Ui<'_>, label: &str, value: &str) {
    ui.row().w_fill().justify_between().gap(16).children(|ui| {
        ui.text(label).text_sm().muted();
        ui.text(value).text_sm().font_medium();
    });
}

fn listing_icon(kind: ListingKind) -> IconName {
    match kind {
        ListingKind::Latest => IconName::Home,
        ListingKind::Top => IconName::Zap,
        ListingKind::Hot => IconName::Flame,
        ListingKind::Random => IconName::Shuffle,
    }
}

fn sidebar_width(window_width: f32) -> f32 {
    if window_width < 960.0 {
        188.0
    } else if window_width < 1180.0 {
        204.0
    } else {
        220.0
    }
}

fn shortcut_hint(ui: &mut Ui<'_>, label: &str, keys: &str) {
    ui.row()
        .w_fill()
        .justify_between()
        .items_center()
        .children(|ui| {
            ui.text(label).text_sm().muted();
            ui.badge(keys);
        });
}

fn preset_button(ui: &mut Ui<'_>, label: &str, selected: bool) -> bool {
    let button = ui.button(label).small();
    let button = if selected {
        button.outline()
    } else {
        button.ghost()
    };
    button.clicked()
}

fn swatch_color(value: &str) -> Color {
    let digits = value.trim().trim_start_matches('#');
    let rgb = match digits.len() {
        3 => u32::from_str_radix(digits, 16).ok().map(|value| {
            let red = (value >> 8) & 0xF;
            let green = (value >> 4) & 0xF;
            let blue = value & 0xF;
            (red * 0x11) << 16 | (green * 0x11) << 8 | (blue * 0x11)
        }),
        6 => u32::from_str_radix(digits, 16).ok(),
        _ => None,
    };
    rgb.map(Color::hex).unwrap_or_else(|| Color::hex(0x7A8599))
}
