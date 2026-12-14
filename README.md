# 「能不能好好说话？」 Wox 插件

这是一个用于 [Wox](https://www.woxlauncher.com/) 的拼音首字母缩写翻译插件，实现通过缩写查询对应的翻译内容。

插件以 WebAssembly（WASM）沙箱方式运行，需要 Wox `2.5.2` 或更高版本。

## 截图预览

![preview](assets/preview.jpg)

## 安装

```shell
wpm install Nbnhhsh
```

首次安装或从旧版升级时，Wox 会请求以下权限：

- 访问网络：`lab.magiconch.com`（缩写查询接口）
- 写入剪贴板（复制结果）
- 打开链接（访问提交页面）

## 用法

输入触发关键字（默认为 `sx`）以及缩写内容，例如：`sx lo`，选择条目后则会将结果复制到剪贴板中。

## 设置

在 Wox 设置 → 插件 → Nbnhhsh 中勾选「默认展示预览面板」（默认关闭）：

- 关闭时：预览面板默认隐藏，按 `Ctrl+P` 可在当前查询中展开，再次按下即可收起。
- 开启时：预览面板默认展示，同样可按 `Ctrl+P` 收起或再次展开。

预览面板会列出该缩写的全部释义与可能的结果，滚动即可查看完整内容。

也可以直接在结果的动作菜单中修改默认展示状态：关闭时显示「默认展示全部释义」，开启时显示「取消默认展示全部释义」。该操作会同步修改上述设置，并立即刷新预览面板。

## 开发

需要 Rust 工具链与 `wasm32-wasip1` 目标：

```shell
make setup   # rustup target add wasm32-wasip1
make test    # 纯逻辑单元测试
make build   # 构建并输出到 dist/
make package # 打包为 wox.plugin.nbnhhsh.wox
```

## 致谢

- [itorr/nbnhhsh](https://github.com/itorr/nbnhhsh)
