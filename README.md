# 流光壁纸

使用 Rust 与 [CPUI](https://github.com/DEEIX-AI/cpui) 构建的原生壁纸浏览与下载工具，壁纸内容来自 Wallhaven。界面由 Rust 直接绘制，不依赖 Tauri、WebView、浏览器、Node.js 或 GPU。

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
- 单实例运行、系统托盘、全局快捷键与命令行 Wallhaven 链接激活

## 开发

需要最新稳定版 Rust。

```bash
cargo run -p liuguang
```

构建发布版本：

```bash
cargo build --release --locked -p liuguang
```

## 打包与分发

项目使用 [cargo-packager](https://github.com/crabnebula-dev/cargo-packager) 生成各平台安装包，配置位于 `Cargo.toml` 的 `[package.metadata.packager]`，打包前会通过 `before-packaging-command` 自动执行锁定依赖的发布构建：

```bash
cargo install cargo-packager --version 0.11.8 --locked
```

在对应平台上生成安装包：

```bash
# macOS：.app 与 .dmg
cargo packager --release -p liuguang --formats app,dmg

# Windows：NSIS 安装程序与 MSI
cargo packager --release -p liuguang --formats nsis,wix

# Linux：.deb 与 AppImage
cargo packager --release -p liuguang --formats deb,appimage
```

产物默认输出到 `target/release/`（指定 `--target` 时为 `target/<目标>/release/`），可使用 `--out-dir` 改到其他目录。交叉打包时让构建钩子使用同一目标，例如：

```bash
CARGO_BUILD_TARGET=aarch64-apple-darwin \
  cargo packager --release -p liuguang \
    --target aarch64-apple-darwin --formats dmg
```

打包配置包含：

- 产品名为「流光壁纸」，应用标识 `cn.com.rustcc`，macOS 最低系统版本 13.0，Linux Debian 包名 `liuguang-wallpaper` 及 X11/Wayland/xkbcommon/fontconfig 依赖。
- 128/256/512 PNG、`icon.icns` 与 `icon.ico` 全覆盖的应用图标，以及窗口图标、NSIS 安装器图标与中英文安装界面。
- WiX 通过 `assets/wix/zh-CN.wxl` 使用 zh-CN 语言与 936 代码页：cargo-packager 默认生成的 locale 不声明 `Codepage`，`light.exe` 会退回 1252 并拒绝中文产品名（`LGHT0311`）。
- 项目 `LICENSE` 作为安装协议文件；发布时请一并附带 CPUI 与依赖的第三方许可声明（可用 `cargo-about` 生成）。

### 签名与公证

macOS 发布包需要 Apple Developer ID Application 证书。使用本机钥匙串中的证书时，在 `[package.metadata.packager.macos]` 中添加：

```toml
signing-identity = "Developer ID Application: Example Ltd (TEAMID1234)"
```

并提供以下任意一组公证凭据：

- `APPLE_KEYCHAIN_PROFILE`
- `APPLE_API_KEY`、`APPLE_API_ISSUER`、`APPLE_API_KEY_PATH`
- `APPLE_ID`、`APPLE_PASSWORD`（App 专用密码）、`APPLE_TEAM_ID`

CI 中可配置同名 Secrets：`APPLE_SIGNING_IDENTITY`、`APPLE_CERTIFICATE`（Base64 编码的 `.p12`）、`APPLE_CERTIFICATE_PASSWORD`，以及 `APPLE_API_KEY`、`APPLE_API_ISSUER`、`APPLE_API_KEY_P8`（或 `APPLE_ID`、`APPLE_PASSWORD`、`APPLE_TEAM_ID`）。`.github/workflows/release.yml` 检测到 `APPLE_SIGNING_IDENTITY` 时会写入签名身份，由 cargo-packager 签名并公证；未配置时生成未签名包。

Windows 可在 `[package.metadata.packager.windows]` 配置 `certificate-thumbprint`、`digest-algorithm`、`timestamp-url`，或使用 `sign-command` 接入云签名/硬件令牌。

### Linux 说明

- cargo-packager 0.11.8 以可执行文件名生成 `/usr/share/applications/liuguang.desktop` 与 `hicolor` 图标；程序在 Linux 上使用 `liuguang` 作为 Wayland `app_id` 与 X11 `WM_CLASS`，与桌面条目和启动器图标一致。
- Debian 包声明 X11、Wayland、xkbcommon 与 fontconfig 运行库；CJK 字体和文件对话框所需的 `xdg-desktop-portal`（或 `zenity`/`kdialog`）由桌面环境提供。
- 预编译安装包在 Ubuntu 24.04 上构建，要求 glibc 2.39+。如需兼容更旧发行版，请参考 [CPUI 分发文档](https://cpui.io/zh-cn/guides/distribution/) 在 Debian 10 / AlmaLinux 8 或同等容器中构建。

## 桌面集成

桌面端通过 `cpui-desktop` 接入系统能力：

- **单实例**：以 `cn.com.rustcc` 作为实例标识。再次启动时参数会交给已运行实例并退出，已运行实例会恢复并聚焦主窗口；Linux Wayland 使用启动令牌把窗口提升到前台。
- **托盘**：提供「显示主窗口」「应用设置…」「退出流光壁纸」。关闭主窗口后应用留在托盘运行，在 macOS 上点击 Dock 图标也会重新打开主窗口；系统不提供托盘时，关闭主窗口即退出。
- **全局快捷键**：`Mod+Shift+Space`（macOS 为 `⌘⇧Space`，Windows/Linux 为 `Ctrl+Shift+Space`）可显示主窗口；快捷键被占用或桌面不支持时自动降级，不影响正常启动。
- **链接激活**：首次或后续启动参数中的 Wallhaven 壁纸链接会在界面中加载并打开预览。例如：

  ```bash
  liuguang https://wallhaven.cc/w/abc123
  ```

- **应用标识**：Windows 使用 `cn.com.rustcc`（与安装程序快捷方式的 AppUserModelID 一致）；Linux 使用 `liuguang`（对应生成的 `.desktop` 文件名）；macOS 使用应用包标识 `cn.com.rustcc`。

## 验证

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --locked
```

## 项目结构

工程采用 Cargo workspace 分层：

- `src/main.rs`：`liuguang` 二进制入口，加载配置并接入单实例、托盘、全局快捷键和链接激活，再启动 CPUI 应用。
- `crates/wallhaven-ui`：CPUI 应用状态、窗口/列表控制、渲染与主题，以及 Wallhaven 链接打开与预览；不负责页面解析和配置持久化。
- `crates/wallhaven-core`：壁纸模型与查询参数、链接解析、配置与本地资料库读写、HTTP 客户端、页面解析、下载与代理验证，不依赖 CPUI。

核心约束是 `wallhaven-ui -> wallhaven-core`，且 `wallhaven-core` 不依赖 CPUI；`liuguang` 负责应用入口与桌面系统集成，平台壁纸能力集中在界面层。

## 持续集成

- `.github/workflows/ci.yml` 在推送和 PR 上执行格式检查、依赖边界检查、Clippy、测试与 macOS/Windows/Linux 构建。
- `.github/workflows/release.yml` 在 `v*` 标签上校验标签与 `Cargo.toml` 版本一致，使用 cargo-packager 构建四个桌面目标的安装包并发布到 GitHub Release，同时生成 `SHA256SUMS.txt`：
  - macOS：`liuguang_<版本>_aarch64.dmg`、`liuguang_<版本>_x64.dmg`
  - Windows：`liuguang_<版本>_x64-setup.exe`（NSIS）、`liuguang_<版本>_x64_zh-CN.msi`（WiX）
  - Linux：`liuguang-wallpaper_<版本>_amd64.deb`、`liuguang_<版本>_x86_64.AppImage`
- GitHub 会过滤 Release 资产下载名中的非 ASCII 字符，因此 macOS 的 DMG 在打包后统一改成 ASCII 文件名；`SHA256SUMS.txt` 使用发布资产文件名，可在下载目录执行 `sha256sum -c SHA256SUMS.txt` 校验。
- 也可通过 `workflow_dispatch` 手动构建并下载各平台工作流产物（不创建 Release）。

## 配置

配置文件位于系统配置目录下的 `config.toml`，旧版本配置会自动补齐新增字段默认值。当前会持久化：

- 下载目录、代理、主题、缩略图尺寸、详情侧栏宽度
- 分辨率/文件大小/浏览次数卡片信息开关
- 文件命名规则、自定义前缀、下载后打开目录
- 并发下载数、自动跳过已存在文件、下载完成提示

本地收藏、浏览历史和已保存搜索条件保存在系统配置目录下的 `liuguang-library.json`，不会上传到任何服务；旧版 `wallhaven-library.json` 会被自动读取迁移；浏览历史最多保留 200 条。

## 平台

- 桌面端支持 macOS 13+、Windows 10+、Linux。CPUI 本身支持 glibc 2.28+，当前预编译 Linux 安装包在 Ubuntu 24.04 上构建，需要 glibc 2.39+。
- Linux 运行需要 X11/Wayland、xkbcommon、fontconfig 与中文字体；文件对话框优先使用桌面门户，其次 `zenity`/`kdialog`。
- 设置桌面壁纸能力面向 macOS、Windows 与 Linux。

## 当前范围

客户端只使用未登录可访问的公开能力（SFW / Sketchy），不包含登录、上传、私有收藏集、账号设置写入和 NSFW 内容。公开 API 调用限制为每分钟 45 次，客户端会主动节流；随机列表使用服务端返回的 `seed` 继续分页。
