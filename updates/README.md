# 金铲铲搭子 v1.4.2 · Windows x64

首次使用推荐安装版。想放在自己的文件夹里，就下载便携版并完整解压。

| 下载源 | 安装版 · 77.7 MiB | 便携版 · 78.0 MiB |
| --- | --- | --- |
| GitHub 直连 | [下载安装包](https://github.com/iamKyun/Golden-Spatula-Buddy/releases/download/v1.4.2/GoldenSpatulaBuddy-v1.4.2-Windows-x64-Setup.exe) | [下载便携包](https://github.com/iamKyun/Golden-Spatula-Buddy/releases/download/v1.4.2/GoldenSpatulaBuddy-v1.4.2-Windows-x64.zip) |
| GH-Proxy | [下载安装包](https://gh-proxy.com/https://github.com/iamKyun/Golden-Spatula-Buddy/releases/download/v1.4.2/GoldenSpatulaBuddy-v1.4.2-Windows-x64-Setup.exe) | [下载便携包](https://gh-proxy.com/https://github.com/iamKyun/Golden-Spatula-Buddy/releases/download/v1.4.2/GoldenSpatulaBuddy-v1.4.2-Windows-x64.zip) |
| GHProxy.net | [下载安装包](https://ghproxy.net/https://github.com/iamKyun/Golden-Spatula-Buddy/releases/download/v1.4.2/GoldenSpatulaBuddy-v1.4.2-Windows-x64-Setup.exe) | [下载便携包](https://ghproxy.net/https://github.com/iamKyun/Golden-Spatula-Buddy/releases/download/v1.4.2/GoldenSpatulaBuddy-v1.4.2-Windows-x64.zip) |

优先使用 GitHub 直连。另两条线路由第三方提供，速度和可用性取决于网络。通过加速站下载后，请先核对文件，再打开安装包或解压。

## 核对文件

在下载目录打开 PowerShell，运行所下载文件对应的命令。对照下表检查 SHA-256，字母大小写不影响结果。摘要不同请删除文件，换条线路重新下载。

~~~powershell
Get-FileHash -Algorithm SHA256 -LiteralPath './GoldenSpatulaBuddy-v1.4.2-Windows-x64-Setup.exe' | Select-Object -ExpandProperty Hash
Get-FileHash -Algorithm SHA256 -LiteralPath './GoldenSpatulaBuddy-v1.4.2-Windows-x64.zip' | Select-Object -ExpandProperty Hash
~~~

| 文件 | SHA-256 |
| --- | --- |
| 安装包 | `2277e00be9dd56ce65eae17cb7e10c9906dab0474f7c4c327b196145b30464af` |
| 便携包 | `058066c2ad17a2e15bcd5bb62053e332e10c280e46e8d6a823794adc69355168` |

[查看本版更新说明](https://github.com/iamKyun/Golden-Spatula-Buddy/releases/tag/v1.4.2) · [查看最新正式版](https://github.com/iamKyun/Golden-Spatula-Buddy/releases/latest) · [返回使用说明](../README.md#快速上手)
