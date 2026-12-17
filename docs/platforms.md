# 跨平台构建与运行

码表基于 **Tauri 2**，核心逻辑跨平台；菜单栏托盘以 **macOS** 为一等公民。安装包由 [`.github/workflows/release.yml`](../.github/workflows/release.yml) 在 GitHub Actions 上打好，挂到 [Releases](https://github.com/qqzhangyanhua/mabiao/releases)。

## 支持矩阵

| 平台 | GitHub 打包 | 菜单栏托盘 | 说明 |
|------|-------------|------------|------|
| macOS Apple Silicon / Intel | ✅ `.dmg` | ✅ | 关闭窗口后托盘继续刷新今日花费；主窗口启用 Overlay 透明标题栏融合侧栏顶部；未签名，需右键打开 |
| Linux x64 | ✅ `.deb` / AppImage / `.rpm` | ⚠️ 状态栏菜单 | 左键回退为状态栏菜单，不弹悬浮窗。CI 装 `webkit2gtk`。未在本机桌面验证 |
| Windows x64 | ✅ NSIS `.exe` / MSI | ✅ 任务栏托盘 | 左键按任务栏边定位悬浮窗；用 32×32 图标且不当成模板。再次打开会取消最小化、聚焦，并短暂置顶再放下。未在本机桌面验证 |
| Linux ARM | ❌ 未纳入矩阵 | ⚠️ | 公开仓库可用 `ubuntu-22.04-arm`，需要时再加 |

官方额度的凭证都是读各客户端本机已有的登录态，跨平台可用；Antigravity 的 `go-keyring` 系统凭据在 macOS 走登录钥匙串（`gemini` / `antigravity` 及 `agy 1.5.30+` unified 槽位 `antigravity-unified`）、Linux 走 `secret-tool`（需 `libsecret-tools` 与解锁桌面密钥环）、Windows 走 Credential Manager（`gemini:antigravity` / `gemini:antigravity-unified`），显式切号写入后执行回读校验并在三个平台同步更新已存在的 `~/.gemini/jetski-standalone-oauth-token` / `~/.gemini/antigravity-cli/antigravity-oauth-token` / `~/.gemini/antigravity-cli/antigravity-oauth-token-unified` 本地回退文件，最后回落到只读 `state.vscdb`。Claude Code 在 macOS 上显式切号时除写 `.credentials.json` 外，也会同步更新 `Claude Code-credentials`（或自定义 `CLAUDE_CONFIG_DIR` 对应的哈希服务名）钥匙串条目。其余本机文件摄取不受影响。

## macOS（推荐）

```bash
pnpm install
pnpm tauri dev      # 开发
pnpm tauri build    # 发布 .app
```

## Linux

依赖（与 CI 一致，Debian/Ubuntu 示例）：

```bash
sudo apt-get install -y \
  libwebkit2gtk-4.1-dev libgtk-3-dev \
  libayatana-appindicator3-dev librsvg2-dev patchelf \
  xdg-utils libfuse2
```

```bash
pnpm install
pnpm tauri build
```

产物格式取决于 Tauri bundle 配置（`.deb` / AppImage 等）。**托盘**：左键打开状态栏菜单（`show_menu_on_left_click`），不走 Windows 那种悬浮窗。未在本机桌面验证。

## Windows

需安装 [Tauri 前置依赖](https://v2.tauri.app/start/prerequisites/)（WebView2、VS Build Tools 等）。

```bash
pnpm install
pnpm tauri build
```

`main.rs` 在 release 下使用 `windows_subsystem = "windows"` 隐藏控制台窗口。没有 macOS 的 `Reopen`。任务栏图标左键按图标相对工作区的位置（上、下、左、右）摆悬浮窗。图标来自 `icons/32x32.png`，并关掉 template，避免被画成单色蒙版。窗口被关掉后再开，会先恢复上次的尺寸和位置；若这块区域已经不在任何显示器上，就回到主屏可见区域。已经在运行时再启动，会把原来的主窗口取消最小化并聚焦。

## GitHub Actions 打包

工作流：`.github/workflows/release.yml`。先复用 CI 的检查（lint、前端测试、build、cargo fmt/clippy/test、依赖审计），通过后再建一个 draft Release，再让四个平台的 `tauri-apps/tauri-action@v1` 往同一个 Release 上传，避免矩阵并行拆成两个 draft。

**触发**

1. 把 `package.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml` 的 `version` 改成同一号（例如 `0.1.3`）
2. 推送 tag：`git tag v0.1.3 && git push origin v0.1.3`
3. 或在 GitHub **Actions → Release → Run workflow** 手动跑（会按配置里的 version 建 `v__VERSION__` tag）

产物写入 **draft** Release「码表 vX.Y.Z」，同时上传 Actions artifact（保留 14 天）。核对 dmg / deb / exe 无误后再在 Releases 页点 Publish。

**仓库设置**

- Settings → Actions → General → Workflow permissions → **Read and write permissions**（否则 `tauri-action` 无法建 Release）
- 当前**不要求** Apple / Windows 签名 secret；需要公证时再补 `APPLE_*` / 证书类环境变量
- 更新清单只在配置了 `TAURI_SIGNING_PRIVATE_KEY` 时产出。密码用 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`（可空）。没配私钥时发版检查保持通过，`includeUpdaterJson` 仍是 `false`，不内置 updater 插件。配了私钥后，工作流对安装包跑 `tauri signer sign`，再上传带 sha256 的 `latest.json`
- 打 `v*` 标签时，每个平台额外上传 `mabiao-<平台>` 与 `mabiao-quota-<平台>`（Windows 带 `.exe`），作为 CLI 入口
- 同一条标签流水线构建并推送 `ghcr.io/<owner>/mabiao-server`，架构 `linux/amd64` 与 `linux/arm64`，标签是不带 `v` 的版本号和 `latest`

**本机对照**

```bash
pnpm install
pnpm tauri build
# macOS 指定架构：
pnpm tauri build -- --target aarch64-apple-darwin
pnpm tauri build -- --target x86_64-apple-darwin
```

## 报告剪贴板与导出

周期报告（周报 / 月报 / 年报 / 自选区间，含故事流单卡、浓缩长图、简版单图与经典海报）首选写入系统剪贴板；用户显式「另存 PNG」、卡片墙批量 PNG 目录导出与纯矢量 `.svg` 导出走 ADR 0010 / 0032 / 0039 白名单入口，不在后台自动落盘。剪贴板路径：webview 用 `modern-screenshot` 的 `foreignObject` 截成 PNG → Rust 解码为未预乘 RGBA → `arboard` 写入。不要把 PNG 字节直接塞进剪贴板。

| 平台 | 写入形态 | 已知差异 |
|------|----------|----------|
| macOS | NSPasteboard TIFF（arboard 把 RGBA 再编码） | 本机 `cargo test macos_clipboard_roundtrip -- --ignored` 已把 1×1 红像素写进剪贴板并读回。未在 Tauri 窗口里粘贴到聊天应用。个别只认 `public.png` 的应用可能贴不上 |
| Windows | `CF_DIB` | 未在本机验证。圆角透明通道在 DIB 上可能被铺成不透明底 |
| Linux | X11 选区 / Wayland `wlr-data-control` | 未在本机验证。X11 必须在应用运行期间保持 `Clipboard` 实例，关闭应用后若没有剪贴板管理器，选区会丢。没有 `wlr-data-control` 的 Wayland 会话可能写失败 |

写入失败时，Rust 返回稳定中文键「写入剪贴板失败，请改用「另存 PNG」」。界面把它译成当前语言，并让用户改用已有的「另存 PNG」。解码失败仍显示原来的解码错误。

CI 不测截图与剪贴板 I/O（见 ADR 0015）。

## 会话终端恢复

对话详情支持在设置页选定的终端模拟器中一键恢复会话，偏好保存在应用数据目录的 `terminal_prefs.json`（不进备份），参数构造与复制命令共用 `Source::resume_template()` 与 Codex 供应商只读自愈逻辑。

| 平台 | 支持终端 | 拉起方式与已知差异 |
|------|----------|--------------------|
| macOS | Terminal / iTerm2 / Ghostty / Warp / WezTerm / Kitty / Alacritty | Terminal 与 iTerm2 走 `osascript` 静态脚本 `on run argv` 传参；Ghostty / WezTerm / Kitty / Alacritty 走 `open -na <App> --args ...` 加 `/bin/zsh -lc 'exec "$@"' _ ...`；Warp 不支持 CLI 直接执行命令，改为 `warp://action/new_tab?path=` 打开目录并自动复制恢复命令到剪贴板 |
| Windows | Windows Terminal / PowerShell / cmd | 原生会话经 PowerShell 单引号字面量与无 `=` 填充 UTF-16LE `-EncodedCommand`（`wt.exe` / `cmd.exe`）规避 metacharacter 注入，控制台进程以 `CREATE_NEW_CONSOLE` 启动；WSL 会话（UNC `cwd` 或 WSL 源文件 + POSIX `cwd`）自动通过 `wsl.exe -d <distro> --exec /bin/sh -lc ...` 透传并在 `wt.exe` 中对 `;` 做 `\;` 转义。未在本机桌面验证 |
| Linux | GNOME Terminal / Konsole / Xfce Terminal / Ghostty / WezTerm / Kitty / Alacritty / Foot / Tilix / XTerm | 按各终端参数规范通过 `/bin/sh -lc 'exec "$@"' _`（XTerm 用 `cd -- "$1" && shift && exec "$@"`，Tilix `-e` 双层 POSIX 单引号转义）传参。未在本机桌面验证 |

## 开发约定

- 包管理：**pnpm**（`tauri.conf.json` 的 `beforeDevCommand` / `beforeBuildCommand` 亦使用 `pnpm run`）
- 新增平台相关 UI 时，用 `#[cfg(target_os = "...")]` 隔离，并在本文件更新支持矩阵
- Cloud Agent / CI 详见根目录 `AGENTS.md`；Cloud 上不要跑 `pnpm tauri build` / Release 工作流
