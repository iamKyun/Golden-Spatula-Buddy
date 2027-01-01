<p align="center">
  <img src="src-tauri/icons/icon.png" width="96" alt="金铲铲搭子柯基骑士">
</p>
<h1 align="center">金铲铲搭子 · Golden Spatula Buddy</h1>
<p align="center">金铲铲之战 PC 版局内教练，提醒你这轮买谁、换谁、D 到多少金停手。</p>
<p align="center">
  <a href="https://github.com/iamKyun/Golden-Spatula-Buddy/releases/latest"><strong>下载 Windows x64 版</strong></a> ·
  <a href="#快速上手">快速上手</a> ·
  <a href="CHANGELOG.md">更新记录</a> ·
  <a href="docs/DEVELOPMENT.md">开发指南</a>
</p>

![柯基骑士提示如何解锁史密奇。先买商店第 3 格的永恩，确认他在备战席第 4 格后换下吉格斯。解锁后核对位置和星级，再换回吉格斯。](docs/assets/coach-guide-corgi.svg)

## 能帮你做什么

- **阵容规划**　导入阵容码，或直接识别游戏里已应用的阵容。前、中、后期都能自己排站位、配装备。
- **局内提示**　商店来牌时看标记，备战时看升人口、搜牌和换人的建议。轻点回合栏旁的柯基，展开 AI 置顶查看原因和停手条件。
- **对局复盘**　回看最近 40 局，按回合对照当时的持牌、经济和建议。

## 快速上手

适用于 Windows 10 / 11 x64，需要 WebView2 和简体中文 OCR。

1. 在 [Releases](https://github.com/iamKyun/Golden-Spatula-Buddy/releases/latest) 下载安装包（`-Setup.exe`），或解压便携包后运行 `GoldenSpatulaBuddy.exe`。
2. 首次启动联网同步赛季数据。在「阵容库」找到常玩的阵容，点「加入主玩」。
3. 进入游戏，露出己方棋盘和商店。搭子会自动读盘，在回合栏旁显示提示。

**本地推荐无需 API Key。** 在「设置 → AI 教练」配置接口并开启实时 AI 后，教练还能分析局势，用浮层标出要买的牌和换人位置。模型调用可能产生费用。

搭子是非官方辅助工具，不读取游戏内存，也不代你操作。游戏画面和你主动导入的截图只在本机处理。

[MIT 许可](LICENSE) · [第三方组件与数据来源](docs/THIRD_PARTY.md) · [参与贡献](CONTRIBUTING.md)
