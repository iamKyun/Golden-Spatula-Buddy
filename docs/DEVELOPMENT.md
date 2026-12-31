# 开发与测试

## 环境

目标是 Windows x64。前端是原生 HTML、CSS 和 JavaScript，由 Tauri 编译时嵌入，无需前端开发服务器。

- PowerShell 7 和 Node.js 22。常规构建、单元测试和打包无需执行 npm install。
- Rust 稳定版，目标为 `x86_64-pc-windows-msvc`。使用仓库的 Cargo.lock。本地验证使用 Rust 1.101.0。
- MSVC C++ 生成工具、Windows SDK。启动程序需要 WebView2，识别需要简体中文 OCR。外观特征测试还会用到 Windows ML。
- 源码目录需要可写。依赖首次编译和在线数据同步分别需要访问 crates.io 和数据源。

### 使用 D 盘存放工具链

已有可用 Rust 环境时直接使用。若需要独立安装，先进入项目根目录，在同一个 PowerShell 窗口设置以下变量，再运行从 [Rust 官网](https://rustup.rs/)取得的 Windows x64 安装器。

```powershell
$work = Join-Path $PWD '.work'
$env:RUSTUP_HOME = Join-Path $work 'rustup'
$env:CARGO_HOME = Join-Path $work 'cargo'
$env:TEMP = Join-Path $work 'temp'
$env:TMP = $env:TEMP
New-Item -ItemType Directory -Force -Path $env:TEMP | Out-Null
./.work/rustup-init.exe -y --no-modify-path --profile minimal --default-host x86_64-pc-windows-msvc
$env:PATH = "$env:CARGO_HOME\bin;$env:PATH"
rustc --version
```

构建脚本优先使用项目内的 `.work/cargo/bin/cargo.exe`，否则查找 PATH 上的 Cargo。临时目录默认为 `.work/temp`，目标目录默认为 `.work/target`，可提前设置 `CARGO_TARGET_DIR` 复用缓存。

## 常用命令

| 命令 | 结果 |
| --- | --- |
| `./build-rust.ps1 -CheckOnly` | JavaScript 语法检查、合成棋盘推荐测试和 Rust 常规测试，不覆盖运行目录 |
| `./build-rust.ps1` | 构建正式版到 `GoldenSpatulaBuddy/`。启动时按需获取数据 |
| `./build-rust.ps1 -Test -Package` | 运行测试、构建正式版、生成干净便携包和 SHA-256 |
| `./build-rust.ps1 -Test -Installer` | 同时生成安装版、便携包和各自的 SHA-256。首次构建从 Tauri 二进制发布页下载 NSIS 3.13，校验后缓存在 `.work/installer-tools/` |
| `./tests/installer.ps1` | 在没有既有安装或同名快捷方式、已安装 WebView2 的测试账户运行。实际写入用户卸载项和快捷方式，校验中文路径安装、占用拦截、升级、保留资料卸载和重装后清理 |
| `./build-rust.ps1 -SyncData -CheckOnly` | 主动联网验证数据与知识库，并将测试数据写入 .work/sync-test |
| `./build-rust.ps1 -Test -Smoke` | 使用额外画面和交互桌面跑完整回归，详见下节 |

关闭正在占用输出文件的金铲铲搭子后再覆盖构建。仅检查代码时可保留主程序。脚本不自动下载或安装 Rust。如果你日常使用的是另一份助手，注意单实例机制可能激活已经运行的窗口。

## 本地视觉训练

参阅[模型训练、部署与验证](VISION.md)。训练工具在 `tools/vision/`，使用已有 CUDA 环境和数据盘上的隔离目录。常规编译不需要这些工具。装有 `.work/models/vision` 时，本地读盘和桌面测试会使用增强包。若同时存在 `.work/ml/board/split.json` 和固定测试素材，`-Test` 还会跑 `local_models_2k`。无增强包时测试回退路径。

### 视觉增强包更新测试

普通 `-CheckOnly` 覆盖名单变化、修订号比较、损坏下载、解压失败和对局暂缓。以下两项单独运行，使用 `.work/sync-test/library.json` 与临时安装目录。第一项还需将已发布的 S19 ZIP 放入 `.work/download-v110/`，验证安装、升级、故障恢复、复用和换季。第二项直接访问 GitHub，验证当前名单对应的正式附件及二次检查，无需运行桌面程序。桌面冒烟测试仅模拟更新消息。

```powershell
cargo test --release --locked --manifest-path src-tauri/Cargo.toml vision_update::tests::install_real_archive -- --ignored --nocapture
cargo test --release --locked --manifest-path src-tauri/Cargo.toml vision_update::tests::online_install -- --ignored --nocapture
```

## 测试范围

`node tests/coach.cjs` 使用合成棋盘验证 S19 的场上弈子去重、星级、备战席、互斥任务、强化来源、任务读数过期、纠错及下一步建议。Rust 测试另行验证同版本旧库替换、工具上下文和刷新限制。联网测试核对任务与数据完整性。

**常规检查**使用本机已有模型、合成输入和本地回环模拟服务。不会使用个人接口。CI 在 Windows 上运行 `-Test -Package`。本地可快速单独执行 `node tests/coach.cjs`。

**联网测试**会访问最新赛季。数据源只在有样本时返回过渡和出装。断言失败时，先核对网站当前版本、结构与样本量，再判断是否需要调整解析器。知识库集成断言有 S19 数据假设。

**图形与 OCR 测试**需要交互桌面及额外数据。为避免发布游戏图像和本机数据，仓库不包含这些输入。完整回归使用 S19 的固定基线，换赛季要同时更新样本、预期值与脚本。

1. 在 `.work/sync-test` 准备匹配版本的 library.json、knowledge.sqlite3 与 img 目录。
2. 提供 12 张基线图，文件名格式为 `.work/test-{宽度}-{序号}.png`。宽度为 1280、1920、2560，每组序号 0 到 3 依次验证护卫、五杀摇滚、高能流行和非棋盘画面。另需提供 `.work/full-sim.png`。
3. 如需生成 2K 模拟图，在 `.work/research/jinchan-tft-assistant/tests/images` 放入有权使用的 board_ingame、reward_balls、bench_forge、augment_choose 四个 PNG。开发辅助脚本通过 `npm install --prefix .work sharp@0.35.6` 安装图像处理依赖。运行 `node tools/game-2k.cjs`。再用 `./tools/task-fixtures.ps1` 在模拟图上生成左、右、中间任务栏、缩放、数字变化、遮挡和干扰图。它们用于测试 OCR 和去重，不能代替当前客户端实拍。样本齐全时 `./build-rust.ps1 -Test -CheckOnly` 会自动执行这两步并跑离线识别测试，不会覆盖正在使用的程序。
4. 关闭助手，在可用的 2560 × 1440 桌面运行 `./build-rust.ps1 -Test -Smoke`。测试程序使用独立的 .work/smoke 目录。查看 smoke.json、各阶段窗口抓图和控制台断言。

**PC 客户端回放**　单独运行 `cargo test --release --locked --manifest-path src-tauri/Cargo.toml bench::pc_replay -- --ignored --exact`。在上述资料外，还需本机的 `.work/pc_replay/s12.png`（原生 2560 × 1440，1-2，100 血，花式射手和五杀乐队各 1，倍速按钮可见）与 `.work/pc-reference-2.png`（PC 商店 4-2）。此用例离线核对正常画面切入回放、时间轴遮挡、返回正常商店、重复帧缓存和缩放画面。

同一命令去掉 `--exact` 会一并运行 `bench::pc_replay_playing`。另需 `.work/pc_replay/` 下六张收起时间轴的 2K 备战图。`s22-before.png`、`s22-after.png` 对应第三格塔里克购买前后，金币 15、14，备战席 1、2 名。`s26.png`、`s27.png`、`s35.png`、`s36.png` 分别核对场上和备战席数量 4+5、5+5、7+2、7+5，以及小小英雄遮挡、星级和 3-5 与 3-6 的区别。测试只在本机读图，不控制游戏或调用在线服务。不要提交这些图片。

**决策与复盘测试**　`node tests/coach.cjs` 检查过渡与换人、任务保护、卖牌门槛、散件消耗、卡池版本隔离和站位。桌面测试的 `decisions.png`、`carousel.png`、`review.png` 分别展示追牌与装备、选秀和结算后复盘。另用合成的对手、选秀、结算、已选强化面板测试中文 OCR。仅用固定假数据验证场景切换，不能据此推断实战识别率。测试包禁止自动启动实时捕获，联调使用回环服务。

**弈子身份**　使用上面的五张备战图（不含购买前）和同目录的 `targets.json`，将本机审核过的弈子模型放在 `.work/models/identity`。运行 `cargo test --release --locked --manifest-path src-tauri/Cargo.toml bench::identity_2k -- --ignored --nocapture` 分别统计场上与备战席的有标注数、认对数、错名数、未标注但输出名字的位置。标注按帧存放回合和各位置的千分比坐标、英雄 ID、星级、备战席索引，身份不确定用 null。标注和图像都不入库。

**阵容码**　`node tests/coach.cjs` 验证分享文字、空标题、换行、重名、多条码、歧义码和自选名单。`-Smoke` 用隔离阵容库模拟剪贴板和游戏详情，检查未开局锁定、旧结果隔离、主 C 调整、名单记忆与删除、主窗与小窗联动和换局清除。该测试默认使用模拟 ID，若 `.work/smoke/data/lineup-2k.png` 存在则从图片读取。

单独验证中文 OCR 时，在 `.work/lineup-2k.png` 准备一张 2560 × 1440 的模拟图，包含「S19 阵容详情」标题和从左到右的「凯尔」「凯南」「纳尔」名字。准备好 `.work/sync-test/library.json` 与模拟棋盘 `.work/test-2560-1.png` 后运行 `cargo test --release --locked --manifest-path src-tauri/Cargo.toml bench::lineup_2k -- --ignored --nocapture`。

**任务与留牌**　运行 `node tests/coach.cjs` 核对临时上场、替补、过期读数、缺金与解锁时机。Rust 测试 `temporary_nine_is_checked_separately_from_the_locked_team` 复核解锁计划、可买名单和动作限制。桌面回归同时检查 8/9、满格等结算、明确解锁三种状态。

**隔离桌面**　只有在非活动 Windows 桌面无法提供窗口捕获画面时，才在独立测试进程中设置 `BUDDY_SMOKE_FIXTURE=1`。此时验证窗口尺寸，并用固定的 2K 棋盘图验证读盘、商店分区和原生浮层。报告的 `board.fixture` 会标记为 `true`。该模式不生成窗口截图，不覆盖 Windows Graphics Capture 和前台鼠标命中测试，默认测试仍要求真实抓窗。

**浮层测试**　`-Smoke` 检查主窗口、阵容小窗、置顶教练与设置页的开关同步、重启恢复和切换时保留对局状态。模拟 2K 金翼位置，检查置顶摘要、头像入口、展开记录和撤下金翼，核对按时间向下追加、回看与返回底部。摘要与展开截图为 `dockFold.png` 和 `dock.png`。`-Test` 在有完整样本时检查 2K 商店首读、重复画面 OCR 次数、买牌后空槽和金币。`-Smoke` 使用独立的 2560 × 1440 客户区验证金翼教练浮层（480 × 114 像素）、机器人角标、透明边缘、商店标记尺寸、内嵌字体加载、原生窗口位置、鼠标命中、焦点和隐藏，输出 `.work/smoke/hud.png` 与 `smoke.json` 的 `board.hud`。图片只合成测试窗口与程序自己的绘制表面。若测试窗口没有获得前台，离屏检查不会验证命中游戏窗口，此时查看 `foreground` 和 `hitTest`。读图耗时不代表游戏帧率。

**浮层字体**　`-CheckOnly` 检查两款字体的实际选用、缺字回退、空文本和缓存命中，并在 720p、1080p、1440p 和 2160p 下核对换人、任务段数、读数来源和长标题。`overlay::wing::tests` 用临时图标检查头像裁切、缩放、缓存命中与赛季隔离。`node tests/coach.cjs` 检查上场目标、换人和商店动作对应的头像。`-Smoke` 同时检查 `board.hud.fonts`、`miniFonts` 和 `dockFonts`。更换字体时更新 [字体目录](../ui/fonts/)、原生字体名称、CSS 和 [分发声明](../tools/notices.cjs)。

有上述素材时，`cargo test --release --locked --manifest-path src-tauri/Cargo.toml preview_hud_2k -- --ignored` 在屏幕外创建原生分层窗口，在 `.work/` 生成 `hud-preview-sim.png` 和 `hud-preview-board_ingame.png`。`bench::more::season_boundary` 将模拟的 S19 棋盘换成 S16 羁绊，再遮挡羁绊并恢复原图，检查隔离与自动恢复。

**我的阵容**　普通测试覆盖异季、重复候选、混合界面、说明文字过滤和切源重置。`-Smoke` 使用合成的 `lineupSaved` 事件，核对阶段合并、暗色站位、编辑保护、删除、锁定及教练上下文隔离。桌面测试使用独立配置，避免触碰玩家资料。

- `cargo test --release --locked --manifest-path src-tauri/Cargo.toml bench::archive_target -- --ignored --exact` 需要本机私有的三张 2560 × 1440 对局图 `.work/pick-pc-{0,1,2}.png`，依次为前期、带折叠名单的已应用行和左右分区的后期页。核对连续帧、遮挡隔离、成型与解锁参考分组、装备。WebView 测试另用合成事件验证请求过期、取消、同名不同名单、关闭自动收录和手动覆盖。
- `cargo test --release --locked --manifest-path src-tauri/Cargo.toml bench::archive_pc -- --ignored --exact` 在本地读取 `.work/roster-pc-0.png` 至 `roster-pc-3.png`，依次为 S19「摇滚恶魔·薇恩」前期 4 人、中期 7 人、后期 9 人及后期解锁任务。保留原 1440 高度和两个完整页签，可将裁片按原尺寸放进 2560 × 1440 画布。需要本机 S19 测试库和头像、装备图标。断言包含额外占位、主 C、出装和攻略关键词。
- 在已准备的 S19 测试库、模拟棋盘及 Pillow 环境运行 `python tools/vision/roster_fixtures.py`，再运行 `cargo test --release --locked --manifest-path src-tauri/Cargo.toml bench::archive_2k -- --ignored --exact`。模拟图覆盖姓名行、头像行、页面补充、跨季和普通棋盘。两组均不需要在线服务。不要上传测试图或玩家数据。

**原生 PC 版浮层校准**　上面的 `board_ingame` 只用于旧布局回归，`full-sim` 是模拟棋盘。验证 PC 版请用完整客户区，保留顶部回合条、底部商店和左右边缘。运行 `cargo test --release --locked --manifest-path src-tauri/Cargo.toml bench::pc_sample -- --ignored --nocapture` 需要匹配的 S19 模型和四张本地授权图。按 [测试中的数据表](../src-tauri/src/bench.rs) 准备 `.work/pc-reference.png` 和 `pc-reference-1.png` 至 `pc-reference-3.png`，分别覆盖战斗开始、空槽与四张重复牌、五种来牌和相邻重复牌。测试分别检查整盘、遮挡己方血量与经验条、清空缓存后的商店快读和连续不变的画面，预览写入同目录的 `hud-pc-reference*.png`。行动文案为测试输入。源图及合成图都不入库。只有局部资料时可用 `preview_pc_shop` 单独检查 `.work/pc-public-0.png` 和 `.work/pc-public-1.png` 两张按测试坐标排好的商店裁片，不能用来推断全屏识别率。

**单图回放**　在未运行金铲铲搭子时，可通过 `GoldenSpatulaBuddy.exe --preview-stdin` 从标准输入传入一张完整 PNG（原始字节，最多 40 MiB、4000 万像素，写入后关闭流）。仅首次启动时主动传入该参数才读取，复用剪贴板的本地预览，不会改写剪贴板、保存截图或调用模型。常规操作仍使用剪贴板按钮。测试图片须有使用授权，不能提交入库。

仅在明确要用本机真实接口联调且接受费用时，才设置 `GOLDEN_SPATULA_BUDDY_LIVE_PROVIDER_TEST=1` 并单独运行被忽略的 provider_probe。日常检查不要批量运行全部被忽略的测试。

## 发布

将版本变化写入 [更新记录](../CHANGELOG.md) 和 GitHub Release。README 只在通用功能、安装或使用方式变化时更新，保留指向更新记录的链接。

1. 同步修改 [Cargo.toml](../src-tauri/Cargo.toml)、[tauri.conf.json](../src-tauri/tauri.conf.json)、[使用说明](../使用说明.md) 和 [更新记录](../CHANGELOG.md)。执行 `cargo check --manifest-path src-tauri/Cargo.toml`，检查并提交 Cargo.lock。
2. 从干净工作树执行 `./build-rust.ps1 -Test -Installer`。发布脚本检查程序版本、模型哈希和 ZIP 每项内容。运行 `./tests/installer.ps1` 对比安装器和便携包中的文件，检查两份 `.sha256`。额外核对 Git 状态与更新记录。
3. 解压到一个空目录，确认首次联网能加载阵容与英雄，进入设置检查数据版本，再断网确认能使用缓存。不要使用含个人配置的目录生成发布包。
4. 对已验证的 main 提交创建 `vX.Y.Z` 标签。创建 GitHub Release，上传 `dist/GoldenSpatulaBuddy-vX.Y.Z-Windows-x64.zip` 和同名 `.sha256` 文件。下载后用 `Get-FileHash -Algorithm SHA256` 复核。核对 `releases/latest` 和 README 下载链接。
5. 可选模型按[增强包发布流程](VISION.md#发布增强包)单独打包，追加到匹配的 Release。保留已发布的程序包、校验文件和标签。

[返回首页](../README.md) · [维护指南](MAINTENANCE.md)
