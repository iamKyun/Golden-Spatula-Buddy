# 金铲铲搭子维护约定

适用于仓库内的源码、测试、文档和发布脚本。面向玩家的界面与文档使用简体中文。先看 `git status -sb`，保留工作区已有修改。按任务查看 [使用说明](使用说明.md)、[开发与测试](docs/DEVELOPMENT.md) 和 [架构与赛季维护](docs/MAINTENANCE.md)。

## 代码入口

| 任务 | 优先阅读 | 修改时一起检查 |
| --- | --- | --- |
| 桌面与窗口 | `src-tauri/src/desktop.rs`、`panel.rs` | `ui/app.js` 的 dispatch 消息、窗口恢复与单实例行为 |
| 局内浮层 | `overlay.rs`、`overlay/canvas.rs`、`overlay/paint.rs`、`shop.rs`、`worker.rs`、`voice.rs` | `ui/coach.js` 的目标与时效、`settings.js`、`smoke.rs` 的 2K 定位与穿透验证 |
| 画面识别 | `capture.rs`、`worker.rs`、`clipboard_image.rs`、`reader.rs` | `season_guard.rs`、`scenes.rs`、`missions.rs`、`readouts.rs`、`pieces.rs`、`appearance.rs`、`tracking.rs`、`vision.rs`、`vision_update.rs`、`symbols.rs` |
| 数据与知识库 | `data.rs`、`knowledge.rs`、`retrieval.rs` | `ui/season.js` 的任务判断、`ui/engine.js` 的数据结构和 `ui/guide.js` 的版本来源 |
| 玩法与交互 | `ui/index.html`、`app.js`、`guide.js`、`match.js`、`playbook.js`、`journal.js` | `arena.css` 与对应模块 CSS、`actions.js`、`settings.js`、`theme.js` |
| 实时 AI | `ui/coach.js`、`ui/timeline.js` | `src-tauri/src/coach.rs`、`coach/agent.rs`、`coach/tools.rs` |

表内省略的 Rust 文件路径相对 `src-tauri/src/`，前端文件相对 `ui/`。保持 Rust + Tauri 2、原生前端和 Rig 多工具架构。Tauri 直接嵌入 `ui/`。本机可能保留未跟踪的旧版 `src/`、`app/` 和 `build.ps1`，发布流程使用 `build-rust.ps1`。

## 产品行为

- **界面**　少字、图标按钮、中文悬停与键盘聚焦提示。优先复用 `Actions` 和主题变量，检查亮色与深海蓝。主题、识别偏好、AI、更新与知识库集中在设置。保持剪贴板导入，不添加示例牌局、全局快捷键或提问框。
- **玩法**　阵容详情放在主窗口中栏。首次有效实时读盘进入对局页，返回列表后同局不抢回页面。只有玩家选择才能改变本局锁定阵容。对齐中栏、侧栏和浮层的目标与强化原始位置。保留搜索、滚动和人口方案。英雄头像打开资料，角标增删弈子。分开标明本阵容出装和版本常用装备。
- **识别**　2K 指游戏客户区 2560 × 1440 的实际像素。只处理游戏窗口或用户主动导入的图片。剪贴板和显式 `--preview-stdin` 回放共用本地预览，视频遮挡重试仅限截图。未知弈子只显示待核对位置。沿用低优先级、分区缓存与帧去重，避免在读盘循环做网络请求、反复加载模型或全量刷新 UI。暂停、切窗和换局时检查旧帧是否会覆盖新状态。
- **本地模型**　训练入口在 `tools/vision/train.ps1`，详见 [训练和验证](docs/VISION.md)。样本、权重和开发依赖放在 D 盘的 `.work/`。赛季、ID、名字不匹配时停用卡名分类。定位框需独立血条验证。商店快读只调用已预热的小模型，完整推理和 OCR 补读放在低优先级读盘线程。增强模型作为独立 Vision 附件分发。`vision_update.rs` 在读盘线程外按赛季、名单和格式自动更新。对局中推迟安装。保留手动安装目录，验证压缩包、内置运行库摘要、模型与名单后才能切换。
- **局内提示**　透明窗口只跟随前台游戏客户区，不抢焦点、拦截输入或代操作。商店快读保留空位和重复牌，仅在备战按需加速，不直接触发 AI 或整盘渲染。切窗、换盘和暂停时清理浮层，商店改变要撤回旧动作。空文本不传给系统绘字接口，保留商店换帧和卡面透明区域的回归检查。跟踪推测不得写入持久校准。
- **局内判断**　识别到对手标识时隔离己方棋盘、校准、语音和 AI 请求。保留侦察来源与时效。备战席留卖必须核对身份、星级、任务与阵容。站位用游戏客户区归一坐标。概率表标明来源及适用版本，版本不匹配时不估卡池。
- **复盘**　仅保存实时对局摘要，最多 40 局。未确认名次不参与前四率。复盘与长期偏好只在本机使用，不发送对手标识、历史原文或截图。设置里的语音仅用本机语音引擎。
- **教练**　未开局保持等待。仅在实时识别有有效局势时主动分析。单帧、剪贴板和单独手动录入保持本地预览。保留按局势去重、过期取消、请求限额、工具结果校验和本地回退。不能把商店来牌当成已持有。锁定后只推荐目标及过渡需要的来牌。转阵必须有明确风险和可复用的备选，已选强化和商店预算在 Rust 端复核。侧栏、小窗和阵容列表共用买牌预算判断。金币未知或不足时不建议立即买牌。
- **赛季数据**　版本和英雄 ID 要匹配。确认赛季不符时拦截旧版推荐、浮层、教练和复盘，单个共用羁绊不能作为赛季依据。缺失或错误数据不能覆盖有效缓存。新增公告和攻略应保留来源与适用版本。右下角保留 DataJ。过渡与留牌按当前样本独立推算，分清对局样本、公开攻略和程序推算。更换资料来源时检查同补丁旧库迁移。
- **任务与羁绊**　按赛季及弈子形态匹配。上场要求排除备战席和商店，同名弈子取最高星。任务栏文字只在本机识别，校验弈子、分母和位置。区分任务栏、上次读数、棋盘估算与明确解锁，满进度不能直接放开搜牌。强化候选不能当作已选。清空和换局时同步清除读数与临时确认。检查阵容卡、详情、英雄资料与 Rig 动作校验的一致性。

