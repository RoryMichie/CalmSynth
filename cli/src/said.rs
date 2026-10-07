//! What a report says, as a tree: each line with the lines under it. Printed, a branch's lines
//! are indented two spaces under it, and a list is said on its own line after a colon, its
//! items joined by commas. As JSON, `--tree`, the same tree goes to the controller, which shows
//! it for a player to open branch by branch, and saves it to be opened again.

use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Said {
    pub text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Said>,
    /// A list: printed on one line, its items after a colon.
    #[serde(skip)]
    pub inline: bool,
}

impl Said {
    pub fn leaf(text: impl Into<String>) -> Self {
        Said {
            text: text.into(),
            children: Vec::new(),
            inline: false,
        }
    }

    pub fn branch(text: impl Into<String>, children: Vec<Said>) -> Self {
        Said {
            text: text.into(),
            children,
            inline: false,
        }
    }

    /// A list of items, each a line of the tree and together one printed line.
    pub fn list(text: impl Into<String>, items: impl IntoIterator<Item = String>) -> Self {
        Said {
            text: text.into(),
            children: items.into_iter().map(Said::leaf).collect(),
            inline: true,
        }
    }
}

/// The tree as printed lines.
pub fn lines(said: &[Said]) -> Vec<String> {
    let mut out = Vec::new();
    for node in said {
        push(node, 0, &mut out);
    }
    out
}

fn push(node: &Said, depth: usize, out: &mut Vec<String>) {
    let indent = "  ".repeat(depth);
    if node.inline {
        let items: Vec<&str> = node.children.iter().map(|c| c.text.as_str()).collect();
        out.push(format!("{indent}{}: {}", node.text, items.join(", ")));
        return;
    }
    out.push(format!("{indent}{}", node.text));
    for child in &node.children {
        push(child, depth + 1, out);
    }
}

/// Prints a report one of three ways: the measurements as JSON, the tree as JSON, or the lines.
pub fn emit<T: Serialize>(json: bool, tree: bool, value: &T, said: &[Said]) -> Result<(), String> {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(value).map_err(|e| e.to_string())?
        );
    } else if tree {
        println!(
            "{}",
            serde_json::to_string_pretty(said).map_err(|e| e.to_string())?
        );
    } else {
        for line in lines(said) {
            println!("{line}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_branch_indents_and_a_list_runs_on() {
        let said = vec![
            Said::leaf("level: -3 dB"),
            Said::branch(
                "envelope",
                vec![
                    Said::leaf("begins at 10 ms"),
                    Said::list(
                        "dB by time",
                        ["10 ms -20.0".to_string(), "20 ms -10.0".to_string()],
                    ),
                ],
            ),
        ];
        assert_eq!(
            lines(&said),
            [
                "level: -3 dB",
                "envelope",
                "  begins at 10 ms",
                "  dB by time: 10 ms -20.0, 20 ms -10.0"
            ]
        );
    }

    #[test]
    fn json_has_text_and_children_only() {
        let said = vec![Said::list("a", ["b".to_string()])];
        assert_eq!(
            serde_json::to_string(&said).unwrap(),
            r#"[{"text":"a","children":[{"text":"b"}]}]"#
        );
    }
}
