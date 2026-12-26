# 金铲铲搭子视觉增强包 · S19

适用于金铲铲搭子 1.2.0 Windows x64。搭子会按赛季自动安装，进度见「设置 → 数据与知识库」。需要离线安装时，先退出搭子，把 ZIP 中的 `models` 文件夹合并到程序所在目录。确认 `GoldenSpatulaBuddy.exe` 旁边有 `models/vision/manifest.json`。保留原有的 `models/mobilenet.onnx`。重新启动，读到有效备战棋盘后，在外观校准页查看已加载的模型。补读模型只在需要时加载。

程序可在本机使用这些模型，无需安装 Python、CUDA 或配置 AI。识别会受视频遮挡、缩放和赛季变化影响。卡名模型在赛季、弈子 ID 或名字变动后自动停用。自动安装的运行文件位于 `models/vision-auto`。完整源码及可编辑权重可从 [GitHub Releases](https://github.com/iamKyun/Golden-Spatula-Buddy/releases) 获取。

## 内容和许可

- `board.onnx` 和 `source/board.safetensors` 为 iamKyun 在 2026 年基于 [Ultralytics YOLO11n](https://github.com/ultralytics/assets/releases/tag/v8.4.0) 微调的棋子定位模型，按 GNU AGPL-3.0 分发。原模型与框架版权归 Ultralytics 及其贡献者。改动包括合并为单一棋子类别、微调、导出 512 × 288 ONNX 和清理路径元数据。模型只给出位置，不能区分英雄身份和阵营。详见 `Ultralytics-AGPL-3.0.txt` 和 [上游许可说明](https://www.ultralytics.com/license)。
- 定位训练使用 [Carey8175 的 S13 标注数据](https://huggingface.co/datasets/Carey8175/spatula_s13_yolo_detection/tree/afca42540aca3952b3b7dbf73ee3ac074dd69100)，数据卡标注 Apache-2.0。训练时去除预增强副本及英雄类别。包内没有该数据集或玩家截图。
- `names.onnx` 是使用 94 位 S19 弈子名的合成字图训练的商店卡名分类器。`names.json` 仅含赛季、ID 与卡名映射，名单来自 [DataJ](https://www.dataj.cc/comp)。卡名分类器及独立原创代码按 MIT 提供，见 `MIT.txt`。游戏名称和素材归原权利人所有，不含字库文件。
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

[完整应用源码](https://github.com/iamKyun/Golden-Spatula-Buddy) · [训练和评估](https://github.com/iamKyun/Golden-Spatula-Buddy/blob/main/docs/VISION.md)。可从包内 `source/tools/vision/train_board.py` 查看原始权重和数据的固定地址、摘要、分组及训练参数。数值评估只针对注明的样本，不保证真实对局的识别效果。
