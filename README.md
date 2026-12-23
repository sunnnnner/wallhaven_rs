# Wallhaven 壁纸下载器

使用 Rust 与 [CPUI](https://github.com/DEEIX-AI/cpui) 构建的原生 Wallhaven 壁纸浏览与下载工具。界面由 Rust 直接绘制，不依赖 Tauri、WebView、浏览器、Node.js 或 GPU。

支持：

- 最新、排行榜、热门、随机壁纸浏览
- 虚拟化网格、分页加载、缩略图并发加载与失败重试
- 沉浸式大图预览及适应、填充、拉伸、缩小显示模式
- 单张下载、批量下载、复制链接、打开原图、设置为桌面壁纸
- 自定义下载目录、HTTP/HTTPS/SOCKS5 代理配置与连通性测试
- 浅色、深色、跟随系统主题，以及独立原生设置窗口

## 开发

需要最新稳定版 Rust。

```bash
cargo run -p wallhaven_rs
```

构建发布版本：

```bash
cargo build --release --locked -p wallhaven_rs
```

可使用 [cargo-packager](https://github.com/crabnebula-dev/cargo-packager) 生成安装包：

```bash
cargo install cargo-packager --locked
cargo packager --release
```

## 验证

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --locked
```

## 项目结构

工程采用 Cargo workspace 分层：

- `src/main.rs`：`wallhaven_rs` 二进制入口，只负责加载配置、配置主题并启动应用。
- `crates/wallhaven-ui`：CPUI 应用状态、窗口/列表控制、渲染与主题，不负责页面解析和配置持久化。
- `crates/wallhaven-core`：壁纸模型与查询参数、配置读写、HTTP 客户端、页面解析、下载与代理验证，不依赖 CPUI。

核心约束是 `wallhaven-ui -> wallhaven-core`，且 `wallhaven-core` 不依赖 CPUI；`wallhaven_rs` 只负责加载配置并启动界面，平台壁纸能力集中在界面层。

## 持续集成

- `.github/workflows/ci.yml` 在推送和 PR 上执行格式检查、依赖边界检查、Clippy、测试与 macOS/Windows/Linux 构建。
- `.github/workflows/release.yml` 在 `v*` 标签上构建四个桌面目标，生成 `.tar.gz`/`.zip` 归档并发布到 GitHub Release。

## 配置

配置文件位于系统配置目录下的 `config.toml`，持久化 `download_path` 与可选 `proxy`。设置页中的主题、缩略图尺寸、分辨率显示会立即作用于本次运行；命名规则、自定义前缀、并发下载数、下载去重与完成通知等选项目前保留为界面占位。

## 平台

- 桌面端支持 macOS 13+、Windows 10+、Linux（glibc 2.28+）。
- Linux 运行需要 X11/Wayland、xkbcommon、fontconfig 与中文字体。
- 设置桌面壁纸能力面向 macOS、Windows 与 Linux。

## 未实现功能

- 壁纸搜索
- 分辨率和颜色筛选
- 热门列表筛选
