# 第三方组件与数据来源

除另有声明的组件外，本项目的自有代码和文档采用 [MIT + NO CLAUDE License (MITNC-1.0)](../LICENSE)。许可文本采用 [The Shop 发布的 1.0 版](https://github.com/the-shop/mitnc/blob/v1.0/LICENSE)，仅替换版权人。该版本允许未被排除的使用者商用，具体授权范围和再分发条件见原文。

[v1.4.2](https://github.com/iamKyun/Golden-Spatula-Buddy/blob/v1.4.2/LICENSE) 及此前已经按 MIT 发布的副本保留当时的授权。内置模型、随模型提供的训练源码和可编辑参数遵循下表及随附的独立许可。第三方组件和外部服务保留各自的版权、许可和使用条件。

## 随程序分发

| 组件 | 来源与说明 |
| --- | --- |
| 思源黑体 Source Han Sans CN Variable 2.005 | [Adobe 发布的简体中文可变字体](https://github.com/adobe-fonts/source-han-sans/blob/2.005R/Variable/WOFF2/TTF/Subset/SourceHanSansCN-VF.ttf.woff2)原版 WOFF2 文件，供主窗口选择。[SIL OFL 1.1 与版权声明](../ui/fonts/SourceHanSans-LICENSE.txt) |
| 思源黑体 Source Han Sans CN Heavy 2.005 | [Adobe 简体中文字体](https://github.com/adobe-fonts/source-han-sans/tree/release/SubsetOTF/CN)中的原版 `SourceHanSansCN-Heavy.otf`，用于局内行动提示、重点数字和主窗口原版样式的标题。[SIL OFL 1.1 与版权声明](../ui/fonts/SourceHanSans-LICENSE.txt) |
| 资源圆体 Resource Han Rounded CN Medium 0.990 | [CyanoHao 简体中文发布包](https://github.com/CyanoHao/Resource-Han-Rounded/releases/tag/v0.990)中的原版 `ResourceHanRoundedCN-Medium.ttf`，用于主窗口原版圆体和局内教练正文。[SIL OFL 1.1 与版权声明](../ui/fonts/ResourceHanRounded-LICENSE.txt) |
| MobileNetV3-Small 特征模型 | [timm 原始权重](https://huggingface.co/timm/mobilenetv3_small_100.lamb_in1k) · [t9749 ONNX 导出](https://huggingface.co/t9749/mobilenetv3-small-features-onnx)。仅重命名，见 [模型说明](../models/说明.txt) 与 [Apache-2.0](../models/LICENSE-Apache-2.0.txt) |
| Rust 依赖 | [Cargo.lock](../src-tauri/Cargo.lock) 固定版本。[打包工具](../tools/notices.cjs)从 Cargo 依赖元数据及源码包整理许可文本和对应源码链接，写入安装版和便携版的 `THIRD-PARTY-NOTICES.txt` |
| WebView2 | [webview2-rs](https://github.com/wravery/webview2-rs) 绑定及 Microsoft WebView2 SDK 1.0.3800.47 加载器。[绑定许可](../tools/licenses/webview2-rs-MIT.txt) · [SDK 许可](../tools/licenses/WebView2-LICENSE.txt) · [SDK 声明](../tools/licenses/WebView2-NOTICE.txt) |
| Windows 安装程序 | 使用 [NSIS 3.13](https://nsis.sourceforge.io/) 和 zlib 压缩模块，编译器取自 [Tauri 的二进制发布包](https://github.com/tauri-apps/binary-releases/releases/tag/nsis-3.13)。安装器核心和 zlib 模块采用 zlib/libpng 许可，原始版权和许可说明随安装版写入 `NSIS-LICENSE.txt`。便携版不包含 NSIS |

升级依赖后请检查未附许可文件的 crate、WebView2 Loader 的 SDK 版本与实际文件，以及生成的第三方声明。Windows 系统运行时由用户系统提供。

## 内置识别模型与本地训练

安装版和便携版的 [models/builtin](../models/builtin/) 目录包含五个识别模型、CPU 运行库和许可。源码与可编辑权重一并保存在 [source.zip](../models/builtin/source.zip)。应用根目录的许可不替代模型目录中的许可。本仓库按同样的独立许可提供随模型打包的训练脚本，定位模型的对应源码按 AGPL-3.0 提供，独立原创分类器的对应源码按 [MIT](../models/builtin/MIT.txt) 提供。训练集、玩家截图和训练时使用的系统字体不随应用分发。详见[模型说明](../models/builtin/README.md)和[训练与验证](VISION.md)。

| 用途 | 来源 |
| --- | --- |
| 棋子定位 | [Carey8175 的金铲铲 S13 标注集](https://huggingface.co/datasets/Carey8175/spatula_s13_yolo_detection) 的数据卡标注 Apache-2.0。游戏画面及素材仍归各权利方所有 |
| 模型微调 | [Ultralytics YOLO11](https://docs.ultralytics.com/models/yolo11/) 和 [基础权重](https://github.com/ultralytics/assets/releases/tag/v8.4.0)。微调后的定位权重按 [AGPL-3.0](https://www.ultralytics.com/license) 提供，附可编辑参数、训练脚本和对应版本框架源码 |
| 卡名分类 | 内置 S19 模型训练时使用的历史 DataJ 名单和本机 Windows 中文字体。本机合成训练字图，原创卡名模型按 MIT 提供 |
| 已选强化与弈子身份 | 本项目从零训练的分类器和对应的可编辑参数按 MIT 提供。内置 S19 模型训练时的强化图标来自 DataJ 与[腾讯官方图鉴](https://jcc.qq.com/ingame/#/view-buff-mode19s20-l3)，弈子身份训练使用公开 PC 录像的局部弱标注。图标、视频、画面、标注和原始检查点不随包分发，原始资料归各权利方所有。详见[模型说明](../models/builtin/README.md) |
| 文本识别 | [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR) 的 PP-OCRv4 中文识别权重，取自 [RapidOCR 的 ONNX 包](https://pypi.org/project/rapidocr-onnxruntime/1.4.4/)，按 [Apache-2.0](https://github.com/RapidAI/RapidOCR/blob/main/python/MODEL_LICENSES.md) 提供 |
| 推理 | [ONNX Runtime](https://github.com/microsoft/onnxruntime/tree/v1.22.1) 的 Windows x64 CPU DLL，附上游许可。Rust 端使用 [ort](https://github.com/pykeio/ort) 动态加载 |
| 跟踪思路 | [ByteTrack](https://github.com/FoundationVision/ByteTrack) 的高低分两步关联。Rust 实现使用位置预测和双向唯一外观匹配，不依赖上游跟踪器 |

## 运行时访问

- 自动检查或在「设置 → 关于」手动检查应用更新时，搭子从 [GitHub Releases](https://github.com/iamKyun/Golden-Spatula-Buddy/releases/latest) 查询最新正式版。选择下载后，程序按当前安装方式获取安装包或便携包并在本机校验。
- [腾讯官方图鉴](https://jcc.qq.com/ingame/#/view-buff-mode19s20-l3)用于本机核对强化、弈子解锁条件、装备和羁绊。用于训练的图标、原始表和未经审核的训练产物保留在维护者本机。处理方法见[图鉴维护](OFFICIAL_CATALOG.md)。
- [DataTFT 阵容榜](https://jcc.datatft.com/comps)提供版本、阵容码、阵容榜和对局统计。[赛季资料库](https://jcc.datatft.com/database)提供弈子、技能、羁绊、解锁、强化、装备和商店概率。图标按需缓存到本机，来源包括 DataTFT 和[游戏官方图鉴](https://jcc.qq.com/ingame/#/view-buff-mode19s20-l3)。
- 搭子根据成型名单、解锁要求和当前持牌在本机推算运营建议。攻略中的站位和过渡只供参考。
- S19 的解锁与棱彩任务规则依据[赛季公告](https://weibo.com/ttarticle/p/show?id=2309405371782596264153)。[开季运营参考](https://post.smzdm.com/p/az8zx6p5/)按版本与阵容筛选。[薇恩的解锁说明](https://shouyou.3dmgame.com/gl/645250.html)仅用于补充该补丁缺失的星级数。程序不抓取这些网站的全文。
- 如启用 AI 教练，模型由用户指定的 OpenAI 兼容服务提供。密钥和配置不会随源码或发布包提供。

## 参考项目

感谢 [金铲铲本地助手](https://github.com/whossyourrddady/jcc-local-assistant)和[金铲铲对局助手](https://github.com/Lucusmaster/jinchan-tft-assistant) 提供的设计参考。开发时用到的外部测试画面与其他项目的工作副本均不随仓库或发行包分发。

游戏名称、角色、图标等归各自权利方所有。金铲铲搭子与游戏发行商及数据网站无隶属关系。
