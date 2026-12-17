# K Radio：larp 独立 ASI 版

K Radio 基于 Cosatal 的 [Own Radio](https://github.com/Cosatal/Own-Radio) 修改而来。在 GTA VI（Xbox 版 1.0.2.1，用 larp 运行）的车载电台轮盘上增加一个电台，播放你电脑里的本地音乐。

和原版的区别：原版要把 `xinput1_4.dll` 放到 `larp.exe` 旁边，冒充系统的手柄库。这一版是独立的 `k_radio.asi`，由 larp 自带的 mod 加载器直接加载：
- 不需要 ViceHook、VISE 或其他加载器；
- 不替换任何系统 DLL；
- 不修改 larp 根目录和游戏文件。

源码和原版功能完全相同：
- 支持 MP3、FLAC、WAV（以及 M4A、AAC、WMA、MP4 音频）；
- 可以随机播放，用热键切歌；
- 可以设置音量和自定义电台名称、台标。

## 安装

1. 先关闭游戏和 larp 启动器。
2. 把本包里 `mods` 文件夹中的两个文件：
   - `k_radio.asi`
   - `k_radio.ini`

   复制到 `<larp 文件夹>\mods\`，比如 `E:\GTA6\Larp\mods\`。没有 `mods` 文件夹就新建一个。
3. 编辑 `k_radio.ini`，设置 `folder =`（音乐文件夹）和 `station_name =`（电台名称）。
4. 可选：台标图片 `logo.png` 放在同一个 `mods` 文件夹里。
5. 启动游戏，上车，在电台轮盘上选这个电台。

**从旧名字 Own Radio 升级：** 删掉 `mods` 里的 `own_radio.asi`，再放入 `k_radio.asi`。旧的 `own_radio.ini` 会在第一次启动时自动复制成 `k_radio.ini`，设置不会丢；`own_radio.log` 可以删掉。两个同时存在时只有一个生效。

**注意：**
- 如果之前装过原版的 `xinput1_4.dll`，请把它从 `larp.exe` 旁边删掉。两份同时存在时只有一份生效，日志里会写明是哪一份。
- 不要把 `.asi` 改名成 `xinput1_4.dll`。这一版没有手柄库的函数，冒充它会让 larp 启动失败。
- 如果设置了环境变量 `LARP_NO_MODS=1`，larp 不会加载任何 mod。
- 如果同一个 `mods` 文件夹里有 `ViceHook.dll`，这个 `.asi` 会交给 ViceHook 加载，而不是由 larp 直接加载。

## 配置（`k_radio.ini`，和 .asi 放在一起）

| 项 | 作用 |
| --- | --- |
| `folder` | 音乐文件夹，会扫描子文件夹。留空则用 `%USERPROFILE%\Music` |
| `shuffle` | `on` 每次随机顺序；`off` 按路径排序 |
| `volume` | 本地音乐音量，0–100，默认 40。音乐走的是 Windows 声音通道，不经过游戏混音，游戏里的音量条管不到它；在游戏里用下面两个音量键按耳朵对齐其他电台，调好的值会自动存回这里 |
| `key_next` / `key_previous` | 下一首、上一首，默认 PageUp / PageDown。只在收听本台、且游戏窗口在前台时有效 |
| `key_volume_up` / `key_volume_down` | 音量 +5 / -5，默认 Home / End。同样只在收听本台、且游戏窗口在前台时有效 |
| `station_name` | 轮盘上的电台名，最多 96 字节 UTF-8 |
| `logo_file` | 台标 PNG，可以写相对 .asi 所在文件夹的路径，也可以写绝对路径 |

改完配置要重启游戏才会生效。

**音乐文件的要求：**
- 带 DRM 的文件放不了，比如 Apple Music、Spotify 下载的歌。
- 显示的歌名和歌手优先取文件标签。没有标签时按文件名 `歌名 - 歌手.mp3` 来拆分。

## 日志（`k_radio.log`，和 .asi 放在一起）

每一行都有时间。启动阶段的行带 `[+N ms]`，表示从 larp 加载 .asi 算起过了多久。正常启动的顺序大致如下：

```
[+N ms] K Radio 1.0.0-asi.3 (standalone ASI) loaded from ...\mods\k_radio.asi; host ...\larp.exe
version check: larp <BUILD.txt 第一行>
[+N ms] settings read: music folder ..., shuffle on, volume 70
[+N ms] waiting for the game's image
[+N ms] version check: game_scarlett_master.exe 1.0.2.1 found at 0x...
logo: DirectStorage hook installed
[+N ms] logo step done
[+N ms] game code checked (hook sites, text calls, natives)
hook: song/artist key calls 0x04BF3A3E / 0x04BF39DE placed
hook: name call 0x00C3F5FB placed
[+N ms] music thread started (...)
audio: 123 local tracks found in 45 ms
audio: first track cued 300 ms after the music thread started
[+N ms] game found at 0x... : hook placed, natives checked; startup done
[+N ms] first script tick: the game runs its scripts
[+N ms] radio wheel ready: adding the station
logo: station texture replaced
```

| 日志 | 意思 |
| --- | --- |
| `game NOT found within 10 minutes` | 10 分钟内没等到游戏：不是 1.0.2.1，或游戏没启动起来。mod 自动关闭 |
| `version check: a ... MiB x64 image ... not 1.0.2.1's` | 找到了另一个版本的游戏，这一版不支持 |
| `the game's code never looked as this build has it within 5 minutes` | 游戏代码和 1.0.2.1 不一致。mod 自动关闭，不会打补丁 |
| `logo: ... too late` / `factory already made` | 换台标的时机晚了，只是台标显示成原样，电台和音乐不受影响 |
| `another copy of K Radio is already running` | 有两份在运行（旧的 xinput1_4.dll 或第二个 .asi），这一份自动关闭 |
| `audio: folder scan stopped at ...` | 音乐文件夹太大或太慢：最多扫描 10 万首、60 秒 |
| `slow tick: N ms` | 本 mod 在游戏线程上的某一帧超过 20 ms，请把日志发给作者 |
| `game paused (pause menu or map)` / `game stopped running scripts` | 打开暂停菜单、地图或读取时音乐自动暂停；回到游戏自动继续 |
| `... does not play (...): skipped` | 这首歌 Windows 打不开（比如内嵌大封面的 FLAC，错误 0xC00D36C4），已跳过 |

日志超过约 1 MB 时，下次启动会清空重写。

## 卸载

关闭游戏，删掉 `mods` 里的这几个文件：
- `k_radio.asi`
- `k_radio.ini`
- `k_radio.log`
- `logo.png`（如果放了）

你的音乐文件不会受到影响。

## 许可

GPL-3.0-or-later，见 `LICENSE`。对应的源码在同一发布目录的 `*-source.zip` 里。原作者 Cosatal（https://github.com/Cosatal/Own-Radio），这里只是改成 larp 独立 ASI 加载的版本。
