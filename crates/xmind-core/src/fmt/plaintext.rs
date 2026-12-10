use crate::model::{Doc, Topic};
use crate::XRResult;

/// Parse tab/2-space indented text into a tree.
pub fn parse(text: &str) -> XRResult<Doc> {
    // normalize: count leading tabs or 2-space units
    // 栈里存的是「到该节点为止的子节点索引路径」，不是节点本身：
    // 只留节点副本的话，往副本里插子节点根本改不到树里（缩进层级会全丢）。
    let mut stack: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut root = Topic::new("中心主题");
    for raw in text.lines() {
        if raw.trim().is_empty() {
            continue;
        }
        let indent = indent_of(raw);
        let content = raw.trim().trim_start_matches(['-', '*', '•']).trim();
        if content.is_empty() {
            continue;
        }
        while let Some(last) = stack.last() {
            if last.0 >= indent {
                stack.pop();
            } else {
                break;
            }
        }
        let mut parent_path = stack.last().map(|l| l.1.clone()).unwrap_or_default();
        let parent = node_at_mut(&mut root, &parent_path);
        parent.insert_child(None, Topic::new(content));
        parent_path.push(parent.children.len() - 1);
        stack.push((indent, parent_path));
    }
    let mut doc = Doc::new();
    doc.sheets[0].root = root;
    Ok(doc)
}

fn node_at_mut<'a>(node: &'a mut Topic, path: &[usize]) -> &'a mut Topic {
    match path.split_first() {
        None => node,
        Some((&i, rest)) => node_at_mut(&mut node.children[i], rest),
    }
}

fn indent_of(line: &str) -> usize {
    let mut n = 0;
    for ch in line.chars() {
        match ch {
            '\t' => n += 4,
            ' ' => n += 1,
            _ => break,
        }
    }
    n / 2
}

pub fn render(doc: &Doc) -> String {
    doc.sheet().root.plain_text()
}

pub fn render_topic(t: &Topic) -> String {
    t.plain_text()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 缩进层级必须真的进树：以前栈里存副本，子节点插在副本上，
    /// 粘进来的多层文本全被压平成一排。
    #[test]
    fn parse_keeps_nesting() {
        let doc = parse("甲\n\t子一\n\t\t孙\n\t子二\n乙").unwrap();
        let root = &doc.sheet().root;
        assert_eq!(root.children.len(), 2);
        let a = &root.children[0];
        assert_eq!(a.text, "甲");
        assert_eq!(a.children.len(), 2);
        assert_eq!(a.children[0].text, "子一");
        assert_eq!(a.children[0].children[0].text, "孙");
        assert_eq!(a.children[1].text, "子二");
        assert_eq!(root.children[1].text, "乙");
    }
}
