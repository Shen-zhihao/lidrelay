# 参与续行开发

需要 Apple 芯片 Mac、macOS 26 或更新版本，以及 Xcode 26 或更新版本。

```bash
brew install xcodegen swiftlint
xcodegen generate
xcodebuild -project LidRelay.xcodeproj -scheme LidRelay -configuration Debug build
```

`LidRelay.xcodeproj` 由 `project.yml` 生成。更新项目配置后重新运行 `xcodegen generate`。

## 提交改动

- 从 `main` 创建分支，让每个拉取请求只处理一项改动。
- 提交前运行 `swiftlint` 和 `Scripts/coverage-gate.sh`。逻辑文件须达到 100% 行覆盖率，界面和系统接口包装的豁免清单位于 [Scripts/coverage_check.py](Scripts/coverage_check.py)。
- Swift 文件最多 500 行。遵循所在目录已有的组织和命名方式。
- 涉及用户体验的改动请更新 [CHANGELOG.md](CHANGELOG.md) 的「未发布」部分。

普通问题请使用 GitHub Issue 模板。涉及安全的问题按 [安全政策](SECURITY.md) 私下报告。贡献内容遵循项目的 [MIT 许可证](LICENSE)。
