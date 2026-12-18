//! Benchmark inputs. Tests and execution drivers are never part of the token counts.
use super::{json, Value};
#[derive(Default, Clone, Copy)]
pub struct Source {
    pub declaration: &'static str,
    pub shared: &'static str,
    pub body: &'static str,
}
pub struct Program {
    pub zh: (&'static str, Source),
    pub en: (&'static str, Source),
    pub python: Source,
    pub typescript: Source,
    pub api: bool,
    pub args: Value,
    pub expected: Value,
}
pub struct Case {
    pub name: &'static str,
    pub programs: Vec<Program>,
}
pub fn all() -> Vec<Case> {
    vec![
        Case {
            name: "API 热榜",
            programs: vec![Program {
                zh: (
                    "热榜",
                    Source {
                        declaration: r#"型榜项
active乃布尔
age乃数
score乃数
name乃文
也"#,
                        body: r#"立热榜受地址
索地址
定列榜项
筛之active且之age大于17
依之score降排
留5取name
也"#,
                        ..Default::default()
                    },
                ),
                en: (
                    "top",
                    Source {
                        declaration: r#"型User
active乃布尔
age乃数
score乃数
name乃文
也"#,
                        body: r#"立top受url
索url
定列User
筛之active且之age大于17
依之score降排
留5取name
也"#,
                        ..Default::default()
                    },
                ),
                python: Source {
                    body: r#"import json
from urllib.request import urlopen

def top(url):
    with urlopen(url) as response:
        rows = json.load(response)
    if not isinstance(rows, list):
        raise ValueError("$")
    fields = {"active": (bool,), "age": (int, float), "name": (str,), "score": (int, float)}
    for i, row in enumerate(rows):
        if not isinstance(row, dict):
            raise ValueError(f"$[{i}]")
        for field, types in fields.items():
            if type(row.get(field)) not in types:
                raise ValueError(f"$[{i}].{field}")
    active = [r for r in rows if r["active"] and r["age"] > 17]
    active.sort(key=lambda r: r["score"], reverse=True)
    return [r["name"] for r in active[:5]]"#,
                    ..Default::default()
                },
                typescript: Source {
                    declaration: r#"type User = { active: boolean, age: number, score: number, name: string }"#,
                    body: r#"async function top(url: string) {
  const rows: unknown = await (await fetch(url)).json()
  if (!Array.isArray(rows)) throw Error("$")
  for (const [i, row] of rows.entries()) {
    if (!row || typeof row !== "object" || Array.isArray(row)) throw Error("$[" + i + "]")
    const types = { active: "boolean", age: "number", name: "string", score: "number" }
    for (const [key, type] of Object.entries(types)) {
      if (typeof row[key] !== type) throw Error("$[" + i + "]." + key)
    }
  }
  return (rows as User[]).filter(r => r.active && r.age > 17)
    .sort((a, b) => b.score - a.score).slice(0, 5).map(r => r.name)
}"#,
                    ..Default::default()
                },
                api: true,
                args: json!([[[]], [[{"active": true, "age": 18, "name": "甲", "score": 8}, {"active": true, "age": 18, "name": "乙", "score": 8}, {"active": true, "age": 18, "name": "丙", "score": 9}, {"active": true, "age": 17, "name": "少", "score": 11}, {"active": false, "age": 18, "name": "离", "score": 10}, {"active": true, "age": 18, "name": "丁", "score": 6}, {"active": true, "age": 18, "name": "戊", "score": 7}, {"active": true, "age": 18, "name": "己", "score": 1}]], [[{"active": true, "age": 18, "name": "甲", "score": 2}, {"active": false, "age": 18, "name": "离", "score": "1"}]], [[{"active": false, "age": 18, "score": 1}]], [[{"active": true, "age": 18, "name": null, "score": 1}]], [[{"active": 1, "age": 18, "name": "甲", "score": 1}]], [{}], [[null]]]),
                expected: json!([[], ["丙", "甲", "乙", "戊", "丁"], {"error": "$[1].score"}, {"error": "$[0].name"}, {"error": "$[0].name"}, {"error": "$[0].active"}, {"error": "$"}, {"error": "$[0]"}]),
            }],
        },
        Case {
            name: "递归与循环",
            programs: vec![
                Program {
                    zh: (
                        "斐",
                        Source {
                            body: r#"立斐受数
若小于2则返其
求斐以数减1
加求斐以数减2
也"#,
                            ..Default::default()
                        },
                    ),
                    en: (
                        "fib",
                        Source {
                            body: r#"立fib受n
若小于2则返其
求fib以n减1
加求fib以n减2
也"#,
                            ..Default::default()
                        },
                    ),
                    python: Source {
                        body: r#"def fib(n):
    if n < 2:
        return n
    return fib(n - 1) + fib(n - 2)"#,
                        ..Default::default()
                    },
                    typescript: Source {
                        body: r#"function fib(n: number): number {
  if (n < 2) return n
  return fib(n - 1) + fib(n - 2)
}"#,
                        ..Default::default()
                    },
                    api: false,
                    args: json!([[0], [1], [2], [3], [4], [5], [6], [7], [8], [9], [10]]),
                    expected: json!([0, 1, 1, 2, 3, 5, 8, 13, 21, 34, 55]),
                },
                Program {
                    zh: (
                        "公约",
                        Source {
                            body: r#"立公约受甲与乙
复乙不等0
甲余乙乃丙
乙乃甲
丙乃乙
也
甲
也"#,
                            ..Default::default()
                        },
                    ),
                    en: (
                        "gcd",
                        Source {
                            body: r#"立gcd受a与b
复b不等0
a余b乃r
b乃a
r乃b
也
a
也"#,
                            ..Default::default()
                        },
                    ),
                    python: Source {
                        body: r#"def gcd(a, b):
    while b:
        a, b = b, a % b
    return a"#,
                        ..Default::default()
                    },
                    typescript: Source {
                        body: r#"function gcd(a: number, b: number) {
  while (b) [a, b] = [b, a % b]
  return a
}"#,
                        ..Default::default()
                    },
                    api: false,
                    args: json!([
                        [0, 0],
                        [0, 3],
                        [17, 0],
                        [48, 18],
                        [18, 48],
                        [91, 65],
                        [17, 13],
                        [1071, 462]
                    ]),
                    expected: json!([0, 3, 17, 6, 6, 13, 1, 21]),
                },
            ],
        },
        Case {
            name: "分段算薪",
            programs: vec![Program {
                zh: (
                    "实薪",
                    Source {
                        body: r#"立实薪受薪资
若至多3000则返其
若至多8000则返其乘0.9加300
乘0.8加1100
也"#,
                        ..Default::default()
                    },
                ),
                en: (
                    "net",
                    Source {
                        body: r#"立net受salary
若至多3000则返其
若至多8000则返其乘0.9加300
乘0.8加1100
也"#,
                        ..Default::default()
                    },
                ),
                python: Source {
                    body: r#"def net(salary):
    if salary <= 3000:
        return salary
    if salary <= 8000:
        return salary * 0.9 + 300
    return salary * 0.8 + 1100"#,
                    ..Default::default()
                },
                typescript: Source {
                    body: r#"function net(salary: number) {
  if (salary <= 3000) return salary
  if (salary <= 8000) return salary * 0.9 + 300
  return salary * 0.8 + 1100
}"#,
                    ..Default::default()
                },
                api: false,
                args: json!([[0], [2999], [3000], [3001], [7999], [8000], [8001], [12000]]),
                expected: json!([0, 2999, 3000, 3000.9, 7499.1, 7500, 7500.8, 10700]),
            }],
        },
        Case {
            name: "文本词频",
            programs: vec![Program {
                zh: (
                    "词频",
                    Source {
                        body: r#"立词频受文本
拆" "
筛不等""
组其
依之组之长降排
留10取键
也"#,
                        ..Default::default()
                    },
                ),
                en: (
                    "words",
                    Source {
                        body: r#"立words受text
拆" "
筛不等""
组其
依之组之长降排
留10取键
也"#,
                        ..Default::default()
                    },
                ),
                python: Source {
                    body: r#"from collections import Counter

def words(text):
    counts = Counter(filter(None, text.split(" ")))
    return [w for w, _ in counts.most_common(10)]"#,
                    ..Default::default()
                },
                typescript: Source {
                    body: r#"function words(text: string) {
  const counts = new Map<string, number>()
  for (const w of text.split(" ")) {
    if (w) counts.set(w, (counts.get(w) ?? 0) + 1)
  }
  return [...counts].sort((a, b) => b[1] - a[1]).slice(0, 10).map(([w]) => w)
}"#,
                    ..Default::default()
                },
                api: false,
                args: json!([
                    [""],
                    ["  "],
                    ["码 省  码 快 码 省"],
                    ["  a b a b x d  "],
                    ["g f e d c b a j i h k m k"],
                    ["one"],
                    ["two\twords book two\twords"],
                    ["10 2 2 10"]
                ]),
                expected: json!([
                    [],
                    [],
                    ["码", "省", "快"],
                    ["a", "b", "x", "d"],
                    ["k", "g", "f", "e", "d", "c", "b", "a", "j", "i"],
                    ["one"],
                    ["two\twords", "book"],
                    ["10", "2"]
                ]),
            }],
        },
        Case {
            name: "订单结算",
            programs: vec![Program {
                zh: (
                    "结算",
                    Source {
                        shared: r#"立小计受商品则之price乘之qty"#,
                        body: r#"立结算受商品与运费
筛之active
映求小计以其
和
加运费
也"#,
                        ..Default::default()
                    },
                ),
                en: (
                    "checkout",
                    Source {
                        shared: r#"立subtotal受item则之price乘之qty"#,
                        body: r#"立checkout受items与shipping
筛之active
映求subtotal以其
和
加shipping
也"#,
                        ..Default::default()
                    },
                ),
                python: Source {
                    shared: r#"def subtotal(item):
    return item["price"] * item["qty"]"#,
                    body: r#"def checkout(items, shipping):
    return sum(subtotal(i) for i in items if i["active"]) + shipping"#,
                    ..Default::default()
                },
                typescript: Source {
                    declaration: r#"type Item = { active: boolean, price: number, qty: number }"#,
                    shared: r#"function subtotal(item: Item) {
  return item.price * item.qty
}"#,
                    body: r#"function checkout(items: Item[], shipping: number) {
  return items.filter(i => i.active).reduce((sum, i) => sum + subtotal(i), shipping)
}"#,
                },
                api: false,
                args: json!([[[], 0], [[], 10], [[{"active": false, "price": 200, "qty": 4}], 3], [[{"active": true, "price": 100, "qty": 3}, {"active": false, "price": 50, "qty": 2}, {"active": true, "price": 5, "qty": 2}], 8], [[{"active": true, "price": 0.25, "qty": 6}, {"active": true, "price": 40, "qty": 0}], 0.5]]),
                expected: json!([0, 10, 3, 318, 2]),
            }],
        },
    ]
}
