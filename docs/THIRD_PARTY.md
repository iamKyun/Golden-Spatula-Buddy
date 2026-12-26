# 第三方组件与数据来源

金铲铲搭子自有代码和文档按 [MIT](../LICENSE) 提供。下列组件和外部服务保留各自的版权、许可和使用条件。

## 随程序分发

| 组件 | 来源与说明 |
| --- | --- |
| MobileNetV3-Small 特征模型 | [timm 原始权重](https://huggingface.co/timm/mobilenetv3_small_100.lamb_in1k) · [t9749 ONNX 导出](https://huggingface.co/t9749/mobilenetv3-small-features-onnx)。仅重命名，见 [模型说明](../models/说明.txt) 与 [Apache-2.0](../models/LICENSE-Apache-2.0.txt) |
| Rust 依赖 | [Cargo.lock](../src-tauri/Cargo.lock) 固定版本。[打包工具](../tools/notices.cjs)从 Cargo 依赖元数据及源码包整理许可文本和对应源码链接，写入便携版的 THIRD-PARTY-NOTICES.txt |
| WebView2 | [webview2-rs](https://github.com/wravery/webview2-rs) 绑定及 Microsoft WebView2 SDK 1.0.3800.47 加载器。[绑定许可](../tools/licenses/webview2-rs-MIT.txt) · [SDK 许可](../tools/licenses/WebView2-LICENSE.txt) · [SDK 声明](../tools/licenses/WebView2-NOTICE.txt) |

升级依赖后请检查未附许可文件的 crate、WebView2 Loader 的 SDK 版本与实际文件，以及生成的第三方声明。Windows 系统运行时由用户系统提供。

## 运行时访问

- [金铲铲大数据](https://www.dataj.cc/comp) 提供阵容、阵容码、对局样本和图标。[英雄统计](https://www.dataj.cc/hero)用于英雄出装和版本表现。
- 金铲铲搭子根据 DataJ 当前版本的过渡样本、成型名单、弈子任务和羁绊资料生成本地提示。推算由金铲铲搭子完成。
- S19 的解锁与棱彩任务规则依据[赛季公告](https://weibo.com/ttarticle/p/show?id=2309405371782596264153)。[19.2d 更新公告](https://www.taptap.cn/moment/885107342218104714)和[开季运营参考](https://post.smzdm.com/p/az8zx6p5/)按版本与阵容筛选。[薇恩的解锁说明](https://shouyou.3dmgame.com/gl/645250.html)仅用于补充该补丁缺失的星级数。程序不抓取这些网站的全文。
- 如启用 AI 教练，模型由用户指定的 OpenAI 兼容服务提供。密钥和配置不会随源码或发布包提供。

## 参考项目

感谢 [金铲铲本地助手](https://github.com/whossyourrddady/jcc-local-assistant)和[金铲铲对局助手](https://github.com/Lucusmaster/jinchan-tft-assistant) 提供的设计参考。开发时用到的外部测试画面与其他项目的工作副本均不随仓库或便携包分发。

游戏名称、角色、图标等归各自权利方所有。金铲铲搭子与游戏发行商及数据网站无隶属关系。
