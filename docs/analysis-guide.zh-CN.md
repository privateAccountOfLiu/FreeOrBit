# FreeOrBit 2.0.2 使用说明

## 试用带断言的模板

1. 用 FreeOrBit 打开随包提供的 `packet.bin`，或新建一个文件写入 `82 41 42 00 21`。
2. 在结构面板中载入 `checked-packet.json`。首字节的低四位表示数据长度，`bits($raw, 0, 4)` 取到 2。数据区是 `41 42`，跳过填充字节后，尾部的 `21` 位于偏移 `0x04`。
3. 在副本中删掉最后一字节再预览。`assert` 会在读取数据前报告缺少数据、填充或尾部。断言不占字节，失败时停止当前序列。

在 JSON 模板的 `expr` 和脚本整数表达式中可以写 `0b1111_0000`、`0xFF_EE`、`0o17`、`1_024`。下划线只能放在两个有效数字之间。JSON 的数字字段仍使用十进制。

| 函数 | 用途 |
| --- | --- |
| `bits(0x82, 0, 4)` | 从最低位开始取四位，结果为 2 |
| `align_up(5, 4)` | 向上对齐到 8，对齐值必须是正的 2 的幂 |
| `ceil_div(9, 4)` | 非负长度按每组 4 个向上取整，结果为 3 |
| `min(a,b)`、`max(a,b)`、`clamp(n,lo,hi)` | 求最小值、最大值或将整数限制在闭区间内 |

## 在静态分析中查看字符串

打开文件，进入静态分析，选择字符串页并开始分析。中文菜单常常只有两个字，可将最小长度降到 2 后重新分析。默认长度为 4。

- 输入 `region:rt_menu`、`region:rt_dialog` 或 `region:rt_string` 查看 PE 菜单、对话框或字符串表里的文字。区域列显示资源编号和语言标记，悬停可查看完整文本。单击结果可以跳转到对应字节。
- 输入 `encoding:utf16` 或 `kind:域名` 可筛选编码或内容类型。表格用 ↵ 表示换行，原始文本保留换行和制表符。
- 对无法按结构解析的区域，程序依据编码、文本边界和字符分布估计候选项，仍可能误报或漏报。很长的候选项只展示前 4096 个字符和省略号，需结合偏移和字节长度查看原文。

## 让 MCP 客户端启动本地只读服务

在支持标准输入输出的客户端中添加以下配置。将两个路径改为实际位置。客户端会获得指定文件的读取权限，请只选择打算交给它分析的文件。

```json
{
  "mcpServers": {
    "freeorbit": {
      "command": "D:\\Tools\\FreeOrBit.exe",
      "args": ["--mcp-stdio", "D:\\Samples\\packet.bin"]
    }
  }
}
```

启动时会读取一个不超过 64 MiB 的普通文件快照。服务独立运行，不打开编辑器窗口，不连接当前标签页。切换文件或读取文件的新版本时请重启服务。客户端不能通过工具更换路径或写入文件。

| 操作 | 参数示例 |
| --- | --- |
| `describe_source` 查看文件长度 | `{}` |
| `read_bytes` 回读原始字节 | `{"offset":0,"length":5}`，单次 1 到 4096 字节 |
| `analyze_static` 查看格式、摘要和计数 | `{"minimum_characters":2}` |
| `search_strings` 分页查询 | `{"minimum_characters":2,"region":"RT_MENU","contains":"打开","page_size":16,"start":0}` |
| `validate_template` 校验结构 | 将解析出的模板 JSON 对象传入 `template` 字段，保留现有分析 |
| `parse_template` 执行模板 | 同上，成功后返回新的 `analysis_id` |

`search_strings` 可组合 `contains`、`case_sensitive`、`region`、`kind` 和 `encoding`。每页最多 64 条。保持筛选条件不变，用返回的 `next_start` 作为下一页的 `start`，直到它为空。相同最小长度复用上次扫描，默认最多保留 50,000 条。看到 `truncated` 为真时，匹配总数只覆盖已保留的记录。

通过 `resources/list` 发现内置资源，使用 `resources/read` 读取 `freeorbit://templates/schema-v1` 或 `freeorbit://templates/checked-packet`。将返回的 `contents[0].text` 解析为 JSON 即可获得模板规范或示例。另有 `open_template_array`、`read_array_page`、`get_analysis`、`run_script` 和 `close_analysis` 可用于数组分页、读取分析、只读脚本和关闭分析。