## 本地开发与验证

在 Windows x64 的项目根目录使用 PowerShell 7。维护者本机开发环境和临时文件放在 D 盘，优先复用项目下的 `.work/` 工具链。公共脚本和 CI 需支持干净克隆及 PATH 上的 Rust MSVC，不能写死个人磁盘路径。

| 改动 | 建议验证 |
| --- | --- |
| 仅文档 | 核对相对链接、文件路径、命令与现有实现，运行 `git diff --check` |
| 常规代码 | `./build-rust.ps1 -CheckOnly`。评分逻辑可先运行 `node tests/coach.cjs` |
| 数据接口 | 常规检查后按需运行 `./build-rust.ps1 -SyncData -CheckOnly`，验证版本隔离及无缓存首次同步 |
| UI 或识别 | 有配套样本和交互桌面时运行 `./build-rust.ps1 -Test -Smoke`。同步更新 `src-tauri/checks/webview.js` 和 `tests/verify.cjs`，新截图名称还需登记到 `src-tauri/src/smoke.rs` |
| 发布 | 在干净工作树运行 `./build-rust.ps1 -Test -Package`。核对 `dist/` 中的 ZIP 和 SHA-256，解压至空目录验证首次启动 |

完整桌面测试依赖仓库外的图片与固定赛季资料，详见[样本准备](docs/DEVELOPMENT.md#测试范围)。报告里区分单元测试、模拟棋盘、公开画面和真实对局。缺少实战帧率数据时不要推断帧率变化。

## 隐私与发布

- 仓库公开。提交前运行 `git diff --cached --check`、`git diff --cached --name-only`。不提交密钥、用户配置、WebView 数据、原始截图、校准样本、游戏缓存、日志或第三方工作副本。
- 密钥由 Windows DPAPI 管理。模型只接收必要的局势文字与资料。测试默认用合成输入和回环服务。真实接口联调会计费，仅在维护者明确要求时单独运行。
- 使用 `tools/package.ps1` 的文件清单生成便携包。不要直接压缩运行目录。模型及第三方依赖保留原许可，见[第三方说明](docs/THIRD_PARTY.md)。
- 发布增强包时按[模型发布流程](docs/VISION.md#发布增强包)运行 `./tools/vision/train.ps1 -Python $python -VerifyOnly -PackageVision`，核对模型与赛季、原始来源、可编辑权重、许可和校验文件。只上传审核过的 ZIP 和同名 `.sha256`，训练目录、原始检查点和玩家画面不得上传。发布后用 `tools/vision/register.py` 核对回下载文件并登记 `tools/vision/index.json`，同名单的更新递增修订号。
- `README.md` 介绍项目、安装和使用方式，保留更新记录链接。逐版变更只写入 `CHANGELOG.md` 和 GitHub Releases，避免在首页重复维护。
- 仓库名为 Golden-Spatula-Buddy，对外统一使用「金铲铲搭子」和 Golden Spatula Buddy，主程序为 `GoldenSpatulaBuddy.exe`。保持应用标识及本地偏好键稳定。版本号同步更新 `Cargo.toml`、`Cargo.lock`、`tauri.conf.json`、使用说明与更新记录。仅发布任务创建标签和 GitHub Release。已发布标签保持不变。

## 持续维护本文件

当目录、构建命令、产品约定、测试入口或发布流程改变时，在同一改动中更新本文件与相关文档。操作说明写入使用说明，排障细节写入维护指南。这里保留长期有效的约定，不写入单次运行日志、会变动的赛季统计或个人配置。
