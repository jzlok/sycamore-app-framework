//! Showing the app's own code as examples. A file marks an example with
//! `// example:start <name>` and `// example:end <name>` comments, and reads it
//! back from `include_str!` of itself, so what it shows is the code that runs.

use sycamore::prelude::*;

/// The lines of `source` between `// example:start <name>` and `// example:end <name>`,
/// with their shared indentation removed.
pub fn example(source: &str, name: &str) -> String {
    let start = format!("// example:start {name}\n");
    let end = format!("// example:end {name}");
    let Some(from) = source.find(&start).map(|i| i + start.len()) else {
        return String::new();
    };
    let to = source[from..].find(&end).map_or(source.len(), |i| from + i);
    let lines: Vec<&str> = source[from..to].lines().filter(|l| !l.trim_start().starts_with("// example:")).collect();
    let indent = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    lines
        .iter()
        .map(|l| l.get(indent..).unwrap_or("").trim_end())
        .collect::<Vec<_>>()
        .join("\n")
        .trim_end()
        .to_string()
}

/// Code in a scrollable block.
pub fn code_block(code: String) -> View {
    view! {
        pre(class="example-code") { code { (code) } }
    }
}
