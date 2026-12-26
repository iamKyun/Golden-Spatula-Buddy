<p align="center">
  <img src="src-tauri/icons/icon.png" width="84" alt="弈刻金铲图标">
</p>
<h1 align="center">弈刻 · Yike</h1>
<p align="center">金铲铲之战 PC 阵容助手 · 本地读盘、玩法查询与实时对局教练</p>
<p align="center">
  <a href="https://github.com/iamKyun/jcchelper/releases/latest">下载 Windows x64 便携版</a> ·
  <a href="使用说明.md">使用说明</a> ·
  <a href="docs/DEVELOPMENT.md">开发与测试</a> ·
  <a href="CHANGELOG.md">更新记录</a>
</p>

## 第一次使用

1. 在 [Releases](https://github.com/iamKyun/jcchelper/releases) 下载文件名包含 `Windows-x64` 的 ZIP，完整解压到可写目录。双击 `Yike.exe`，等待首次联网同步完成。
2. 在金铲铲之战 PC 版的备战阶段展开左侧羁绊栏，点击弈刻左上的播放图标。也可以复制完整棋盘截图，点击剪贴板图标做一次本地分析。
3. 在中间查看推荐。点阵容看运营和站位，点英雄头像看出装，点双页图标复制阵容码。在游戏内粘贴导入。

**运行环境**为 Windows x64、WebView2 和简体中文 OCR。针对游戏画面 2560 × 1440 适配，助手窗口不必全屏。独占全屏下如无法捕获或显示置顶窗，可尝试无边框全屏。

## 对局中看哪里

| 区域 | 能做什么 |
| --- | --- |
| 左侧棋盘 | 核对持有弈子、羁绊和商店，修正经济或外观识别。头像角标用于增删 |
| 中间玩法 | 按当前棋盘匹配阵容，查看各人口过渡、站位、强化与解锁条件。返回列表后保留筛选 |
| 英雄资料 | 对照阵容专属出装、版本常用装备、合成配方和样本表现 |
| 右侧教练 | 按回合查看本地建议、预算和 AI 分析。图钉可把教练单独置顶 |
| 右上角齿轮 | 调整主题、识别间隔、自动小窗、AI 接口，更新阵容或查知识库 |

悬停图标或用 Tab 聚焦即可查看提示。默认每 2 秒识别一次，游戏帧率优先时可改为 3 秒或 5 秒。识别结果可能受遮挡、特效和客户端布局变化影响。

## AI 与数据

**无需 API Key 即可使用本地推荐。** 在「设置 → AI 教练」填写 OpenAI 兼容接口、模型名和密钥，测试后勾选实时 AI 并保存。测试连接和实时分析可能产生费用。默认每次分析至少间隔 12 秒，每局上限 60 个模型请求。

- 实时识别得到有效棋盘后，教练会按局势变化主动分析。截图导入与单帧识别只做本地预览。
- 启用 AI 后，所填服务商会收到局势文字和相关资料。原始截图、外观向量和对手昵称不随请求发送。密钥由 Windows 当前账户加密保存。
- [DataJ 阵容榜](https://www.dataj.cc/comp)提供阵容、统计和过渡样本，[英雄榜](https://www.dataj.cc/hero)提供版本装备数据。[铲研所](https://github.com/sereinibex/jcc-lab)补充相近打法。玩法页会标出弈刻推算和对局样本。
- 冷启动需要网络。以后启动时，缓存达到 4 小时会检查更新。可随时在「设置 → 数据与知识库」点刷新图标。数据与软件更新分开，客户端下载新版请看 Releases。

## 构建与维护

Windows 上准备好 Rust MSVC、Visual Studio C++ 工具和 Windows SDK、Node.js 22、PowerShell 7 后，在仓库根目录运行以下命令。

```powershell
./build-rust.ps1 -CheckOnly
./build-rust.ps1 -Test -Package
```

可执行文件位于 `Yike/Yike.exe`，发布包和 SHA-256 校验文件位于 `dist/`。运行时自动生成的数据目录不入库。

| 文档 | 内容 |
| --- | --- |
| [使用说明](使用说明.md) | 读盘、教练、出装和日常操作 |
| [开发与测试](docs/DEVELOPMENT.md) | 环境、构建命令、测试数据、发布流程 |
| [架构与赛季维护](docs/MAINTENANCE.md) | 模块分工、数据同步、识别和 AI 故障排查 |
| [AGENTS.md](AGENTS.md) | 代码入口、产品行为、验证与发布约定 |
| [参与维护](CONTRIBUTING.md) | 反馈问题、提交改动、隐私检查 |
| [第三方说明](docs/THIRD_PARTY.md) | 程序依赖、模型及数据来源 |

弈刻是非官方辅助工具，仅读取游戏窗口或用户主动导入的截图。程序不会代为点击游戏、买牌或读取游戏内存。实战建议仅供参考。

弈刻自有代码及文档采用 [MIT 许可证](LICENSE)。模型、第三方依赖、游戏素材与外部数据各自适用原有许可或使用条件。
