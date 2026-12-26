# 架构与赛季维护

## 数据流

```mermaid
flowchart LR
  W[游戏窗口或剪贴板] --> V[本地识别]
  V --> E[棋盘合并与阵容评分]
  S[DataJ 与公开公告] --> D[本地阵容库与 SQLite]
  D --> E
  E --> P[阵容玩法和英雄资料]
  E --> C[教练状态与去重]
  D --> R[Rig 本地工具]
  C -->|开启 AI 且实时棋盘有效| R
  R <-->|局势文字和工具结果| M[用户配置的模型]
  R --> A[动作校验]
  A --> T[教练时间线]
  C --> T
```

## 从哪里开始改

| 任务 | 文件 | 改动后重点检查 |
| --- | --- | --- |
| 窗口、事件、悬浮模式 | [desktop.rs](../src-tauri/src/desktop.rs)、[panel.rs](../src-tauri/src/panel.rs) | 小窗与主窗切换、置顶与焦点恢复、重复启动 |
| 游戏窗口与采样 | [capture.rs](../src-tauri/src/capture.rs)、[worker.rs](../src-tauri/src/worker.rs) | 切窗、暂停、丢帧和换局，旧帧不覆盖新状态 |
| OCR、读数与外观 | [reader.rs](../src-tauri/src/reader.rs)、[readouts.rs](../src-tauri/src/readouts.rs)、[pieces.rs](../src-tauri/src/pieces.rs)、[appearance.rs](../src-tauri/src/appearance.rs) | 羁绊、商店、回合、金币、手动校准和购买推断 |
| 版本同步 | [data.rs](../src-tauri/src/data.rs)、[knowledge.rs](../src-tauri/src/knowledge.rs) | 版本一致、空结果保护、图标及跨版本淘汰 |
| 评分与玩法 | [engine.js](../ui/engine.js)、[guide.js](../ui/guide.js) | 过滤、锁定、过渡、合成消耗、角色装备与版本热门装备 |
| 教练与模型 | [coach.rs](../src-tauri/src/coach.rs)、[agent.rs](../src-tauri/src/coach/agent.rs)、[tools.rs](../src-tauri/src/coach/tools.rs) | 工具输入、动作校验、调用次数、超时与旧回复取消 |
| 页面与设置 | [app.js](../ui/app.js)、[settings.js](../ui/settings.js)、[actions.js](../ui/actions.js) | 主题、图标提示、键盘焦点、返回后的阅读位置 |
| 自动分析与消息 | [coach.js](../ui/coach.js)、[timeline.js](../ui/timeline.js) | 无对局时不请求、倒计时去重、暂停和退出后的历史 |

## 换补丁或新赛季

