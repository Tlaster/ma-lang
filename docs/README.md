# 码的文档

[返回首页](../README.md) · [运行第一个程序](../README.md#快速开始) · [贡献指南](../CONTRIBUTING.md)

## 写码

| 想学什么 | 从这里开始 |
|---|---|
| 用 FizzBuzz、斐波那契数列和成绩排序练习基本语法 | [入门教程](tutorial.md) |
| 定义函数、使用当前值 `其`、写条件和循环 | [语言手册](language.md) |
| 处理文本、列表、字典、文件与字节 | [标准库](stdlib.md) |
| 理解精确整数、可空值、异常与资源清理 | [进阶用法](advanced.md) |
| 对照中英文命名，写热榜、算薪和结算函数 | [八组例题](recipes.md) |
| 练习最大公约数、尾递归、回文与词频 | [经典算法](algorithms.md) |

## 运行和集成

| 想做什么 | 手册 | 示例 |
|---|---|---|
| 检查项目、生成 ES 模块、调用 JavaScript | [命令行与 JavaScript](cli.md) | [日期计算](../examples/日期.码) |
| 从同一份源码构建命令行程序和 C 库 | [原生程序与 C 接口](native.md) | [读取小端整数](../examples/native/read-u64) |
| 从码调用已有的 C 函数 | [导入 C 函数](native.md#在码中调用-c-函数) | [温度校正](../examples/native/temperature) |
| 分块读取二进制数据并求和 | [分块读取](native.md#分块读取并求和) | [小端整数求和](../examples/native/stream-sum) |
| 转换字节序，让 C 提供输出缓冲区 | [字节转换接口](native.md#转换字节序) | [转换字节序](../examples/native/byte-swap) |
| 让编程 Agent 编写和验证码程序 | [安装 Skill](agents.md#给编程-agent-安装-skill) | [ma-lang](../skills/ma-lang/SKILL.md) |
| 生成语法提示、约束采样、比较源码 Token 数 | [生成与评测](agents.md) | [高频元素](../examples/高频.码) |
