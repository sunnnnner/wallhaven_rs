# Wallhaven 壁纸下载器

使用 Rust 与 [CPUI](https://github.com/DEEIX-AI/cpui) 构建的原生 Wallhaven 壁纸浏览与下载工具。界面由 Rust 直接绘制，不依赖 Tauri、WebView、浏览器、Node.js 或 GPU。

支持：

- 最新、排行榜、热门、随机壁纸浏览
- 关键词搜索：`+tag`、`-tag`、`@上传者`、`id:标签ID`、`like:壁纸ID`、`type:png/jpg`
- 高级筛选：类型、SFW/Sketchy、排序、榜单时间范围、最低/精确分辨率、画幅比例、颜色
- 公开 API v1 搜索与壁纸详情，API 不可用时自动回退到公开网页解析
- 本地收藏、浏览历史与最多 20 个已保存搜索条件
- 虚拟化网格、分页加载、缩略图并发加载与失败重试
- 沉浸式大图预览、壁纸元数据/标签/色板/上传者/相似搜索入口及适应、填充、拉伸、缩小显示模式
- 单张下载、可配置并发批量下载、流式落盘、取消排队任务、失败项重新选中、命名规则、跳过已存在文件、下载后打开目录与完成提示
- 预览页本地裁切/等比缩放导出 PNG，支持常用分辨率预设与自定义尺寸
- 复制/打开 Wallhaven 页面与原图链接、设为桌面壁纸
- 自定义下载目录、HTTP/HTTPS/SOCKS5 代理配置与连通性测试
- 浅色、深色、跟随系统主题，以及持久化原生设置窗口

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
- `crates/wallhaven-core`：壁纸模型与查询参数、配置与本地资料库读写、HTTP 客户端、页面解析、下载与代理验证，不依赖 CPUI。

核心约束是 `wallhaven-ui -> wallhaven-core`，且 `wallhaven-core` 不依赖 CPUI；`wallhaven_rs` 只负责加载配置并启动界面，平台壁纸能力集中在界面层。

## 持续集成

- `.github/workflows/ci.yml` 在推送和 PR 上执行格式检查、依赖边界检查、Clippy、测试与 macOS/Windows/Linux 构建。
- `.github/workflows/release.yml` 在 `v*` 标签上构建四个桌面目标，生成 `.tar.gz`/`.zip` 归档并发布到 GitHub Release。

## 配置

配置文件位于系统配置目录下的 `config.toml`，旧版本配置会自动补齐新增字段默认值。当前会持久化：

- 下载目录、代理、主题、缩略图尺寸、详情侧栏宽度
- 分辨率/文件大小/浏览次数卡片信息开关
- 文件命名规则、自定义前缀、下载后打开目录
- 并发下载数、自动跳过已存在文件、下载完成提示

本地收藏、浏览历史和已保存搜索条件保存在系统配置目录下的 `wallhaven-library.json`，不会上传到任何服务；浏览历史最多保留 200 条。

## 平台

- 桌面端支持 macOS 13+、Windows 10+、Linux（glibc 2.28+）。
- Linux 运行需要 X11/Wayland、xkbcommon、fontconfig 与中文字体。
- 设置桌面壁纸能力面向 macOS、Windows 与 Linux。

## 当前范围

客户端只使用未登录可访问的公开能力（SFW / Sketchy），不包含登录、上传、私有收藏集、账号设置写入和 NSFW 内容。公开 API 调用限制为每分钟 45 次，客户端会主动节流；随机列表使用服务端返回的 `seed` 继续分页。
