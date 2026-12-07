# 续行（LidRelay）

续行是一个 macOS 菜单栏工具。它能让 MacBook 在合盖后保持唤醒，让已经在本机运行的 Codex、构建和下载任务继续执行。

## 合盖后继续跑 Codex

1. 启动 Codex 任务。点开菜单栏的续行图标，选好保活时长，再点面板中央的图标开始保活。
2. 打开「合盖后保持唤醒」。首次使用时，按提示打开「系统设置 → 通用 → 登录项与扩展」，允许续行（LidRelay）的后台项目。
3. 合盖前可运行 `pmset -g | grep SleepDisabled`。看到 `SleepDisabled` 为 `1`，表示合盖保活已生效。
4. 任务完成后，结束保活会话或关闭「合盖后保持唤醒」，Mac 会恢复正常的睡眠行为。

合盖保活仅在会话期间生效。macOS 报告温度过高，或使用电池时电量低于 20%，续行会暂停合盖保活。合盖保活期间请把 Mac 放在通风处。如果此前用过其他合盖保活工具，请先结束那些工具的保活会话。

## 功能

- 预设时长覆盖 5 分钟到 12 小时，也可输入自定义时长或选择不限时。
- 可单独设置屏幕常亮，或立即关闭屏幕并让 Mac 继续运行。
- 支持菜单栏倒计时、全局快捷键、登录时启动和低电量结束会话。

## 安装与构建

需要 Apple 芯片 Mac 和 macOS 26（Tahoe）或更新版本。签名安装包发布后可在 [GitHub 发行版](https://github.com/Shen-zhihao/lidrelay/releases) 下载，解压后将 `LidRelay.app` 移到「应用程序」。

从源码构建需要 Xcode 26 或更新版本。`LidRelay.xcodeproj` 由 `project.yml` 生成，修改项目配置后重新运行 `xcodegen generate`。

```bash
brew install xcodegen swiftlint
xcodegen generate
xcodebuild -project LidRelay.xcodeproj -scheme LidRelay -configuration Release \
  -derivedDataPath .build/local build
open .build/local/Build/Products/Release/LidRelay.app
```

以上命令生成临时签名的构建，可用来测试菜单栏功能。合盖保活需要应用和后台辅助程序使用同一 Apple 团队的证书签名，并由用户在系统设置中授权。具备 Developer ID 证书时，可用 `TEAM_ID=你的团队ID SIGN_ONLY=1 Scripts/release.sh` 生成并检查本机签名构建。

日常开发可以将构建命令中的 `-configuration Release` 改为 `-configuration Debug`。

## 测试

```bash
xcodegen generate
xcodebuild -project LidRelay.xcodeproj -scheme LidRelay -destination 'platform=macOS' test
Scripts/coverage-gate.sh
```

覆盖率检查要求业务逻辑文件达到 100% 行覆盖率。视图和系统接口包装的豁免清单位于 [Scripts/coverage_check.py](Scripts/coverage_check.py)。

## 发布

更新 `project.yml` 的版本与构建号，然后用自己的 Developer ID 证书及公证凭据运行 `TEAM_ID=你的团队ID Scripts/release.sh`。脚本将签名、公证后的 ZIP 写入 `dist/`，可上传到对应版本的 GitHub 发行版。公证凭据的配置方式见 [Scripts/release.sh](Scripts/release.sh)。

源码构建默认关闭自动更新。发布时如需启用，用 Sparkle 的 `generate_keys --account lidrelay` 在钥匙串中准备签名密钥，将对应公钥通过 `SPARKLE_PUBLIC_KEY` 传给发布脚本。发行版可下载后，再把生成的 `appcast.xml` 提交到 `main`。

## 合盖保活原理

菜单栏会话通过 macOS 电源断言阻止空闲休眠。MacBook 合盖时，授权后的后台程序会临时禁用系统睡眠。应用和后台程序会校验对方的签名身份。保活结束后，后台程序恢复休眠设置。应用退出、崩溃和辅助程序重启时也会触发恢复。

## 参与贡献

- 从 `main` 创建分支，让每个拉取请求只处理一项改动。
- 提交前运行 `swiftlint` 和 `Scripts/coverage-gate.sh`。
- Swift 文件最多 500 行。遵循所在目录已有的组织和命名方式。
- 涉及用户体验的改动请补充[未发布记录](#未发布)。

普通问题请使用 GitHub Issue 模板。请通过私密渠道报告安全问题。[安全政策](.github/SECURITY.md) · [行为准则](.github/CODE_OF_CONDUCT.md)

## 更新记录

### 未发布

- 更新续行的应用图标，面板中央图标随三种菜单栏样式同步切换。
- 将应用改名为续行（LidRelay），提供简体中文界面和使用文档。
- 使用独立的应用和合盖辅助程序标识，保留定时保活、关屏保活和合盖保活。
- 将反馈入口迁到本项目的 GitHub 仓库，自动更新可在签名发布时启用。

## 开源许可

本项目及贡献内容均按 MIT 许可证发布。[MIT 许可证](LICENSE)
