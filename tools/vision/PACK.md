# 金铲铲搭子视觉增强包 · S19

适用于金铲铲搭子 1.3.1 Windows x64。这是格式 2 的 S19 增强包，同时提供棋子定位、商店卡名、中文补读、已选强化图标和部分弈子身份识别。搭子按赛季和完整弈子、强化名单自动匹配，进度见「设置 → 数据与更新」。早期客户端仍可获取格式 1 的增强包。

需要离线安装时，先核对 ZIP 与同名 SHA-256 校验文件，退出搭子，备份原有的 `models/vision/`，把 ZIP 中的 `models` 文件夹合并到程序所在目录。确认 `GoldenSpatulaBuddy.exe` 旁边有 `models/vision/manifest.json`。保留原有的 `models/mobilenet.onnx` 和其他手动模型目录。重新启动，读到有效备战棋盘后，在外观校准页查看已加载的模型。

程序在本机按需加载模型，无需安装 Python、CUDA 或配置 AI。自动安装的运行文件位于 `models/vision-auto`。完整源码及可编辑权重可从 [GitHub Releases](https://github.com/iamKyun/Golden-Spatula-Buddy/releases) 的增强包中获取。遮挡、缩放和赛季变化都可能影响识别，请以游戏画面为准。

## 两个新模型能做什么

- 已选强化图标模型覆盖 368 条强化，按图案分为 298 组。相同图案可能对应不同等级，例如投资+和投资++。缺少其他证据时只认系列，可在「对局工具 → 强化 → 本局已选」补记。未确认的三选一不会直接当作已选强化。
- 弈子身份模型仅覆盖 94 条赛季名单中的 22 个类别。在己方备战阶段，为有血条、星级明确且身份未知的场上和备战席位置补名字。模型可能漏认或误认。低置信度会留空，模型结果不会写入外观校准。

## 内容和许可

- `board.onnx` 和 `source/board.safetensors` 为 iamKyun 在 2026 年基于 [Ultralytics YOLO11n](https://github.com/ultralytics/assets/releases/tag/v8.4.0) 微调的棋子定位模型，按 GNU AGPL-3.0 分发。原模型与框架版权归 Ultralytics 及其贡献者。改动包括合并为单一棋子类别、微调、导出 512 × 288 ONNX 和清理路径元数据。模型只给出位置，不能区分英雄身份和阵营。详见 `Ultralytics-AGPL-3.0.txt` 和 [上游许可说明](https://www.ultralytics.com/license)。
- 定位训练使用 [Carey8175 的 S13 标注数据](https://huggingface.co/datasets/Carey8175/spatula_s13_yolo_detection/tree/afca42540aca3952b3b7dbf73ee3ac074dd69100)，数据卡标注 Apache-2.0。训练时去除预增强副本及英雄类别。包内没有该数据集或玩家截图。
- `names.onnx` 是使用 94 位 S19 弈子名的合成字图训练的商店卡名分类器。`names.json` 仅含赛季、ID 与卡名映射，名单来自 [DataJ](https://www.dataj.cc/comp)。卡名分类器及独立原创代码按 MIT 提供，见 `MIT.txt`。游戏名称和素材归原权利人所有，不含字库文件。
- `augments.onnx` 与 `identity.onnx` 是本项目从零训练的两个分类器。各自同名 JSON 仅提供格式、赛季、标签、拒识门槛和模型摘要。本项目原创分类器、对应可编辑参数及原创代码按 MIT 提供。强化训练参考 [DataJ](https://www.dataj.cc/comp) 和[腾讯官方图鉴](https://jcc.qq.com/ingame/#/view-buff-mode19s20-l3)的图标。弈子身份训练使用公开 PC 录像的局部弱标注。包内没有图标、视频、截图、裁片、标注清单或原始训练检查点。游戏素材和录像仍归原权利人所有。
- `rec.onnx` 为 [RapidOCR 1.4.4](https://pypi.org/project/rapidocr-onnxruntime/1.4.4/) 携带的 `ch_PP-OCRv4_rec_infer.onnx`，只改了文件名。上游模型版权归 Baidu 及相关 PaddleOCR 权利人，按 Apache-2.0 分发。详见 `Apache-2.0.txt` 与 [RapidOCR 模型说明](https://github.com/RapidAI/RapidOCR/blob/main/python/MODEL_LICENSES.md)。
- `onnxruntime.dll` 来自 Microsoft [ONNX Runtime 1.22.1](https://pypi.org/project/onnxruntime/1.22.1/) 的 Windows x64 CPU 包。见 `ORT-LICENSE.txt`、`ORT-ThirdPartyNotices.txt` 和 `ORT-Privacy.md`。

## 修改和复现

定位模型及其对应源码按 AGPL-3.0 提供，保留各独立组件原许可。包内 `source` 含训练、导出和评估脚本、可编辑权重与上游 ultralytics 8.4.260 源码归档。开发者可使用以下方式载入微调参数。请在 `models/vision` 目录运行，使用上述版本的 Ultralytics 及 safetensors 0.8.0。

```python
from pathlib import Path
from source.tools.vision.restore_board import restore_board

model = restore_board(Path("source/board.safetensors").read_bytes())
```

微调保留了原模型分类分支的 80 个中间通道，最终只输出一个棋子类别。还原脚本先重建这一结构，再严格载入包内参数。

### 复核两个分类器

在 Windows x64 的 Python 3.12 环境复验时使用 PyTorch 2.14.1、NumPy 2.5.4 和 `source/tools/vision/requirements.txt` 所列版本。以下示例在 `models/vision` 目录执行，仅用包内纯张量、映射和源码还原网络并重新导出。不同的导出器版本可能产生不同的文件摘要。

```python
import hashlib
import json
import sys
from pathlib import Path

sys.path.insert(0, "source/tools/vision")
from classifiers import export, restore

for name in ("identity", "augments"):
    spec = json.loads(Path(name + ".json").read_text(encoding="utf-8"))
    weights = Path("source", name + ".safetensors").read_bytes()
    network = restore(name, weights, spec)
    graph = export(name, network)
    assert graph == Path(name + ".onnx").read_bytes()
    assert hashlib.sha256(graph).hexdigest() == spec["sha256"]
```

如需自行训练，使用具备相应权限的资料，按[训练和评估](https://github.com/iamKyun/Golden-Spatula-Buddy/blob/main/docs/VISION.md)准备本地赛季库、图标或分组标注。强化训练采用 1,800 步、批量 256、随机种子 1902 和 24 × 24 RGB 输入，包含同图分组与拒识类。弈子训练采用 CPU 54 轮、批量 64、随机种子 1923 和宽 40 高 48 的 RGB 输入，按录像分组留出验证与测试。重新训练使用不同样本时，不能期待得到相同权重。

[完整应用源码](https://github.com/iamKyun/Golden-Spatula-Buddy) · [训练和评估](https://github.com/iamKyun/Golden-Spatula-Buddy/blob/main/docs/VISION.md)。可从包内 `source/tools/vision/train_board.py` 查看原始权重和数据的固定地址、摘要、分组及训练参数。数值评估只针对注明的样本，不保证真实对局的识别效果。
