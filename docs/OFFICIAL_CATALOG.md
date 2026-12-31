# 腾讯公开图鉴核对与强化图标准备

工具从[金铲铲之战官方图鉴](https://jcc.qq.com/ingame/#/view-buff-mode19s20-l3)使用的[公开版本清单](https://game.gtimg.cn/images/lol/act/jkzlk/js/config/versiondataconfig.js)选择国服模式 19、S20 的最新资料。官网版本号和 DataJ 的补丁号各自保留。不能把本地版本号中的数字直接拼成官网版本。

这是维护者主动运行的离线资料准备步骤。启动搭子、更新阵容库和实战读盘均无需运行这个脚本。脚本只读本地赛季库并下载公开表与强化图标，不读取对局、玩家截图、笔记或 AI 配置。

## 同步与复验

在数据盘上的仓库根目录使用 PowerShell 7。按[训练环境说明](VISION.md#复现训练)指定已有的 Python，图鉴工具单独运行只需要 Pillow 和 requests。先准备有效的 `GoldenSpatulaBuddy/data/library.json`。

```powershell
$python = 'D:\path\to\venv\Scripts\python.exe'
& $python -B ./tools/vision/test_official_catalog.py -v
& $python -B ./tools/vision/official_catalog.py
& $python -B ./tools/vision/official_catalog.py --verify
```

单元测试全程使用合成小样本。第二条命令联网同步，第三条只从缓存重新计算，并逐字节核对三份输出。复验不会改写文件。需要用现有原始缓存重新生成输出时，运行 `& $python -B ./tools/vision/official_catalog.py --offline`。若换了本地赛季库、对照图标目录或比较版本，要先核实变化，再决定是否重新生成。

默认工作目录为 `.work/ml/qq19/`。可用 `--library`、`--work`、`--reference` 指定本地库、独立工作目录和已有的 DataJ 图标清单。脚本默认另核对官网 `19.19.2`，该结果只进入报告。可以用 `--compare` 改成清单中的其他同赛季版本。复验时须使用相同参数。

| 文件 | 用途 |
| --- | --- |
| `version.js`、`<官网版本>/*.js` | 原始 JSON。包括强化、弈子、解锁、羁绊档位、职业、种族和装备，仅读取 JSON 数据 |
| `icons/*.png` | 已核实的官网强化图标。文件名取图标 URL 的 SHA-256 前 22 个十六进制字符并加 `.png` |
| `official.json` | 校验通过的补充资料。仅这一份放到程序的 `GoldenSpatulaBuddy/data/official.json` |
| `catalog.json` | 训练用列表。每项含 `id`、`name`、`level`、`setId`、`url`、`file`。与旁边的 `icons/` 配套使用 |
| `crosscheck.json` | 跨版本与图标对照报告，供维护者检查冲突与缺项 |

## 资料兼容边界

`official.json` 的 `format` 为 1，`set` 和 `version` 来自本地赛季库，`season` 和 `officialVersion` 来自官网。`source` 指向图鉴页面，`sources` 保存公开清单和各表的准确地址。四类记录都用本地字符串 ID 作键，并保留 `id`、`officialId`、`name`、`icon`、`desc` 与 `verified`。

- `augments` 核对编号、名称、等级和效果，忽略排版空白。`level` 为强化等级。
- `heroes` 取一星弈子记录，核对基础名、形态、费用和羁绊。`skill` 为技能名，`desc` 为一星技能模板，另有 `price` 与 `traits`。模板里的初始计数不代表当前对局。
- `heroes[*].unlock` 独立核对解锁要求，允许等级前缀和登场提示的已知写法差异。条件冲突时 `unlockVerified` 为假且 `unlock` 为空。没有任务的弈子也可为空。任何图鉴条目均不能证明任务已完成。
- `items` 核对装备效果、`basicDesc` 和两个合成来源 `synthesis1`、`synthesis2`。基础装备可能只有属性说明。
- `traits` 核对编号、名称、`checkId`、`numList` 和各档描述 `tiers`，剔除已知的空进度模板。弈子名单或羁绊无法完整对齐时停止生成。

核对 `crosscheck.json` 中对应官网版本的 `verified`、`missing` 和 `conflicts`。未收录的本地强化或装备仍由原赛季库负责。不同版本的任务文本不得混用。报告将有争议的任务保留在 `unlock/<本地ID>`，可以并排查看 `local` 和 `official`，不要把未核实原文直接传给模型。

图标统计中 `urls` 是资源数，`visualClasses` 是统一到 48 × 48 像素后可区分的类别数。`ambiguous` 中每组 ID 共用视觉类别，例如「投资+」与「投资++」。仅靠图标无法选定其中一项，应结合已确认选择。可选的对照清单默认在 `.work/ml/hex19/catalog.json`，旁边需有 `icons/`。若没有对照清单，`checks.unmatched` 会列出尚未比图的条目。已有对照时 `sameBytes`、`samePixels`、`different` 分别表示文件相同、原始 RGBA 像素相同、原始像素有差异。`sha256` 记录官网文件摘要。

## 生成训练输入与部署

沿用[视觉训练入口](../tools/vision/train.ps1)。`-AugmentCatalog` 传入同赛季 DataJ 公开图鉴原始 JSON，要求包含 `data.hex` 或 `hex` 数组和完整图标 URL。示例假设已将这份数据保存到 `.work/gamedata.json`。它和官网 `catalog.json` 的结构不同。若本地赛季库的 `augments` 已带完整 DataJ 图标地址，可省略 `-AugmentCatalog`。

```powershell
./tools/vision/train.ps1 -Python $python -AugmentsOnly -AugmentCatalog .work/gamedata.json -OfficialAugmentCatalog .work/ml/qq19/catalog.json
```

训练时保留本地完整名单，将腾讯图标的不同画法加入对应类别。首次训练可能需要下载缺失的 DataJ 图标。模型产物位于 `.work/ml/augments/`，用 `-Deploy` 才会同时复制到程序的 `models/augments/`。合成变体评估不能代替真实对局验证。

确认报告、版本与训练结果后，可以独立部署图鉴。以下命令只复制补充文件，不改 `library.json` 或训练模型。

```powershell
& $python -B ./tools/vision/official_catalog.py --verify
if ($LASTEXITCODE -ne 0) { throw '图鉴复验失败，保留已部署资料' }
Copy-Item -LiteralPath .work/ml/qq19/official.json -Destination GoldenSpatulaBuddy/data/official.json -Force
```

原始图鉴、图标、对照报告和训练目录留在忽略目录。不得把这些缓存、开发模型或玩家画面直接加入仓库或发行包。
