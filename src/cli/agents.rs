use clap::{Args, Subcommand};
use ma::{
    bench::{format_benchmark_report, run_all_benchmarks},
    parser::grammar::{function_grammar, typed_grammar, Naming},
    prompt::{native, text, Card},
    span::Result,
};

#[derive(Subcommand)]
pub enum Command {
    /// 输出一张语法卡，默认为通用卡
    Prompt {
        #[command(flatten)]
        cards: Cards,
        /// 按局部名生成采样示例卡，配合 --core、--collections 或 --algorithm
        #[arg(long, value_enum)]
        naming: Option<Naming>,
    },
    /// 为单个纯函数生成 llama.cpp 采样器使用的 GBNF 文法
    Grammar {
        /// 多行函数的首行，例如 立合受x与y
        signature: String,
        /// 新局部变量的命名方式
        #[arg(long, value_enum)]
        naming: Naming,
        /// 允许读取的额外记录字段，可多次指定
        #[arg(long = "field")]
        fields: Vec<String>,
        /// 按签名顺序重复，支持数、文、布尔、列数、列{qty:数,price:数}等
        #[arg(long = "param", requires = "returns", conflicts_with = "fields")]
        params: Vec<String>,
        /// 启用类型约束，指定返回类型
        #[arg(long, requires = "params")]
        returns: Option<String>,
        /// 每块语句上限（1 到 32），类型约束默认 8，普通文法默认不限
        #[arg(long)]
        max_steps: Option<u8>,
    },
    /// 运行离线基准并比较两套词表下的 Token 成本
    Bench,
}

#[derive(Args)]
#[group(multiple = false)]
pub struct Cards {
    #[arg(long)]
    core: bool,
    #[arg(long)]
    collections: bool,
    #[arg(long)]
    algorithm: bool,
    #[arg(long)]
    io: bool,
}
impl Cards {
    fn selected(self) -> Card {
        if self.core {
            Card::Core
        } else if self.collections {
            Card::Collections
        } else if self.algorithm {
            Card::Algorithm
        } else if self.io {
            Card::Io
        } else {
            Card::General
        }
    }
}

pub fn execute(cmd: Command) -> Result<String> {
    match cmd {
        Command::Prompt { cards, naming } => {
            let card = cards.selected();
            let body = match naming {
                Some(lang) => native(card, lang)?,
                None => text(card),
            };
            Ok(format!("{body}\n"))
        }
        Command::Grammar {
            signature,
            naming,
            fields,
            params,
            returns,
            max_steps,
        } => match returns {
            Some(output) => {
                typed_grammar(&signature, naming, &params, &output, max_steps.unwrap_or(8))
            }
            None => function_grammar(&signature, naming, &fields, max_steps),
        },
        Command::Bench => Ok(format_benchmark_report(&run_all_benchmarks()?)),
    }
}
