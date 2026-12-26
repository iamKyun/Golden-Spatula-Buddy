# 架构与赛季维护

## 数据流

```mermaid
flowchart LR
  W[游戏窗口或剪贴板] --> V[本地识别]
  V --> E[棋盘合并与阵容评分]
  S[DataJ 与铲研所] --> D[本地阵容库与 SQLite]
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
3. **检查知识库。** 按版本与来源统计 SQLite 条目。DataJ 过渡样本、铲研所相近打法和程序推算需要分开标明。人工摘要应带来源、适用版本与日期。现有资料里的 S19 补丁说明只在指定版本生效。
4. **对照游戏画面。** 分别测备战、战斗、商店变化、三选一和非游戏画面。关注 HUD 布局、界面缩放、字体及棋子外观变化。若读数正常但新弈子缺失，先检查英雄映射与校准样本。
5. **复核推荐。** 验证按已有棋子加权、商店牌与实际持有的区分、同行压力、装备散件只消耗一次、目标锁定和应急稳血。换规则时同步修改本地计算与 AI 工具校验。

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