1. **先检查版本。** 确认 [DataJ](https://www.dataj.cc/comp) 的赛季和版本与弈刻标题栏一致。启动时缓存达到 4 小时、数据缺失或旧缓存缺少英雄统计会触发检查。运行期间可手动刷新。
2. **核对阵容与装备。** 运行联网测试，检查有阵容码与无码条目、英雄 ID、费用、羁绊、装备配方、解锁条件和各人口样本。英雄榜读取独立页面，只有赛季和版本相同才会合并。英雄榜临时不可用时，先保留同版本缓存。
3. **检查知识库。** 分别核对 DataJ 样本、弈刻推算、版本公告和社区攻略。人工整理的条目须标注日期与适用版本，原文地址加入 `reference_allowed`。调整来源或生成规则时递增 `knowledge.rs` 的 `REVISION`，验证同补丁旧库能离线重建，检索只允许受支持的类别。
4. **对照游戏画面。** 分别测备战、战斗、商店变化、三选一和非游戏画面。关注 HUD 布局、界面缩放、字体及棋子外观变化。若读数正常但新弈子缺失，先检查英雄映射与校准样本。
5. **复核推荐。** 验证按已有棋子加权、商店牌与实际持有的区分、同行压力、装备散件只消耗一次、目标锁定和应急稳血。换规则时同步修改本地计算与 AI 工具校验。

### 剪贴板与截图预览

[剪贴板读取](../src-tauri/src/clipboard_image.rs)优先使用 arboard。遇到 PixPin 等工具的格式转换失败时，按 CF_DIB、CF_DIBV5 的顺序尝试读取。复制字节后立即释放剪贴板锁，核对尺寸后在内存解码。测试要覆盖行方向、通道顺序、截断和超大输入。

[识别线程](../src-tauri/src/worker.rs)为每次导入单独建立识别器。仅对已匹配的 PC 截图补读紧凑布局，带选项的画面跳过补读。能定位但无法确定名字的弈子只进入核对区。排查时分别验证导入失败保留棋盘、成功暂停实时识别，以及预览期间没有模型请求。调试入口见[开发与测试](DEVELOPMENT.md#测试范围)。

### S19 解锁与羁绊

- [数据同步](../src-tauri/src/data.rs)按赛季、形态和 ID 区分同名卡。核对全部任务、两种阿卡丽的出装与过渡映射、羁绊档位、棱彩巡演说明。只允许对确认过的版本和原始缺失字段作定点修正。
- [任务栏识别](../src-tauri/src/missions.rs)仅用于 S19。复用两侧 OCR，在匹配棋盘后以亮字暗底采样选择一块补读区域，按局部指纹去重，仅标题明确且缺行时尝试第二种缩放。新布局先用有权使用的完整游戏客户区画面核对定位、标题及文字行。任务名和数字要有对应位置，过滤遮挡、条件说明、同名形态和目标值不符的行。不要记录原始 OCR 文本。目标值解析需与前端同步测试。
- [任务计算](../ui/season.js)用场上不同弈子、星级、等级和金币做局部估算。任务栏优先覆盖估计，动态进度换回合或短时过期，累计读数只在本局保留并标明是否为旧读数。明确解锁和连续来牌分别标记来源，均不增加持有。备战席、商店和手动录入不计入上场人数。新赛季默认关闭这套规则，保留来源提供的条件。
- [教练工具](../src-tauri/src/coach/tools.rs)按当前库重新读取任务，按 ID 与规则验证数值，估算单独传递，进度满但仍未解锁时继续拦截盲搜。回归测试应覆盖商店可买、上阵去重、互斥、临时确认、换局、未解锁盲搜和版本不一致。用 [赛季公告](https://weibo.com/ttarticle/p/show?id=2309405371782596264153) 核对规则，补丁变更优先核对游戏内说明。

本机可在程序目录下用 SQLite 只读查询核实知识库，不要把完整数据库提交到问题区。

```sql
SELECT version, kind, COUNT(*) AS entries
FROM facts GROUP BY version, kind ORDER BY version, kind;
```

## 运行目录与排查

| 文件或目录 | 内容 | 排查建议 |
| --- | --- | --- |
| `data/library.json` | 赛季、阵容、英雄与装备 | 首次同步失败时检查网络、目录写权限和 DataJ 版本 |
| `data/knowledge.sqlite3` | 当前版本的检索资料 | 先查版本和条目数，再在设置中刷新 |
| `data/img/` | 头像与图标缓存 | 局部图标缺失时检查图片源，后续刷新可补图 |
| `models/mobilenet.onnx` | 本机外观向量模型 | 检查模型文件及 SHA-256，见 [模型说明](../models/说明.txt) |
| `profile/coach.json` | 服务地址、模型、限额和加密密钥 | 换服务地址、换 Windows 账户后重新输入密钥 |
| `profile/bodies-*.json` | 分赛季保存的校准特征 | 识别偏差时先检查赛季，再考虑清除本季样本 |
| `webview/` | WebView2 状态与本地偏好 | 不要随发布包或日志上传 |

## AI 排查顺序

1. 核查是否启用实时识别并检测到有效棋盘。导入截图、单帧预览和手动录入不会单独触发模型。
2. 核对接口是否支持 Chat Completions，检查模型名、最短间隔、每局上限和连续失败提示。测试连接会发生一次真实请求。
3. 工具调用不可用或剩余额度不足时，检查本地工具调度结果。重点验证动作是否仍与当前金币、商店、锁定阵容和强化候选一致。
4. 复现时优先使用本地模拟服务。不要在 GitHub 提交密钥、完整请求体、原始对局画面或用户目录。

[开发与测试](DEVELOPMENT.md) · [返回首页](../README.md)
