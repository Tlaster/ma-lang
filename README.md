# <img src="assets/logo.svg" width="44" height="44" alt="" align="middle"> 「码」

简体中文 · [English](README.en.md)

码者，言简而意赅，字少而事多。

- ai时代，token就是效率，而文言文就是最简洁的语言，「码」语言抓住重大历史机遇，让ai使用中文编程，为您最大程度节省token消耗
- 「码」语言支持编译到Javascript，能够使用Javascript的地方，就能使用「码」语言
- 如果你非常讲究性能，「码」语言还可以编译到native程序，与C同级别性能
- 现在就抓住重大历史机遇，让ai开始使用「码」语言，最大化token效率

## 示例

找出列表中出现次数最多的三个数。次数相同时，先出现的排在前面。

```ma
立前三受表
  求频排以表
  留3取键
也
```

输入 `[4, 2, 4, 3, 2, 4, 1]`，返回 `[4, 2, 3]`。

## Token 对比

用 `o200k_base` 计数，这段码比 Python 实现少约 **30%** 的 Token，比 JavaScript 实现少约 **74%**。

| 源码 | o200k_base | cl100k_base |
|---|---:|---:|
| 码 | 19 | 25 |
| Python | 27 | 27 |
| JavaScript | 72 | 72 |

只统计调用方源码，包含导入和缩进。结果随题目和分词器变化。[复现测试与更多对比](docs/agents.md#测量源码-token)

<details>
<summary>查看 Python 和 JavaScript 实现</summary>

```python
from collections import Counter

def top3(nums):
    return [n for n, _ in Counter(nums).most_common(3)]
```

```js
function top3(nums) {
  const counts = new Map()
  for (const n of nums) counts.set(n, (counts.get(n) ?? 0) + 1)
  return [...counts.keys()]
    .sort((a, b) => counts.get(b) - counts.get(a))
    .slice(0, 3)
}
```

</details>

## 跑分

| 任务（毫秒） | 码（原生） | C | Rust | JavaScript | 码（JS） | Python |
|---|---:|---:|---:|---:|---:|---:|
| 启动并打印 | 5.42 | 5.31 | 5.53 | 34.99 | 35.74 | 25.79 |
| 100 万以内的质数 | 38.28 | 37.78 | 41.13 | 86.03 | 166.91 | 1444.66 |
| 10 万行文本排序 | 41.47 | 35.54 | 16.46 | 82.57 | 95.06 | 51.43 |
| 8 MiB 二进制求和 | 8.47 | 6.90 | 6.57 | 60.74 | 246.36 | 81.25 |

两种码后端使用同一份源码。手写 JavaScript 和码生成的 JS 都用 Node.js 运行。[复现方法与内存占用](benchmarks/README.md#跨语言对比) · [原始数据](benchmarks/reference.json)

## 快速开始

用 Cargo 安装，或从 [GitHub Releases](https://github.com/Tlaster/ma-lang/releases/latest) 下载对应平台的压缩包，解压后把 `ma` 放到 `PATH` 中。

```sh
cargo install ma-lang --locked
ma --version
```

默认用 Node.js 20+ 运行。

```sh
printf '印"你好，世界！"\n' > hello.码
ma run hello.码
```

也可以用 [Clang 编译成原生程序](docs/native.md)，运行时无需 Node.js。

```sh
ma build hello.码 --release
./target/native/hello
```

## 给编程 Agent

把 [`skills/ma-lang`](skills/ma-lang) 整个目录复制到 Agent 的技能目录。在 Codex 中可用 `$ma-lang` 调用。

> $ma-lang 用码写一个统计词频的函数，测试空列表和次数相同的情况。

[Skill 内容](skills/ma-lang/SKILL.md) · [安装与模型工具](docs/agents.md)

## 更多资料

[入门教程](docs/tutorial.md) · [语言手册](docs/language.md) · [标准库](docs/stdlib.md) · [全部文档](docs/README.md) · [贡献指南](CONTRIBUTING.md) · [Apache-2.0](LICENSE)
