# 参与维护

## 报告问题

用 [Issues](https://github.com/iamKyun/Golden-Spatula-Buddy/issues/new/choose) 说明版本、操作步骤、预期结果和实际现象。读盘问题请补充游戏分辨率、窗口模式、显示缩放和发生阶段。能用「读到 47 金，实际 41 金」描述时，优先用文字。

GitHub 上的反馈对所有人可见。请遮挡玩家昵称、UID 和个人路径，不要上传 API Key、请求头、完整日志、profile、webview 或数据库。遇到密钥泄露应先在服务商控制台撤销和更换。

## 提交改动

1. 从 main 建立分支，尽量让一个 PR 处理一个问题。先阅读[维护约定](AGENTS.md)、[开发与测试](docs/DEVELOPMENT.md)和[维护指南](docs/MAINTENANCE.md)。
2. 修改前端时保留图标的中文提示和可访问名称。改数据解析时加上缺失值、版本不符和断网的测试。改 AI 时使用合成棋盘或回环服务。
3. 在 Windows 执行 `./tools/build-rust.ps1 -CheckOnly`，在 PR 中列明测试范围。画面识别、模拟窗口和真实游戏验证分别说明。
4. 用 `git diff --cached --check` 和 `git diff --cached --name-only` 核对改动范围。不要提交构建目录、缓存、个人配置或未授权素材。

提交的自有代码按仓库 [MIT 许可](LICENSE) 分发。涉及第三方依赖时请同时说明来源与许可。
