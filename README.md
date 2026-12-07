# 续流（RelayNest）

续流是一个托盘保活工具。设置保活时长后，正在本机运行的 Codex、构建和下载任务可以在系统空闲时继续执行。macOS 版还支持关屏和合盖保活。

## 使用

- 在 macOS 上，点击菜单栏图标后，保活面板会在图标下方展开。点「打开续流」可进入完整窗口。其他桌面平台可通过系统托盘打开续流。
- 选择时长并开启保活。也可以在设置中指定全局快捷键。
- MacBook 上如需合盖，请在完整窗口开启「合盖后保持唤醒」。首次使用时，点击「注册后台项目」，再前往「系统设置 → 通用 → 登录项与扩展」允许续流的后台辅助程序。
- 合盖前可用 `pmset -g | grep SleepDisabled` 确认系统状态。显示 `1` 时，合盖保活已生效。结束会话或退出后，辅助程序会恢复睡眠设置。
- 保活期间请让电脑保持通风。使用电池时电量低于 20%，或 macOS 报告温度过高，合盖保活会暂停。

## 开发与打包

续流由 Tauri 2、React、TypeScript 和 Rust 构建。Rust 管理会话、托盘和设置。macOS 通过 Swift 桥接电源管理和已签名的合盖辅助程序。Windows 和 Linux 使用系统保活接口，合盖入口按平台能力显示。

需要 Rust、Node.js 22.12+、pnpm 12 和平台依赖。macOS 版需要 Xcode 26+ 构建，支持 macOS 26 及更新版本。 [Tauri 环境依赖](https://v2.tauri.app/start/prerequisites/)

```bash
pnpm install --frozen-lockfile
pnpm tauri dev
pnpm tauri build
```

打包时，macOS 辅助程序会随 `.app` 构建。验证合盖保活时，主程序与辅助程序需使用同一 Apple 团队的证书签名，并将应用安装到「应用程序」。签名打包时通过 `APPLE_SIGNING_IDENTITY` 指定签名身份。向其他用户分发时，需准备 Developer ID 和公证凭据。 [Tauri macOS 签名与公证](https://v2.tauri.app/distribute/sign/macos/)

## 测试

```bash
pnpm lint
pnpm typecheck
pnpm test
pnpm build
cargo test --locked --manifest-path src-tauri/Cargo.toml
```

macOS 原生逻辑位于 `native/macos`。使用 SwiftLint、Swift Package Manager 和 Python 3 运行原生检查。

```bash
swiftlint lint
Scripts/test-macos.sh
```

测试脚本会输出 SwiftPM 覆盖率报告路径，并要求电源监测、合盖策略和睡眠恢复相关的五个 Swift 逻辑文件达到 100% 行覆盖率。应用包中的辅助程序位置及系统授权需使用签名构建验证。若希望推送前自动运行 Swift 测试，可在当前仓库执行 `git config core.hooksPath Scripts/hooks`。

## 参与贡献

从 `main` 创建分支，提交前通过上面的验证。普通问题使用 GitHub Issue 模板，安全问题通过私密渠道报告。 [安全政策](.github/SECURITY.md) · [行为准则](.github/CODE_OF_CONDUCT.md)

## 更新记录

### 0.0.1

- 更名为续流（RelayNest），迁移到 Tauri 2，并重绘应用图标和三种托盘图标。
- 保活界面改用 React 和 TypeScript，Rust 管理计时、设置和系统托盘。
- 设置在修改后直接生效，快捷键在按回车或离开输入框时应用。

## 开源许可

本项目及贡献内容按 [MIT 许可证](LICENSE) 发布。
