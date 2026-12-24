#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::ffi::OsString;

use cpui::{App, AppControl, Bitmap, Frame, Locale, Options, Rect, Shortcut, Ui, Waker, Window};
use cpui_desktop::{
    Acquired, Event, GlobalShortcuts, SingleInstance, Tray, TrayEvent, TrayItem, TrayMenu,
};
use wallhaven_core::Config;
use wallhaven_ui::{WallhavenApp, APP_ID, INSTANCE_ID};

const WINDOW_TITLE: &str = "Wallhaven";
const GLOBAL_SHORTCUT: &str = "mod-shift-space";
const TRAY_ICON: &[u8] = include_bytes!("../assets/icons/128x128.png");

struct WallhavenDesktop {
    app: WallhavenApp,
    main_options: Options,
    instance: Option<SingleInstance>,
    shortcuts: Option<GlobalShortcuts>,
    tray: Option<Tray>,
    tray_initialized: bool,
    pending_args: Vec<OsString>,
    pending_open_settings: bool,
}

impl WallhavenDesktop {
    fn new(
        app: WallhavenApp,
        main_options: Options,
        instance: Option<SingleInstance>,
        shortcuts: Option<GlobalShortcuts>,
    ) -> Self {
        Self {
            app,
            main_options,
            instance,
            shortcuts,
            tray: None,
            tray_initialized: false,
            pending_args: std::env::args_os().skip(1).collect(),
            pending_open_settings: false,
        }
    }

    fn show_main(&mut self, app: &mut AppControl<'_>, token: Option<&str>) {
        if !app.windows().contains(&Window::MAIN) {
            app.open_window(Window::MAIN, self.main_options.clone());
        }
        app.focus_window_with_token(Window::MAIN, token);
    }

    fn process_arguments(&mut self, args: impl IntoIterator<Item = OsString>, waker: Waker) {
        for argument in args {
            self.app
                .activate(&argument.to_string_lossy(), waker.clone());
        }
    }

    fn setup_tray(&mut self, app: &mut AppControl<'_>) {
        if self.tray_initialized {
            return;
        }
        self.tray_initialized = true;
        let Ok(icon) = Bitmap::from_png(TRAY_ICON) else {
            eprintln!("托盘图标解码失败，将不显示托盘图标");
            return;
        };
        match Tray::new(APP_ID, &icon) {
            Ok(tray) => {
                tray.wake_with(app.waker());
                tray.set_tooltip("Wallhaven 壁纸下载器");
                tray.set_menu(&tray_menu());
                self.tray = Some(tray);
            }
            Err(error) => eprintln!("系统托盘不可用：{error}"),
        }
    }

    fn handle_tray_events(&mut self, app: &mut AppControl<'_>) {
        let events: Vec<TrayEvent> = self.tray.iter().flat_map(Tray::events).collect();
        for event in events {
            match event {
                TrayEvent::Clicked => self.show_main(app, None),
                TrayEvent::Menu(id) if id == "open" => self.show_main(app, None),
                TrayEvent::Menu(id) if id == "settings" => {
                    self.show_main(app, None);
                    self.pending_open_settings = true;
                }
                TrayEvent::Menu(id) if id == "quit" => {
                    app.quit();
                    return;
                }
                _ => {}
            }
        }
    }

    fn handle_shortcut_events(&mut self, app: &mut AppControl<'_>) {
        let Some(shortcuts) = &self.shortcuts else {
            return;
        };
        shortcuts.wake_with(app.waker());
        let events: Vec<Event> = shortcuts.events().collect();
        for event in events {
            match event {
                Event::Pressed(_) => self.show_main(app, None),
                Event::Rejected(shortcut) => eprintln!("桌面拒绝了全局快捷键：{shortcut}"),
                _ => {}
            }
        }
    }

    fn handle_activations(&mut self, app: &mut AppControl<'_>, waker: &Waker) {
        let Some(instance) = &self.instance else {
            return;
        };
        instance.wake_with(app.waker());
        let activations: Vec<_> = instance.activations().collect();
        for activation in activations {
            self.process_arguments(activation.args().iter().cloned(), waker.clone());
            self.show_main(app, activation.activation_token());
        }
    }
}

impl App for WallhavenDesktop {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if self.pending_open_settings && ui.window() == Window::MAIN {
            self.pending_open_settings = false;
            self.app.open_settings(ui);
        }
        self.app.ui(ui);
    }

    fn paint(&mut self, tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        self.app.paint(tag, frame, rect);
    }

    fn close_requested(&mut self, window: Window) -> bool {
        self.app.close_requested(window)
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        let waker = app.waker();
        self.setup_tray(app);

        if self.tray.is_none() && app.windows().is_empty() {
            app.quit();
            return;
        }

        let initial_args = std::mem::take(&mut self.pending_args);
        if !initial_args.is_empty() {
            self.process_arguments(initial_args, waker.clone());
        }
        self.handle_activations(app, &waker);
        if app.reopened() {
            self.show_main(app, None);
        }
        self.handle_shortcut_events(app);
        self.handle_tray_events(app);

        if self.tray.is_none() && !app.windows().contains(&Window::MAIN) {
            app.quit();
        }
    }
}

fn tray_menu() -> TrayMenu {
    TrayMenu::new()
        .item(TrayItem::new("open", "显示主窗口"))
        .item(TrayItem::new("settings", "应用设置…"))
        .separator()
        .item(TrayItem::new("quit", "退出 Wallhaven"))
}

fn main_options(config: &Config) -> Options {
    let (light, dark) = wallhaven_ui::themes();
    let mut options = Options::new(WINDOW_TITLE)
        .size(1280, 820)
        .min_size(720, 560)
        .appearance(wallhaven_ui::appearance(config.theme))
        .themes(light, dark)
        .locale(Locale::zh_cn())
        .app_id(APP_ID);
    if let Ok(icon) = Bitmap::from_png(include_bytes!("../assets/icons/128x128.png")) {
        options = options.icon(icon);
    }
    options
}

fn main() -> Result<(), cpui::Error> {
    let instance = match SingleInstance::acquire(INSTANCE_ID) {
        Ok(Acquired::Held(instance)) => Some(instance),
        Ok(Acquired::Forwarded) => return Ok(()),
        Err(error) => {
            eprintln!("无法检查已有实例，将继续运行：{error}");
            None
        }
    };
    let config = wallhaven_core::config::load().unwrap_or_else(|error| {
        eprintln!("加载配置失败，使用默认配置: {error}");
        wallhaven_core::config::default_config()
    });
    let shortcuts = match GlobalShortcuts::new(APP_ID) {
        Ok(shortcuts) => {
            let summon = Shortcut::parse(GLOBAL_SHORTCUT).expect("有效的全局快捷键");
            match shortcuts.register(summon, "显示 Wallhaven 主窗口") {
                Ok(()) => Some(shortcuts),
                Err(error) => {
                    eprintln!("无法注册全局快捷键 {summon}：{error}");
                    None
                }
            }
        }
        Err(error) => {
            eprintln!("全局快捷键不可用：{error}");
            None
        }
    };
    let options = main_options(&config);
    let app = WallhavenDesktop::new(
        WallhavenApp::new(config),
        options.clone(),
        instance,
        shortcuts,
    );
    cpui::run(options, app)
}
