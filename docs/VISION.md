# 本地视觉模型

金铲铲搭子可选用独立模型包。没有模型包时仍可使用血条定位、Windows 中文 OCR、字形缓存和 MobileNetV3 外观校准。新版阵容数据能单独更新，游戏不会触发训练，也不会上传截图或校准样本。

## 安装增强包

安装版和便携版都能在阵容数据就绪后自动获取匹配的视觉增强包。程序在启动、同步阵容资料后以及每 6 小时检查一次增强包。检查失败会在 15 分钟后重试。对局中推迟更新。

打开「设置 → 数据 → 视觉增强包」可查看匹配赛季、进度和已安装的模型修订号。点「检查更新」可立即重试。校验通过后，展开「弈子身份识别」可按费用查看包内模型能识别的弈子。分母是当前赛季名单总数，分子是当前模型通过核验后启用的身份数。命中率要用独立对局测量。商店卡名另有模型，未列出的弈子仍可通过外观、文字和购买前后的画面核对。1.3.2 及更早版本的入口在「数据与更新」。主程序从「设置 → 关于」管理[应用更新](MAINTENANCE.md#应用更新)，关闭应用自动检查不影响增强包。

搭子只向 GitHub 获取公共清单和发布附件，在本机比较格式、赛季、弈子与强化的 ID 和名称。1.3.1 起支持格式 2 的五项模型，格式 1 仍提供前三项。设置页展示的是已通过整包校验的能力，外观校准页展示本次已实际使用的模型。赛季一致且名单未变时，游戏小版本和程序版本变化无需重下相同的模型。新名单尚无匹配包时，会继续使用可用的本地识别。更新阵容数据不会自动训练新模型。

### 旧版与离线安装

1. 在 [GitHub Releases](https://github.com/iamKyun/Golden-Spatula-Buddy/releases) 找到与程序版本及游戏赛季匹配的 `Vision` ZIP 和同名 `.sha256`。初次使用请先安装主程序，或完整解压便携包。增强包已经训练好，无需安装 Python、CUDA 或配置 AI。
2. 在下载目录运行 `Get-FileHash -Algorithm SHA256 .\实际文件名.zip`，核对与校验文件中的第一段完全一致。退出搭子，将 ZIP 中的 `models` 合并到程序目录。保留原有的 `models/mobilenet.onnx`。正确路径是 `GoldenSpatulaBuddy.exe` 旁的 `models/vision/manifest.json`。
3. 重新启动后读取备战棋盘，在外观校准页检查当前已加载的模型。模型按需加载，中文补读可能要等遇到难读的卡名才会出现。卡名模型与赛季或名单不匹配时会停用，其他识别方式仍可用。

## 五个模型各看什么

| 任务 | 输入和输出 | 使用限制 |
| --- | --- | --- |
| 棋子定位 | YOLO11n 将完整 16∶9 画面采样到 512 × 288，只输出棋子框 | 不区分赛季、身份、星级或阵营。需要己方绿色血条和暗底复核。重复框、空场、任务面板、战斗和侦察均设防护 |
| 商店卡名 | 赛季 CNN 读取 128 × 32 的二值字形，输出弈子 ID 或未知 | 校验赛季、全部 ID 与名字。置信度或字宽不足时等待补读。单字另核对卡面和赛季费用。商店来牌不计入持有 |
| 中文补读 | RapidOCR 提供的 PP-OCRv4 识别模型读取单行卡名，按模型字典做 CTC 解码 | 完整读盘时最多补两格，按字宽裁剪输入，只接受唯一匹配的多字名称。最近 24 个字形的补读结果在内存中复用，含拒识结果。快读不运行该模型 |
| 已选强化 | 读取己方已选栏的图标，输出可能的强化 ID 组 | 连续确认，共用图标保留歧义。候选卡片不算已选 |
| 弈子身份 | 读取场上和备战席尚未确认身份的弈子裁片 | 仅覆盖部分弈子。复核血条和星级，低置信度留空。不会写入外观校准 |

在宽度 1280 到 1920 像素的 PC 客户区内，本季商店的底色可以否决与费用明显冲突的卡名。只有单字大小和字形都符合要求、两次不同采样的分类结果一致，且同一格底色能印证本季费用时，卡名模型才接受单字。卡面变化后重新核对。底色本身不能确定弈子，未知赛季不套用旧配色。

PC 商店的同名弈子先看本格印出的名称。只读到简称时，完整读盘会补读同一张卡的羁绊区。两种阿卡丽都为 5 费，单看费用无法区分。只认当季能唯一确定形态的羁绊，线索冲突或缺失时留空。快读只复核这一格的文字区域是否变化，不另跑羁绊 OCR。依赖羁绊的结果不会进入卡名字形缓存。见[分行识别与回归测试](../src-tauri/src/shop/forms.rs)。

ONNX Runtime 仅使用 CPU。单会话的算子内和算子间线程数均为 1，关闭忙等。会话在读盘线程按需创建，同一个 Reader 内复用。常规整盘定位间隔至少 1.7 秒，一次超过 55 毫秒后下次间隔延长到 4 秒。明确要求重读、首帧和切回游戏可跳过限频。快速刷新只对商店下沿做识别，复用缓存和已加载的小模型。带黑边的窗口还会从同一帧核对边缘。

### 不同画面尺寸的处理

[画面定位](../src-tauri/src/viewport.rs)会核对游戏客户区两侧或上下的黑边。确认有居中黑边时，整盘与商店共用扣除黑边后的有效画面，绘制标记时再加回偏移。原生铺满的宽屏和 16∶10 画面保留原始比例。

商店增强识别适用于有效画面宽度 1280 至 4096 像素。PC 商店定位可靠时，程序会对难辨认的小字和金色卡面尝试重新采样，仍需通过置信度与字宽检查。YOLO11n 定位要求有效画面宽度至少 1280 像素，并且宽高比接近 16∶9。其他比例仍可使用基础血条定位。适配验证范围见[多尺寸测试](DEVELOPMENT.md#测试范围)。

## 复现训练

使用 Windows x64、PowerShell 7、CPython 3.12、已启用 CUDA 的 PyTorch 和匹配的 torchvision。将仓库、基础环境和工作目录放在数据盘。先按[开发与测试](DEVELOPMENT.md)准备 Rust 环境、同步赛季并生成测试素材。训练会占用 GPU，请避开对局。桌面版运行时无需 Python、CUDA 或训练工具。

脚本复用已有 PyTorch 环境，依赖用 `pip --target` 放进隔离目录。基础环境需有 NumPy、Pillow、SciPy、PyYAML、requests、psutil、packaging 和 tqdm。依赖表针对 Windows x64，ORT 运行库和文字模型另有固定摘要。下列命令在仓库根目录运行，将 `$python` 换成实际环境的绝对路径。

```powershell
$python = 'D:\path\to\venv\Scripts\python.exe'
./tools/vision/train.ps1 -Python $python -InstallDependencies
./tools/build-rust.ps1 -Test -CheckOnly
```

1. [训练脚本](../tools/vision/train_board.py)固定[公开金铲铲数据版本](https://huggingface.co/datasets/Carey8175/spatula_s13_yolo_detection/tree/afca42540aca3952b3b7dbf73ee3ac074dd69100)和[基础权重](https://github.com/ultralytics/assets/releases/tag/v8.4.0)，校验 SHA-256。只读取图片和标签，丢弃预增强副本及原始英雄类别。以棋盘中心缩略图的平均像素差分组，组内不跨集合。相似度分组无法保证所有图片都来自不同对局。
2. [卡名训练](../tools/vision/train_names.py)使用本地同步的 [DataTFT](https://jcc.datatft.com/database) 名单和系统字体合成不同大小、粗细、模糊程度的字图。加入非英雄文字作为拒识类。训练和测试使用不同字体文件，均不分发字库。
3. [定位评估](../tools/vision/eval_board.py)从压缩包读留出集的原图，用导出的 ONNX 评估。报告在 `.work/ml/board-eval.json` 和 `.work/ml/names-eval.json`，划分在 `.work/ml/board/split.json`。核对误检、漏检和耗时后，退出正在运行的客户端，再将验证过的文件装入本机。

```powershell
./tools/vision/train.ps1 -Python $python -VerifyOnly -Deploy
```

`-VerifyOnly` 不重训，重跑棋子定位评估并安装测试模型包。`-Deploy` 另写入本机 `GoldenSpatulaBuddy/models/vision`。再次训练同一数据用 `-ReuseSplit`。只更新卡名可在已有定位权重和测试集时加 `-NamesOnly`，可用 `-Library` 指定同步文件。其他实验请选 `.work` 下全新目录并传入 `-Work`。所有命令都要保留原有第三方许可。

## PC 已选强化图标

已选强化图标 CNN 随格式 2 的视觉增强包自动安装。未安装时可在「对局工具 → 强化 → 本局已选」按名称补记。模型只在己方备战、有回合和商店定位的 PC 画面里查找蓝色已选强化栏，有效画面的宽高比需接近 16∶9，高度需为 720 至 2880 像素。每次只读取一至三格，缩成 24 × 24 的 RGB 图标后在本机分类。切到侦察、战斗、回放或强化选择页时不沿用这次读数。商店快读不会触发此模型或下载。连胜连败另看商店上方火苗颜色与数字，读不到时保持未知。

### 获取与训练

训练仅用本地赛季库对应的 [DataTFT](https://jcc.datatft.com/database) 与[腾讯官方图鉴](https://jcc.qq.com/ingame/#/view-buff-mode19s20-l3)公开图标。先同步赛季资料并按上文准备 Python 环境。首次同步会下载官网版本表、图鉴和 PNG，训练脚本只补本地缺失的图标。旧库的强化记录如果没有 `icon`，先重新同步。

```powershell
$library = 'GoldenSpatulaBuddy/data/library.json'
$official = '.work/ml/qq19/catalog.json'
& $python tools/vision/official_catalog.py --library $library --work .work/ml/qq19 --reference .work/ml/augments/catalog.json
./tools/vision/train.ps1 -Python $python -Library $library -AugmentsOnly -OfficialAugmentCatalog $official
```

官网模式号、本地赛季与官网页面赛季字样分别保存。对照同版的 ID、名称、等级和规则文本后，再核对官方图标域名、文件名和摘要。保留本地独有条目，相同图案归在同一输出组，同一强化有两种图案则训练到同一组。训练输入中没有对局帧、录像、个人笔记或识别记录。资料、图标、训练检查点和外部样本均留在 `.work/`，不提交、不随包分发。

### 离线复验

训练后 `.work/ml/augments/` 中有本地图标清单、缓存、权重和 `eval.json`。首次生成本地图标清单后，用 `--offline` 据缓存补全两边图标的比较结果。用 `--verify` 只读复验官方清单、图标和对照报告。需要离线重训时再运行第三条，缺图即停。复验同一份缓存需保持赛季库、工作目录和 `--reference` 一致。

```powershell
& $python tools/vision/official_catalog.py --library $library --reference .work/ml/augments/catalog.json --offline
& $python tools/vision/official_catalog.py --library $library --reference .work/ml/augments/catalog.json --verify
./tools/vision/train.ps1 -Python $python -Library $library -AugmentsOnly -OfficialAugmentCatalog $official -AugmentsOffline
```

本地测试安装目录为 `.work/models/augments/`。常规测试检查名单、同图多级、低置信度和文件损坏。带 `--ignored` 的测试另需对应的 `.work/sync-test/library.json`、匹配的测试版 Vision 运行库、原生 PC 图、公开对照图和本机录像缩略图。投资系列的裁片测试从 `.work/ml/augment-checks/` 读取 `investment-0610.jpg`、`investment-0700.jpg`、`investment-2479.jpg`、`investment-2515.jpg`、`investment-2533.jpg`、`investment-2569.jpg`、`investment-2587.jpg`。这些 640 × 360 样本按测试帧号命名，原始录像与来源编号留在本机。缺少外部样本时请分开报告已运行的项目。

```powershell
cargo test --release --locked --offline --manifest-path src-tauri/Cargo.toml reader::vision::augment_icons
cargo test --release --locked --offline --manifest-path src-tauri/Cargo.toml pc_augments -- --ignored --nocapture
cargo test --release --locked --offline --manifest-path src-tauri/Cargo.toml bench::pc_sample -- --ignored --nocapture
```

在模式 19、资料版本 19.2d 的一次对照中，本地 368 条强化有 364 条通过官网核实，4 条保留本地版本。原始像素不同的 6 个官方版本均参与训练，其中一个缩到训练尺寸后与本地图案相同。298 个图标组里有 242 组只对应一个 ID，另有 56 组对应多个 ID。模型还保留一个拒识类。

下表按同一批训练图标合成不同扰动的测试图，阈值均为 0.99。`eval.json` 记录 PyTorch 训练检查点。CPU ONNX 复验时，首批有两张图的分数跨过阈值。三次接收结果均未发现错报，低分样本保留未知。

| 推理方式与测试种子 | 合成图总数 | 其中负样本 | 接收总数 |
| --- | ---: | ---: | ---: |
| PyTorch 82041 | 16,384 | 1,357 | 13,659 |
| ONNX 82041 | 16,384 | 1,357 | 13,661 |
| ONNX 92754 | 16,384 | 1,410 | 13,581 |

两批 ONNX 测试里，投资系列分别接收 39／45 和 46／51 张正样本。官网的「投资+」与「投资++」使用同一个 PNG，图标得分再高也只能确认系列。七个未参与训练的同一段录像缩略图裁片都返回这一候选组。测试直接裁取了已知位置，不能据此判断整盘能否找到投资图标或能否区分等级。

原生 PC 测试另用三张备战图和一张战斗图，外加两张公开对照图和遮挡回归。三张备战图中的三格均识别为预期图标组，未覆盖所有强化或所有分辨率。合成测试和少量录像不足以推算全赛季实战准确率。

### 独立模型调试与恢复

在没有匹配的格式 2 增强包时，可单独调试这项能力。退出程序，备份原有的 `models/augments/`，只把审核过的 `augments.json` 和 `augments.onnx` 一起复制到 `GoldenSpatulaBuddy/models/augments/`。同模式训练时可用 `-Deploy` 写入这两份文件。已有匹配的 Vision 运行库时直接复用。独立安装可把经程序内置 SHA-256 校验的同版 `onnxruntime.dll` 和许可放在该目录，无需覆盖棋盘、商店、弈子模型或自动更新目录。有效的包内模型优先于手动目录，更新器不会改写手动目录。

程序按需核对格式、赛季、完整强化 ID 与名称、分组顺序、重复项、权重摘要、输出形状和分数。缺模型或校验失败时跳过图标识别。低置信度的格子留空，后续格子保留原位置。同图多级会保留所有候选，需结合已确认的选择。结束独立调试后，退出程序，成对还原此前备份的清单和权重并重启。

## PC 场上与备战席弈子分类

S19 增强包修订 2 的名单有 94 个条目，旧模型训练了 22 个身份类别。复核发现，标作伊莉丝的 27 张训练裁片实际都是希瓦娜。当前代码对这份旧权重停用伊莉丝这一项，剩余 **21 个**类别可补名。「设置 → 数据 → 弈子身份识别」列出已启用的名单。其他识别途径仍可核对这两名弈子。新权重需要独立验证。

[停用记录](../src-tauri/season-rules.json)按赛季和模型摘要查找，核对编号与名称。命中时保留未知，不改成希瓦娜，也不递补第二名。模型原始输出和文件摘要保持不变。

定位框回答哪里有弈子，弈子 CNN 只给有己方血条、星级有效且仍未知的位置补名字。它复用 `pieces.rs` 的 40 × 48 RGB 裁片，在文字、校准和跟踪之后运行。已确认的身份不会被覆盖。战斗、侦察和商店快读时不运行，跳过任务面板遮挡和只靠定位框恢复的位置。宽度达到 2400 像素的 PC 画面，对场上裁片向右下各平移一个采样点，备战席保留原取样位置。模型输出不会录入校准样本，置信度低于跟踪继承和卖牌门槛。

### 查看每个弈子缺哪些样本

名录是赛季身份对照表，只有训练集里带有明确名字的弈子才有分类输出。未知裁片不会自动产生新类别。商店卡面和头像也不能替代棋盘上的实物裁片。

在下方命令中指定本机标注文件。可选 `-IdentityModel` 核对已有模型与赛季名单，不提供时只检查数据。命令复用训练前的裁片尺寸、分组与重复检查，不训练或改写模型。

```powershell
./tools/vision/train.ps1 -Python $python -IdentityRecords .work/ml/ident19/records.json -IdentityCoverage -IdentityModel .work/models/identity
```

查看 `.work/ml/identity-coverage/coverage.md` 和同目录的 `coverage.json`。每行按训练、验证、测试三组列出场上与备战席裁片数和去重录像数。优先补齐缺少正样本的类别和缺失视角。已知对手画面不计入己方覆盖，旧记录的未知视角单列计数。覆盖表不包含文件路径和录像标识。训练与上线还需要独立验证和事件回放。

「重播核对」按真实裁片的 `time`（秒）和位置比较画面。两段录像需要在两个相隔至少一分钟的时刻各自出现四个以上相似位置，顺序一致且时间间隔相差不超过三分钟，才会列出核对线索。每个位置只与同区相互最相似的裁片配对，不读模型判断或弈子名。结果只标记录序号，不更改分组。缺时间戳的记录无法参与这项检查。

如果确认同一局在不同日期重播，给相关录像填相同的 `session`、`game` 或 `cluster`，按完整分组隔离后重新检查。若训练和留出集重叠，先排除泄漏再评估。未列出的录像仍需核实来源。

### 用本地透明参考图补充训练

先准备有权使用的本机透明 PNG。画布保留统一视野和相对尺寸，同一弈子的多张图来自不同实际观察角度。不要用头像、商店卡面、验证或测试录像制作参考图。清单的 `set` 取自本机赛季库，`roster` 是完整有序名单的摘要，与 `classifiers.fingerprint` 一致。每个 `heroes` 条目填写本季 `id`、`name` 和相对清单的 `views` 文件数组。只列有参考图的弈子即可。

```json
{"set":19,"roster":"替换为本机名单的 SHA-256","heroes":[{"id":"1554","name":"凯南","views":["views/front.png","views/side.png"]}]}
```

```powershell
$lib = 'GoldenSpatulaBuddy/data/library.json'
$dir = '.work/ml/ident19'
./tools/vision/train.ps1 -Python $python -Library $lib -IdentityViews "$dir/views.json" -IdentityRecords "$dir/records.json" -IdentityOutput "$dir/mixed.json"
./tools/vision/train.ps1 -Python $python -Library $lib -IdentityRecords "$dir/mixed.json" -IdentityCoverage
./tools/vision/train.ps1 -Python $python -Library $lib -IdentityRecords "$dir/mixed.json" -IdentityTrial views01 -IdentityRecipe wide-ema -IdentitySyntheticPercent 30
```

脚本在标注文件旁新建清单和同名目录，用程序绘制的场地、阴影和备战席背景生成 40 × 48 裁片。程序只读本机素材，保留原文件。模拟行必须标 `"synthetic": true`，只允许用于命名试验的训练集，不记录真实视角或对局。模拟样本占抽样权重的 1% 到 50%，默认 30%。真实数据必须同时有已知身份和拒识样本。覆盖表分列模拟数量，实战统计只数来自录像的裁片。用同一批独立录像比较增益，缺少独立正例的类别仍标为未验证。模拟覆盖不能代替场上、备战席和整局的验收。

### 准备与训练

1. 使用有权处理的 PC 客户端画面。确认赛季、回合条、键鼠提示与商店位置，排除手游和其他游戏。按整段录像划分训练、验证和测试，尽量把同一场对局或连续切片归入同一组。保留来源、时间点和标注依据，禁止将原始画面放进仓库。
2. 生成与程序相同的血条下方裁片，场上高为客户区的 12.1%，备战席为 11.6%，宽均为 5.6%，上边界在血条下方 1% 屏高处。按像素中心取样，保存为宽 40、高 48 的 PNG。可用 [DINOv2-small](https://huggingface.co/facebook/dinov2-small) 辅助归类，人工检查外观、形态和错分。聚类结果属于弱标注，不能替代游戏内确认。
3. 将裁片和 `records.json` 放在 `.work/ml/ident19/`。文件是 JSON 数组，示例行如下。路径相对标注文件，`zone` 的 `f` 和 `b` 分别代表场上和备战席，`label` 使用该赛季英雄 ID 字符串或拒识类 `?`。三个集合用 `train`、`valid`、`test` 区分。

```json
[{"source":"recording-01","time":90,"path":"raw/0001.png","zone":"b","label":"1554","split":"train"}]
```

4. 在项目根目录用文中同一 Python 环境运行以下命令。试验时加 `-IdentityTrial trial01`，模型写到 `.work/ml/identity-trials/trial01`，不覆盖同名试验。试验仍检查所有裁片的组别与冲突，只对验证集评分。可用 `-IdentityRecipe wide-ema -IdentitySeed 3186 -IdentityEpochs 84` 对照加宽网络、提高稀有类别与拒识类采样权重并对参数做指数移动平均的方案。报告记录训练方案、随机种子和最佳轮次。实验权重不能直接替换发布包。选定候选后用下方的独立评估命令复测。此模式只训练弈子模型，默认双线程 CPU。可选 `-IdentityDevice cuda`，开游戏时避免占用游戏显卡。

```powershell
./tools/vision/train.ps1 -Python $python -IdentityRecords .work/ml/ident19/records.json -IdentityEpochs 54
```

[训练入口](../tools/vision/train_identity.py)检查来源、重复与冲突、名单和图像尺寸，用验证集选择权重和拒识阈值，再用 CPU ONNX Runtime 评估。默认输出在 `.work/ml/identity`。检查 `metrics.json` 时区分有标注位置数、正确、错报和留空。拒识类也可能有遗漏标注，弱标注成绩不能代表全赛季命中率。

### 候选模型和现有模型同场复测

同一场直播拆出的几段录像或转载视频用相同的匿名场次编号 `session`。新标注请带上匿名整局编号 `game`、近重复分组 `cluster` 与视角 `view`（`own`、`opponent` 或 `unknown`）。同一场次、录像、整局、近重复组和相同像素不得分到不同集合。场次、整局或近重复组相同的录像合并计数，即使各段文件名不同。旧样本缺视角时只计入未知组。己方训练拒绝明确标为对手的裁片，对手画面只作独立复测。不要将旧模型的输出当成真值。

要在已有识别结果上补充新弈子，可以把原始训练目录传给 [补充识别试验](../tools/vision/identity_supplement.py)。旧目录需有审核过的权重、ONNX、名单和带录像划分的训练报告。单独安装的增强包不含私人训练记录。

```powershell
./tools/vision/train.ps1 -Python $python -Library $lib -IdentityRecords .work/ml/ident19/records.json -IdentityTrial extra01 -IdentityBase .work/ml/identity -IdentityRecipe wide-ema -BalanceZones
```

试验先核对原有录像的训练、验证和测试分组。原模型仍启用的名字保留原结果，只有空缺位置可以补名。停用类别的概率归入未知，其他类别的概率保持不变。新分类器只有按相同标准重新通过验证，才可独立补回这个名字。报告的 `supplement.withdrawn_primary_labels` 记录从原模型撤下的类别。

新名字至少要在两段训练录像中出现，合计八个不同画面，近重复组只计一次。模拟图不计入这个数。每个新名字从 99% 起单独选择阈值，场上和备战席各自至少要有两组独立验证录像补对名字，两个区域都没有新增错报，才会进入候选名单。导出后再用 CPU 逐个位置核对原结果和新增命中。报告中的 `supplement.validation_recordings_by_zone` 列出每个新增身份在场上和备战席通过验证的录像组数。同时保存可编辑权重 `identity.safetensors`，保留训练过但尚未开放的类别顺序。脚本从权重和赛季名单重建两组分类器，逐项检查类别映射、拒识阈值和重新导出的 ONNX 文件。这些门槛用于筛选候选，能否发布还要看留出录像、整盘回放、运行耗时和实战检查。

给上面的命令加 `-IdentityStability`，可在选定权重后复查裁片稍有偏移时的误认。只在命名试验中搭配 `-IdentityBase` 使用。脚本对每个验证位置做八个方向的一像素平移、两次小幅缩放和两次对比度变化。若新分类器把已知弈子判成另一个新身份且置信度达到 99%，就从候选中撤下这个输出类别。未核实名字的位置只能提高门槛或淘汰类别。变换图不计入命中数和独立录像组，也不参加训练。导出的 CPU 模型会重跑这些变换，结果写在 `supplement.stability`。实战每个位置仍只推理一次。

如果两个试验容易认错不同的弈子，可以让它们相互核对。用同一份标注清单、原模型和赛季库先训练两份不同的补名试验。下面以 `extra01` 和 `extra02` 为例，生成第三份独立候选。

```powershell
./tools/vision/train.ps1 -Python $python -Library $lib -IdentityRecords .work/ml/ident19/records.json -IdentityBase .work/ml/identity -IdentityAgreement extra01,extra02 -IdentityTrial pair01
```

程序核对两份试验的样本清单摘要、原模型、身份顺序、可编辑权重和导出文件。相同权重不能重复使用。两边认出同一名弈子时取较低置信度，意见不合时留空。用验证集重新选定可用类别和阈值，自动跑完十二种画面变换。原模型已经确认的名字仍有优先权。报告的 `parents` 保存两个输入的训练参数与文件摘要。两个分支在同一个 ONNX 会话中运行，会增加 CPU 开销，需复测整盘耗时。建议组合常规和加宽网络。导出后先核对桌面端的 2 MiB 模型限制，超过限制的组合不能进入评估。合并过程不使用留出集，也不会发布模型。

可选的 `-BalanceZones` 只调整同一类内部场上和备战席的抽样权重，输出到独立的 `.work/ml/identity-balanced/`。在训练前固定样本划分、标签和随机种子。每轮只在验证集上选择权重和拒识阈值。没有可用阈值、全部拒识或仍有误认的轮次不参加比较。候选报告的 `validation_by_id` 分开记录每个弈子在场上和备战席的识别结果，未知样本单列。最后才给选定的模型运行留出测试。用错例修改过模型后须准备新的留出录像。

```powershell
$common = @{
  Python = $python
  IdentityRecords = '.work/ml/ident19/records.json'
  Library = '.work/sync-test/library.json'
}
./tools/vision/train.ps1 @common -EvaluateIdentity -IdentityModel .work/models/identity
./tools/vision/train.ps1 @common -BalanceZones
./tools/vision/train.ps1 @common -EvaluateIdentity -IdentityModel .work/ml/identity-balanced -CompareReport .work/ml/identity-eval/identity.json
python -B tools/vision/test_identity_report.py
python -B tools/vision/test_identity_coverage.py
```

[离线报告](../tools/vision/eval_identity.py)保存在工作目录的 `identity-eval/<模型目录名>.json`，按场上、备战席、视角与英雄 ID 拆分。三项比率均保留分子和分母。分母为零表示未验证。已标明但模型没覆盖的英雄仍算漏认或报错。待复核项只写标注文件中的零起始序号与身份 ID。模型文件、名单或阈值无效时拒绝评测。覆盖报告和评测都按当前赛季规则排除停用的身份，在 `withdrawn_ids` 标出编号。计算置信度时保留完整输出列，停用项得分最高时留空。对比须使用相同的标注、留出裁片和名单。

按录像 `source`、对局 `game` 和近重复组 `cluster` 隔离训练、验证和留出样本。用 `view` 区分己方（`own`）、对手（`opponent`）和未知（`unknown`）。旧标注缺少分组或视角时，报告明确保留未知。己方模型的训练清单不能混入对手画面。只有验证或留出样本中出现的身份不能据此新增为可识别类别。

场上与备战席都要有独立正负例。分别检查认对数、把一名弈子错报成另一名的次数、给负例报出名字的次数。按两区和各视角逐项核对，任何一项退步都不通过。对比报告的 `paired` 按原标注行逐个配对，列出新增命中、丢失的正确名字、新增错名和新增未核实名字。即使合计分数上升，出现新的误判或丢失原有命中也不会通过。至少一项改善，才进入整盘回放验证。还要检查关键牌是否有样本、实际买入和合星确认、错误切盘以及提示时机。这里的命令不会安装、打包或登记模型。

### 本机验证和回退

先把审核过的 `identity.json` 和 `identity.onnx` 放到 `.work/models/identity/`，保留匹配的 `.work/models/vision/`。按[开发与测试](DEVELOPMENT.md)准备回放，再运行下列命令，分别检查原生 2K 完整流程与十个位置的推理耗时。计时包括小图解码和预处理，不含抓屏、OCR 和画面渲染。

```powershell
cargo test --release --locked --manifest-path src-tauri/Cargo.toml identity_ -- --ignored --nocapture --test-threads=1
```

对照候选时保留原模型目录。2K 回放同时运行原模型和候选，按同帧血条、格子和裁片核对原有名字是否保留，分别报告新增命中与尚待核对的名字。只在测试进程中设置 `BUDDY_IDENTITY_TRIAL`，值为上面 `-IdentityTrial` 的名称。测试从 `.work/ml/identity-trials/` 的对应子目录读取两份文件，复核名单、摘要和输出形状。候选缺失或校验失败时测试报错。普通构建不读取这个变量。

```powershell
$previous = $env:BUDDY_IDENTITY_TRIAL
try {
    $env:BUDDY_IDENTITY_TRIAL = 'trial01'
    cargo test --release --locked --manifest-path src-tauri/Cargo.toml identity_ -- --ignored --nocapture --test-threads=1
} finally {
    $env:BUDDY_IDENTITY_TRIAL = $previous
}
```

另有[带标注的棋盘对照](../src-tauri/src/identity_replay.rs)。保留上面的候选变量，测试名换成 `paired_board_names`。它使用 `.work/datatft-test` 的赛季库、原有模型和 `.work/ml/identity-replay/` 中的本机去标识化棋盘与 `labels.json`。保留原始分辨率，遮住棋盘外的身份、聊天和直播区域。每个标注依次为血条中央的原图横坐标、上沿纵坐标、场上或备战席、弈子编号。无法核实的名字填 `?`。

```json
{"set":19,"frames":[{"file":"board-01.png","labels":[[901,425,"f","1554"],[605,693,"b","?"]]}]}
```

多批样本可按录像分目录存放。例如将另一场录像和标注放入 `identity-replay/game02/`，运行测试前设置 `$env:BUDDY_IDENTITY_REPLAY = 'game02'`。用完清除该变量即可重新读取顶层样本。测试输出 `identity_by_label`，按标注编号列出场上、备战席两组识别计数。原模型的错名与未核实名字看 `baseline`，候选新增的看 `review`，星级读数与标注不一致看 `badge`。日志只列从 1 开始的帧序号、标注序号及核对结果，两个模型相同的错误只列一次。`?` 表示未核实的位置。星级试算只看分区汇总。

要报告独立回放成绩，先用[来源核对工具](../tools/vision/replay_sources.py)和两份模型的实际训练清单检查。每个 `labels.json` 顶层填匿名 `source`，一批有多段录像时按帧填写。已知的 `session`、`game`、`cluster` 分别对应直播、整局和近重复组，标识规则和训练清单保持一致。文件名、画面相似和模型预测都不能替代来源。

```powershell
& $python -B tools/vision/replay_sources.py --records .work/ml/ident19/records.json --records .work/ml/ident19/expanded.json .work/ml/identity-replay/game02/labels.json .work/ml/identity-replay/game03/labels.json
```

命令只输出批次序号和数量。与训练或验证集同组、标注位置裁出的弈子像素完全相同、不同批次间同组或共享画面与裁片时，命令会失败。把重合的批次单列做回归。`linked_to_test` 与 `known_test_pixels` 标出用过的测试材料，不算新的留出录像。`repeated_frames` 表示本批次重复帧数。`missing_groups` 记录缺少直播、整局或近重复信息的帧数，不能把缺失当作独立证据。工具按标注坐标裁图，无法排除坐标偏移、重新压缩或未登记的同局片段。

可以在每帧加入和标注逐项对应的 `stars` 数组。用 1 到 3 标出目视核对的星级，无法辨认填 0。测试会单独统计已读错星级的位置。对原先没有读出星级的位置，额外试算补对星级后能多认对几名、又会认错几名。试算使用独立缓存，不改变模型对照结果或真实读盘。

要核对冻结的星级模型，可在上述身份对照测试中加设 `$env:BUDDY_BADGE_TRIAL = 'star01'`。这个名字对应 `-BadgeRecords` 训练和评测时的实验目录。每帧必须有 `stars`，支持 1280 × 720、1920 × 1080 和 2560 × 1440。测试从检测到的血条截取徽标，只补读原先星级和名字都空缺的位置。另行记录补对的星级、同时认对星级和身份的位置、冲突与无法核对的新增结果。试算结束后清除变量。普通构建、增强包和实战读盘都不读取这份候选。

有星级标注的回放还会按原有模型、候选身份模型和可选的星级模型分别统计合星条件。每帧每个弈子只算一次。用原生置顶窗口的持牌核对逻辑试算「如果再来一张，能否升到两星或三星」，并逐一核对参与合星的位置。缺标注单列，不假设商店有牌、余额足够或玩家已经购买。同一局的连续帧可能对应同一次机会，计数不能当作实际买入或提示次数。

未标注区域出现新名字或补出了星级，或新增结果与标注冲突、无法验证时，对照测试会报错。请独立补充标注或另采整局样本，不能把模型猜测写回标注。

两份模型共用定位和星级结果。场上、备战席分别列出没找到血条、未读出星级、已认对和新增误认的位置数。未标注区域的新增名字单独计数，不能按误判或命中计算。这个测试不包含场景判断、跟踪、买入确认或局内时延。


记录两组测试的场上和备战席命中数、错名数、未标注位置的输出数以及 CPU 用时。即使测试命令通过，任何区域出现更多错名、更多未经确认的输出或更少命中，都要先查明原因。

单独调试时可将这两个文件放入程序旁的 `models/identity/`，优先加载已通过校验的包内模型。程序核对格式、赛季、整份名单、类别顺序及权重摘要，通过已验证的视觉运行库按需加载，一次只用一个 CPU 线程，缓存最近 48 个精确裁片的结果。移走手动目录不影响已安装的增强包。原始训练检查点、录像、标注和测试目录禁止上传。

## 离线实验

[场景](../tools/vision/train_scenes.py)和[星级](../tools/vision/train_badges.py)独立训练，均不写入客户端的模型目录。每个新实验换一个 `-Experiment` 名称，沿用已安装的训练依赖，产物保存在 `.work/ml/experiments/<名称>/`。只用自己有权处理的匿名素材。以下示例的三个阶段需要按顺序单独执行，中间先核对标注。

训练结束后冻结阈值、模型与权重，留出评测只做一次。[评测保护](../tools/vision/frozen_run.py)在开始前核对摘要并占用报告文件名，防止两个进程重复评测。若写报告时中断，先确认进程已退出。只有正式报告缺失、`.pending` 文件可解析且与对应的 `.sha256` 一致，才能去掉 `.pending` 后缀恢复报告。其他情况请恢复已验证的备份，或改用新的独立留出集。

### 场景切换

清单是 UTF-8 JSON，包含 `schema: 1`、标注版本 `label_version` 和 `rows` 数组。只接收脱敏后的 128 × 64 RGB PNG。按左上、右上、左下、右下放四张 64 × 32 局部图，依次是返回己方按钮、阶段指示、回放控件和右栏高亮边缘。最后一张只留左右各 8 列，中央 48 列涂黑。下例是一条记录的结构。

```json
{"source":"clip-01","game":"g-01","cluster":"n-01","path":"001.png","ms":1200,"width":2560,"height":1440,"split":"train","origin":"native","reviewed":true,"baseline":false,"view":"own","phase":"prep","mode":"live","visibility":"clear"}
```

- `source`、`game`、`cluster` 分别是录像、整局和近重复组的匿名编号，不能跨集合。时间从录像开始算，宽高记录原图。来源分 `native`、`letterbox`、`scaled`、`synthetic`。
- `reviewed` 标记是否已核对，`baseline` 是原规则是否撤回。视角、阶段、模式依次用 `own/opponent`、`prep/combat`、`live/replay`，都允许 `unknown`。可见性分 `clear`、`transition`、`covered`。
- `prepare` 先检查来源隔离与分组覆盖，`fit` 仅以训练和验证集选择模型与阈值。冻结后才用 `evaluate` 检查留出集的漏撤、误撤和撤回时机。模拟和原生分开报告。候选最多建议撤回，不能解除回放隔离或恢复己方提示。

```powershell
$scene = @{Python=$python; SceneRecords='.work/ml/scene-data/records.json'; Experiment='scene-01'}
./tools/vision/train.ps1 @scene -Step prepare
./tools/vision/train.ps1 @scene -Step fit
./tools/vision/train.ps1 @scene -Step evaluate
```

### 星级徽标

使用身份标注清单的录像来源与分组。每个 `raw/<来源>-<帧>-<序号>.png` 对应一张 `views/` 下的同名 JPG。按下表核对原生尺寸。训练只取左上角的徽标区域，统一缩放至 40 × 26。颜色规则在原尺寸下对照。报告按分辨率、场上和备战席分开统计，不能用一档的成绩代替其他尺寸。身份小图里没有完整徽标。

| 游戏画面 | 场上裁片 | 备战席裁片 | 血条上沿偏移 |
| --- | --- | --- | --- |
| 1280 × 720 | 83 × 100 | 83 × 96 | 6 像素 |
| 1920 × 1080 | 127 × 150 | 127 × 145 | 10 像素 |
| 2560 × 1440 | 169 × 201 | 169 × 194 | 13 像素 |

```powershell
$badge = @{Python=$python; BadgeRecords='.work/ml/ident19/records.json'; Experiment='badge-01'}
./tools/vision/train.ps1 @badge -Step prepare
# 只看 train 和 valid 拼图，填写 badges/labels.json
./tools/vision/train.ps1 @badge -Step fit
# 冻结后再看 test 拼图并补齐留出标注
./tools/vision/train.ps1 @badge -Step evaluate
```

PC 端在 1280 × 720 和 1920 × 1080 下额外核对单箭头、银色菱形和金色双箭头。伤害数字挡住银色上缘与色带时，颜色冲突就保留位置，星级待核对。仅凭金色边缘不认三星。其他尺寸沿用原判定。这里不加载实验星级模型。

压缩可能让一星色带只剩一个混色像素。常规识别没有结果时，先要求完整血条和上下边缘通过检查，再核对铜色尖角、中间凹口、金属条和暗边。有银色、金色反例或疑似双箭头就放弃补读。仅靠这组轮廓补出一星时，身份模型的分数还须达到 0.99995 且满足模型自己的门槛，缓存命中也要复核。这是模型分数阈值，不能换算成实战准确率。

每个集合单独从 0 编号。星级 `star` 填 1、2、3，不可辨或无弈子填 0，未核实留空。核对来源 `reviewer` 区分 `human` 与 `assistant-visual`。离线裁片只用色带规则做对照。整盘回放另用原生血条和徽章轮廓核验。真实拒识、模拟遮挡、场上、备战席分别验收，缺少独立正例就标未验证。星标判断还需通过整盘定位、持牌和升星时序核验。

## 如何判断效果

- 压缩包中实际可用原图 177 张，训练 149 张共 1,994 个框，验证 19 张共 217 个框，留出测试 9 张 2560 × 1440 图片共 116 个框。部分画面包含视频字幕和黑边。40 轮微调后的导出模型在留出集上命中 92 个框，误检 11 个，漏检 24 个。置信度阈值 0.48，NMS 阈值 0.45，匹配 IoU 至少 0.50。运行时补漏还要求置信度至少 0.62 和己方血条。
- 本次 S19 卡名模型用 10,751 张合成字图训练 24 轮。1,504 张已知名测试字图中，最高分分类正确 1,367 张。加上 288 张负样本，按 0.995 分数阈值接收 1,187 张，其中 1 张错误。应用再做字宽和长度筛选。合成指标不能替代游戏实测。
- Rust 的 `local_models_2k` 验证真实 DLL 加载、名单变更、模拟五格和部分遮挡、无己方血条时拒绝补框。只有在本地测试模型包和对应素材存在时执行。对照测试可在独立工作目录不安装模型包运行同一套样本。
- 游戏帧率需要在同一分辨率、画质和场景下分别测量关闭助手、普通识别和增强识别的游戏帧时间。单次推理耗时不代表游戏掉帧。现有测试未验证 S19 实战的三维英雄分类或游戏帧率。

## 小字号卡名训练

只训练候选卡名模型时，指定当前赛季库和未使用过的试验名。下面的命令复用本机 Python 环境。没有可用 GPU 时把 `cuda` 改为 `cpu`。

```powershell
./tools/vision/train.ps1 -Python $python -NameTrial small01 -NameDevice cuda -Library .work/datatft-test/library.json
```

[训练脚本](../tools/vision/train_shop_names.py)先将字形缩到游戏中的像素高度，再模拟模糊、亮度和压缩，按快读的两种取样方式生成输入。使用独立字体评估小、中、大三档，分开报告拒识样本和判错数量。结果、可编辑权重、ONNX 和完整名单写入 `.work/ml/name-trials/small01/`。导出后用 CPU 复核图和原网络的输出。合成字形的分数只用于训练对照，不能代替录像验证。该命令不安装模型，不覆盖已有试验和增强包。

## PC 商店连续快读

在仓库根目录准备 `.work/datatft-test/library.json`、本季测试增强包 `.work/models/vision` 和一段脱敏素材。每段使用独立的 `.work/ml/shop-replay/<片段名>/` 目录。PNG 只保留游戏客户区从 `floor(高度 × 0.73)` 开始的下沿，原宽不变。遮掉无关内容，保留卡框、金币和五个完整卡位。首帧须能定位商店，后面可包含拖牌、卖牌和遮挡。按原始采样顺序写同目录的 `labels.json`，例如下列三帧。

```json
{
  "set": 19,
  "width": 1920,
  "height": 1080,
  "frames": [
    {"file":"001.png","ms":0,"gold":52,"slots":["1563","1563","","3558","4550"]},
    {"file":"002.png","ms":65,"gold":null,"slots":["1563","?","","3558","4550"]},
    {"file":"003.png","ms":130,"gold":null,"slots":null}
  ]
}
```

时间戳按毫秒严格递增。弈子 ID 须在当季名单内。空字符串代表核实的空槽，问号表示单格无法核对，整排被挡时将 `slots` 设成 `null`。读不清金币也填 `null`，不能用前一帧余额补齐。

```powershell
$env:BUDDY_SHOP_REPLAY = 'shop01'
cargo test --manifest-path src-tauri/Cargo.toml --release pc_shop_sequence -- --ignored --nocapture
```

只在本机测试进程加载。首帧预热小模型后清空快读结果，整段禁用异步补读。每次同格新出现的卡牌记一次，持续出现的相同牌不重复累计，换槽或重新露出会重新计数。报告区分首帧命中、130 毫秒内命中、完整五格、缺读、误读、未核对槽位有结果和整排遮挡后的残留。时间按素材时间戳计算，`cpu_p95_us` 只统计本机快读调用。游戏中从来牌到标记显示的时间要另外核对绘制回执。设置 `BUDDY_SHOP_TRACE=1` 可在本机逐项核对读数变化。素材和日志不提交。

在同一段素材上做对照时，先跑一次原模型，再设置 `$env:BUDDY_NAME_TRIAL = 'small01'` 重跑，结束后用 `Remove-Item Env:BUDDY_NAME_TRIAL` 清除。测试进程验证候选的摘要、名单与输出维度，只补读原模型没认出的卡名。离线回放还会把连续两次读数放到同一份模拟棋盘和备战席上，核对空槽和实际扣款能否匹配。持牌不变时不允许确认购买。此项检查没有观测真实购买或合星。

## 本机 2K 回放对照

用同一个 release 测试程序、相同的 2560 × 1440 素材和隔离的数据目录，按基础、增强、增强、基础的顺序各跑两组。基础目录没有附加模型。下表为两轮的耗时范围，单位为毫秒。强制重读会跳过限频，游戏正常运行时按画面变化和时间间隔触发。

| 测试项 | 基础识别 | 加载增强包 |
| --- | ---: | ---: |
| 模拟商店的五格首次变化，每轮 1 次 | 7.01–7.23 | 1.49–1.53 |
| 商店不变，每轮 100 次取平均 | 0.091–0.101 | 0.092–0.093 |
| 仅商店交替变化的完整读盘，每轮 18 次取平均 | 8.58–8.89 | 9.06–9.08 |
| 轮换三张棋盘的常规读盘，每轮 18 次取平均 | 82.12–83.23 | 84.12–84.73 |
| 强制重读完整棋盘，每轮 18 次取平均 | 94.20–125.57 | 123.27–126.71 |

在一张公开画面缩放到 2K 后，单次棋子定位的 15 次平均耗时为 28.8 毫秒。正常画面识别到 8 枚棋子。在同一张图上人为遮挡部分血条后，血条路径单独检出 0 枚，结合模型恢复 6 枚，均与原位置对应。该结果只描述这组实验。

## 发布增强包

维护者在隔离目录中验证训练结果后，核对[打包脚本](../tools/vision/package.py)中的 `REVIEWED` 输入摘要、[包内说明](../tools/vision/PACK.md)中的适用赛季和覆盖范围，以及[第三方许可](THIRD_PARTY.md)。脚本读取程序版本和卡名表赛季，自动在增强包的使用说明中写入版本号。重新训练后要先审核模型和对应检查点，再更新摘要。只加载来源可核验的检查点。

格式 2 同时审核两组分类器、可编辑权重、名单和拒识阈值。默认工作目录为 `.work/ml/identity` 和 `.work/ml/augments`。也可用 `-IdentityModel` 和 `-AugmentModel` 指向已审核的训练输出。下面以 S19 的工作目录为例。

```powershell
& $python -B tools/vision/test_package.py -v
$models = @{ IdentityModel = '.work/ml/ident19/run3'; AugmentModel = '.work/ml/hex19/official' }
./tools/vision/train.ps1 -Python $python -CheckVision @models
./tools/vision/train.ps1 -Python $python -VerifyOnly -PackageVision @models
```

脚本重跑定位评估，从已核验的文件生成独立的 `dist/GoldenSpatulaBuddy-Vision-vX.Y.Z-SNN.zip` 和同名 `.sha256`。首次打包会从 PyPI 下载并校验对应版本的 Ultralytics 源码。定位模型导出说明中的本机路径会被移除。训练参数另存为 safetensors，原始检查点、训练画面和用户目录不进包。

在对应标签的独立工作树中，向空的 `.work/` 先解压程序，再解压增强包。核对原文件未改变、清单与赛季匹配。按[测试范围](DEVELOPMENT.md#测试范围)准备 `.work/sync-test/library.json`、`.work/full-sim.png` 和 `.work/full-board_ingame.png`，运行下列测试。

```powershell
cargo test --release --locked --manifest-path src-tauri/Cargo.toml local_models_2k -- --ignored --nocapture
```

照包内说明还原参数，复核推理结果。将 ZIP 和校验文件追加到对应 GitHub Release，重新下载并核对摘要。保持原标签和程序附件不变。

### 登记自动更新清单

将从正式发布页回下载的 ZIP 和校验文件放到同一目录。在仓库根目录运行[登记工具](../tools/vision/register.py)，把示例文件名和修订号换成实际值。

```powershell
$zip = '.work/download-v131/GoldenSpatulaBuddy-Vision-v1.3.1-S19.zip'
& $python tools/vision/register.py $zip --revision 2 --check-only
& $python tools/vision/register.py $zip --revision 2
```

检查 [index.json](../tools/vision/index.json) 的差异后再提交到 main。工具验证附件、清单、运行库、赛季名单、强化图标组、身份标签、源码与权重摘要。格式 2 额外校验完整强化名单的指纹。客户端按格式、赛季和完整名单指纹选择修订号最高的记录。指纹使用按字符串 ID 排序的 `[ID, 名字]` 数组，以无空白 UTF-8 JSON 计算 SHA-256。同名单的更新递增修订号，在新标签下发布，旧附件和旧记录保持不变。换季或名单变化后可从 1 开始。模型输入输出、运行库或加载协议有不兼容变化时，使用新格式并先发布支持该格式的客户端。

## 排查加载问题

自动安装的模型位于 `models/vision-auto/`，手动放入 `models/vision/` 的内容保留。检查失败可以在设置页重试。若一直失败，请确认程序目录可写、磁盘空间充足，且 GitHub 的清单与 Release 附件可以访问。

下载完成后先比对文件大小和 SHA-256，只将运行文件与许可说明解压到独立目录。安装器检查清单、运行库的内置摘要、赛季名单和包内源码文件摘要，加载对应格式的模型试算，通过后再原子替换 `active.json`。原目录在切换时仍然可读。模型包的可编辑权重和源码在对应的 Release 附件中。私人训练目录、游戏画面和额外模型文件不进 Git、基础安装包或便携包。相关来源见[第三方说明](THIRD_PARTY.md)。
