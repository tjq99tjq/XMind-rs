use crate::col::Col;
use crate::id::new_id;
pub use crate::marker::Marker;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};

pub type Id = String;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Structure {
    LogicRight,
    LogicLeft,
    Map,
    OrgDown,
    OrgUp,
    Tree,
    Timeline,
    Fishbone,
    Matrix,
    /// 思维导图（顺时针 / 逆时针 / 不平衡）——XMind 8 的三个变体，布局同思维导图
    MapClockwise,
    MapAnticlockwise,
    MapUnbalanced,
}

impl Structure {
    pub fn to_xmind_class(&self) -> &'static str {
        match self {
            Structure::LogicRight => "org.xmind.ui.logic.right",
            Structure::LogicLeft => "org.xmind.ui.logic.left",
            Structure::Map => "org.xmind.ui.map",
            Structure::OrgDown => "org.xmind.ui.org-chart.down",
            Structure::OrgUp => "org.xmind.ui.org-chart.up",
            Structure::Tree => "org.xmind.ui.tree.right",
            Structure::Timeline => "org.xmind.ui.timeline.horizontal",
            Structure::Fishbone => "org.xmind.ui.fishbone.left",
            Structure::Matrix => "org.xmind.ui.spreadsheet", // XMind calls matrix "spreadsheet"
            Structure::MapClockwise => "org.xmind.ui.map.clockwise",
            Structure::MapAnticlockwise => "org.xmind.ui.map.anticlockwise",
            Structure::MapUnbalanced => "org.xmind.ui.map.unbalanced",
        }
    }
    pub fn from_xmind_class(s: &str) -> Structure {
        let s = s.to_ascii_lowercase();
        if s.contains("fishbone") {
            Structure::Fishbone
        } else if s.contains("timeline") {
            Structure::Timeline
        } else if s.contains("spreadsheet") || s.contains("matrix") {
            Structure::Matrix
        } else if s.contains("org-chart") || s.contains("org_chart") {
            if s.contains("up") { Structure::OrgUp } else { Structure::OrgDown }
        } else if s.contains("logic") && s.contains("left") {
            Structure::LogicLeft
        } else if s.contains("map") {
            if s.contains("clockwise") {
                Structure::MapClockwise
            } else if s.contains("anticlockwise") {
                Structure::MapAnticlockwise
            } else if s.contains("unbalanced") {
                Structure::MapUnbalanced
            } else {
                Structure::Map
            }
        } else if s.contains("logic") {
            Structure::LogicRight
        } else if s.contains("tree") {
            Structure::Tree
        } else {
            Structure::LogicRight
        }
    }
    pub fn name_zh(&self) -> &'static str {
        match self {
            Structure::LogicRight => "逻辑图（右）",
            Structure::LogicLeft => "逻辑图（左）",
            Structure::Map => "双向导图",
            Structure::OrgDown => "组织结构图（下）",
            Structure::OrgUp => "组织结构图（上）",
            Structure::Tree => "树形图",
            Structure::Timeline => "时间线",
            Structure::Fishbone => "鱼骨图",
            Structure::Matrix => "矩阵图",
            Structure::MapClockwise => "思维导图（顺时针）",
            Structure::MapAnticlockwise => "思维导图（逆时针）",
            Structure::MapUnbalanced => "思维导图（不平衡）",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    Round,
    Rect,
    Underline,
    Capsule,
    Ellipse,
    Diamond,
}

impl Shape {
    pub fn name_zh(&self) -> &'static str {
        match self {
            Shape::Round => "圆角矩形",
            Shape::Rect => "矩形",
            Shape::Underline => "无框下划线",
            Shape::Capsule => "胶囊",
            Shape::Ellipse => "椭圆",
            Shape::Diamond => "菱形",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TopicStyle {
    pub fill: Option<Col>,
    pub text: Option<Col>,
    pub stroke: Option<Col>,
    pub stroke_w: Option<f32>,
    pub font_size: Option<f32>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub shape: Option<Shape>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ImageRef {
    pub asset: Id,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Boundary {
    pub id: Id,
    /// inclusive index range into parent's `children`
    pub start: usize,
    pub end: usize,
    pub label: Option<String>,
    pub color: Option<Col>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub id: Id,
    pub start: usize,
    pub end: usize,
    pub topic: Topic,
}

/// XMind 8 gantt data, stored in
/// `<extensions><extension provider="org.xmind.ui.taskInfo"><content>…`
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct TaskInfo {
    /// `YYYY-MM-DD`
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub start: String,
    /// e.g. `15d`
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub duration: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub predecessors: Vec<Predecessor>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Predecessor {
    /// id of the predecessor topic
    pub task_id: Id,
    /// FS / SS / FF / SF
    #[serde(default)]
    pub kind: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Arrows {
    #[default]
    None,
    End,
    Both,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Relationship {
    pub id: Id,
    pub a: Id,
    pub b: Id,
    pub label: Option<String>,
    pub color: Option<Col>,
    #[serde(default)]
    pub dashed: bool,
    #[serde(default)]
    pub arrows: Arrows,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Topic {
    pub id: Id,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<Marker>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<ImageRef>,
    #[serde(default)]
    pub children: Vec<Topic>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub detached: Vec<Topic>,
    /// layout applied to this topic's children
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structure: Option<Structure>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<Side>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<TopicStyle>,
    /// 原文件里这个主题引用的样式 id（styles.xml 中的 `<style id=…>`）。
    /// 打开时保留、保存时写回，否则原有的内联配色在存盘后会全部失效。
    #[serde(default)]
    pub style_id: Option<String>,
    /// free nudge from the layout position
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<(f32, f32)>,
    /// absolute position for detached (floating) topics
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub abs_pos: Option<(f32, f32)>,
    #[serde(default = "default_true")]
    pub expanded: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boundaries: Vec<Boundary>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub summaries: Vec<Summary>,
    /// gantt scheduling info (XMind 8 taskInfo extension)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<TaskInfo>,
}

fn default_true() -> bool {
    true
}

/// 新建主题必须是“展开”的：`expanded` 是折叠标记，derive 出来的 `false`
/// 会让代码里新建的节点一出生就折叠——子节点不参与排版、没有 rect，
/// 画布上还会画出一枚“+”徽标。手写 Default 让它与读盘默认一致。
impl Default for Topic {
    fn default() -> Self {
        Topic {
            id: Id::default(),
            text: String::new(),
            note: None,
            labels: Vec::new(),
            markers: Vec::new(),
            link: None,
            image: None,
            children: Vec::new(),
            detached: Vec::new(),
            structure: None,
            side: None,
            style: None,
            style_id: None,
            offset: None,
            abs_pos: None,
            expanded: true,
            boundaries: Vec::new(),
            summaries: Vec::new(),
            task: None,
        }
    }
}

/// 筛选时保留：自身命中、或其下有命中节点（祖先链要留着才连得上）；
/// 命中节点自身的整棵子树也保留，方便继续看上下文。
fn keep_tree(t: &Topic, pred: &dyn Fn(&Topic) -> bool, keep_self: bool, all_below: bool) -> Option<Topic> {
    let hit = all_below || pred(t);
    let mut out = t.clone();
    out.children = t.children.iter().filter_map(|c| keep_tree(c, pred, hit, hit)).collect();
    out.detached = t.detached.iter().filter_map(|c| keep_tree(c, pred, hit, hit)).collect();
    out.summaries = t
        .summaries
        .iter()
        .filter_map(|s| keep_tree(&s.topic, pred, hit, hit).map(|topic| Summary { topic, ..s.clone() }))
        .collect();
    if keep_self || hit || !out.children.is_empty() || !out.detached.is_empty() || !out.summaries.is_empty() {
        Some(out)
    } else {
        None
    }
}

impl Topic {
    pub fn new(text: impl Into<String>) -> Topic {
        Topic { id: new_id(), text: text.into(), expanded: true, ..Default::default() }
    }

    pub fn with_text(text: impl Into<String>) -> Topic {
        Topic::new(text)
    }

    pub fn child_mut(&mut self, id: &str) -> Option<&mut Topic> {
        // 1) summary topics attached to self (position trick keeps borrowck happy)
        if let Some(i) = self.summaries.iter().position(|s| s.topic.id == id) {
            return Some(&mut self.summaries[i].topic);
        }
        // 2) direct children / detached
        if let Some(i) = self.children.iter().position(|c| c.id == id) {
            return self.children.get_mut(i);
        }
        if let Some(i) = self.detached.iter().position(|c| c.id == id) {
            return self.detached.get_mut(i);
        }
        // 3) recurse, one container at a time
        for c in self.children.iter_mut() {
            if let Some(t) = c.child_mut(id) {
                return Some(t);
            }
        }
        for c in self.detached.iter_mut() {
            if let Some(t) = c.child_mut(id) {
                return Some(t);
            }
        }
        for s in self.summaries.iter_mut() {
            if let Some(t) = s.topic.child_mut(id) {
                return Some(t);
            }
        }
        None
    }

    pub fn find(&self, id: &str) -> Option<&Topic> {
        for s in &self.summaries {
            if s.topic.id == id {
                return Some(&s.topic);
            }
            if let Some(t) = s.topic.find(id) {
                return Some(t);
            }
        }
        for c in self.children.iter().chain(self.detached.iter()) {
            if c.id == id {
                return Some(c);
            }
            if let Some(t) = c.find(id) {
                return Some(t);
            }
            for s in &c.summaries {
                if s.topic.id == id {
                    return Some(&s.topic);
                }
                if let Some(t) = s.topic.find(id) {
                    return Some(t);
                }
            }
        }
        None
    }

    /// (parent, index in parent.children) — also searches summaries' subtrees.
    pub fn parent_of(&self, id: &str) -> Option<(&Topic, usize)> {
        for s in &self.summaries {
            if let Some(p) = s.topic.parent_of(id) {
                return Some(p);
            }
        }
        for (i, c) in self.children.iter().enumerate() {
            if c.id == id {
                return Some((self, i));
            }
            if let Some(p) = c.parent_of(id) {
                return Some(p);
            }
        }
        for (i, c) in self.detached.iter().enumerate() {
            if c.id == id {
                return Some((self, 10_000 + i)); // detached marker offset
            }
            if let Some(p) = c.parent_of(id) {
                return Some(p);
            }
        }
        for c in self.children.iter().chain(self.detached.iter()) {
            for s in &c.summaries {
                if s.topic.id == id {
                    return Some((&s.topic, usize::MAX)); // summary root: parent is special
                }
                if let Some(p) = s.topic.parent_of(id) {
                    return Some(p);
                }
            }
        }
        None
    }

    pub fn is_descendant_of(&self, id: &str, maybe_ancestor: &str) -> bool {
        if id == maybe_ancestor {
            return true;
        }
        match self.find(maybe_ancestor) {
            Some(a) => a.find(id).is_some(),
            None => false,
        }
    }

    /// Depth-first walk over children/detached/summary topics (not self).
    pub fn walk<'a>(&'a self, f: &mut impl FnMut(&'a Topic)) {
        for s in &self.summaries {
            f(&s.topic);
            s.topic.walk(f);
        }
        for c in self.children.iter().chain(self.detached.iter()) {
            f(c);
            c.walk(f);
        }
    }

    pub fn walk_mut(&mut self, f: &mut dyn FnMut(&mut Topic)) {
        for s in self.summaries.iter_mut() {
            f(&mut s.topic);
            s.topic.walk_mut(f);
        }
        for c in self.children.iter_mut().chain(self.detached.iter_mut()) {
            f(c);
            c.walk_mut(f);
        }
    }

    /// All topic ids in subtree (including self).
    pub fn subtree_ids(&self) -> Vec<Id> {
        let mut v = vec![self.id.clone()];
        self.walk(&mut |t| v.push(t.id.clone()));
        v
    }

    pub fn topic_count(&self) -> usize {
        let mut n = 1;
        self.walk(&mut |_| n += 1);
        n
    }

    /// Detach (cut out) a topic by id; returns it. Rejects self and summary roots.
    /// Fixes boundary/summary ranges on the direct parent.
    pub fn detach_subtree(&mut self, id: &str) -> Option<Topic> {
        if self.id == id {
            return None;
        }
        for i in 0..self.children.len() {
            if self.children[i].id == id {
                let t = self.children.remove(i);
                self.fix_ranges_after_remove(i);
                return Some(t);
            }
        }
        for i in 0..self.detached.len() {
            if self.detached[i].id == id {
                return Some(self.detached.remove(i));
            }
        }
        for c in self.children.iter_mut().chain(self.detached.iter_mut()) {
            if let Some(t) = c.detach_subtree(id) {
                return Some(t);
            }
            for s in c.summaries.iter_mut() {
                if s.topic.id == id {
                    return None; // summary roots are managed via summary ranges
                }
                if let Some(t) = s.topic.detach_subtree(id) {
                    return Some(t);
                }
            }
        }
        None
    }

    pub fn insert_child(&mut self, at: Option<usize>, topic: Topic) {
        match at {
            Some(i) => self.children.insert(i.min(self.children.len()), topic),
            None => self.children.push(topic),
        };
        // fix boundary/summary ranges
        let idx = match at {
            Some(i) => i.min(self.children.len() - 1),
            None => self.children.len() - 1,
        };
        for b in self.boundaries.iter_mut() {
            if b.start > idx {
                b.start += 1;
            }
            if b.end >= idx {
                b.end += 1;
            }
        }
        for s in self.summaries.iter_mut() {
            if s.start > idx {
                s.start += 1;
            }
            if s.end >= idx {
                s.end += 1;
            }
        }
    }

    /// Remove direct child by id (children + detached), fixing ranges. Returns it.
    pub fn remove_child(&mut self, id: &str) -> Option<Topic> {
        if let Some(pos) = self.children.iter().position(|c| c.id == id) {
            let t = self.children.remove(pos);
            self.fix_ranges_after_remove(pos);
            return Some(t);
        }
        if let Some(pos) = self.detached.iter().position(|c| c.id == id) {
            return Some(self.detached.remove(pos));
        }
        None
    }

    fn fix_ranges_after_remove(&mut self, pos: usize) {
        self.boundaries.retain_mut(|b| {
            if b.end < pos {
                return true;
            }
            if b.start > b.end || (b.start == pos && b.end == pos) {
                return false; // emptied
            }
            if pos < b.start {
                b.start -= 1;
            }
            if pos <= b.end {
                b.end -= 1;
            }
            true
        });
        self.summaries.retain_mut(|s| {
            if s.end < pos {
                return true;
            }
            if s.start > s.end || (s.start == pos && s.end == pos) {
                return false;
            }
            if pos < s.start {
                s.start -= 1;
            }
            if pos <= s.end {
                s.end -= 1;
            }
            true
        });
    }

    /// Effective structure for this topic's children.
    pub fn eff_structure(&self, default: Structure) -> Structure {
        self.structure.unwrap_or(default)
    }

    pub fn plain_text(&self) -> String {
        let mut s = String::new();
        self.write_outline(&mut s, 0);
        s
    }

    fn write_outline(&self, out: &mut String, depth: usize) {
        for _ in 0..depth {
            out.push('\t');
        }
        out.push_str(self.text.trim());
        out.push('\n');
        for c in self.children.iter().chain(self.detached.iter()) {
            c.write_outline(out, depth + 1);
        }
        for s in &self.summaries {
            s.topic.write_outline(out, depth + 1);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    pub id: Id,
    pub title: String,
    pub root: Topic,
    #[serde(default)]
    pub relationships: Vec<Relationship>,
    #[serde(default)]
    pub theme: Option<String>,
}

impl Sheet {
    /// 按条件裁剪出一份只含匹配节点（及其祖先/后代）的副本，用于筛选视图。
    pub fn filtered(&self, pred: &dyn Fn(&Topic) -> bool) -> Sheet {
        let mut out = self.clone();
        out.root = keep_tree(&self.root, pred, true, false).unwrap_or_else(|| self.root.clone());
        out
    }

    pub fn new(title: impl Into<String>, root_text: impl Into<String>) -> Sheet {
        Sheet {
            id: new_id(),
            title: title.into(),
            root: Topic::new(root_text),
            relationships: Vec::new(),
            theme: None,
        }
    }

    pub fn find(&self, id: &str) -> Option<&Topic> {
        if self.root.id == id {
            Some(&self.root)
        } else {
            self.root.find(id)
        }
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut Topic> {
        if self.root.id == id {
            Some(&mut self.root)
        } else {
            self.root.child_mut(id)
        }
    }

    pub fn parent_of(&self, id: &str) -> Option<(&Topic, usize)> {
        self.root.parent_of(id)
    }

    pub fn walk<'a>(&'a self, f: &mut impl FnMut(&'a Topic)) {
        f(&self.root);
        self.root.walk(f);
    }

    pub fn topic_count(&self) -> usize {
        self.root.topic_count()
    }

    /// Delete a whole summary (bracket + summary topic + its subtree) by the
    /// summary topic's id. Returns true if one was removed.
    pub fn delete_summary_by_topic(&mut self, tid: &str) -> bool {
        fn walk(t: &mut Topic, tid: &str) -> bool {
            let before = t.summaries.len();
            t.summaries.retain(|s| s.topic.id != tid);
            if t.summaries.len() != before {
                return true;
            }
            for c in t.children.iter_mut().chain(t.detached.iter_mut()) {
                if walk(c, tid) {
                    return true;
                }
            }
            false
        }
        walk(&mut self.root, tid)
    }

    /// Delete a topic (not root). Fixes relationships pointing into it.
    pub fn delete_topic(&mut self, id: &str) -> Option<Topic> {
        if self.root.id == id {
            return None;
        }
        let t = self.root.detach_subtree(id)?;
        let ids: std::collections::HashSet<Id> = t.subtree_ids().into_iter().collect();
        self.relationships
            .retain(|r| !ids.contains(&r.a) && !ids.contains(&r.b));
        Some(t)
    }
}

/// Binary image asset stored inside the document.
#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    pub kind: String, // "png" | "jpeg"
    pub data: Vec<u8>,
}

/// Serializable core of a document (everything except binary assets).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DocCore {
    pub sheets: Vec<Sheet>,
    pub current: usize,
    pub theme: String,
}

#[derive(Clone, Debug, Default)]
pub struct Doc {
    pub core: DocCore,
    pub assets: BTreeMap<Id, Asset>,
    /// 原 .xmind 包里我们不必重写的条目（styles.xml / meta.xml / Revisions/* /
    /// Thumbnails/* …）。保存时按原字节写回，避免丢修订历史与主题配色。
    pub passthrough: Vec<(String, Vec<u8>)>,
}

impl Deref for Doc {
    type Target = DocCore;
    fn deref(&self) -> &DocCore {
        &self.core
    }
}

impl DerefMut for Doc {
    fn deref_mut(&mut self) -> &mut DocCore {
        &mut self.core
    }
}

impl Doc {
    pub fn new() -> Doc {
        Doc {
            core: DocCore {
                sheets: vec![Sheet::new("画布 1", "中心主题")],
                current: 0,
                theme: "classic-blue".into(),
            },
            assets: BTreeMap::new(),
            passthrough: Vec::new(),
        }
    }

    pub fn sheet(&self) -> &Sheet {
        &self.sheets[self.current.min(self.sheets.len() - 1)]
    }

    pub fn sheet_mut(&mut self) -> &mut Sheet {
        let i = self.current.min(self.sheets.len() - 1);
        &mut self.sheets[i]
    }

    pub fn topic(&self, id: &str) -> Option<&Topic> {
        self.sheet().find(id)
    }

    pub fn topic_mut(&mut self, id: &str) -> Option<&mut Topic> {
        self.sheet_mut().find_mut(id)
    }

    pub fn add_sheet(&mut self) {
        let n = self.sheets.len() + 1;
        self.sheets.push(Sheet::new(format!("画布 {n}"), "中心主题"));
        self.current = self.sheets.len() - 1;
    }

    /// 添加附件：XMind 8 的附件本身就是「文件名当标题、xlink:href 指向包内文件」的子主题。
    /// 返回新附件主题的 id。
    pub fn add_attachment(&mut self, parent: &str, file_name: &str, kind: &str, data: Vec<u8>) -> Option<Id> {
        let tid = crate::id::new_id();
        let file_name = file_name.trim();
        if file_name.is_empty() {
            return None;
        }
        let ext = file_name.rsplit('.').next().unwrap_or(kind).to_ascii_lowercase();
        let ext = if ext == file_name.to_ascii_lowercase() { kind.to_ascii_lowercase() } else { ext };
        // 包内文件名用主题 id，保证唯一；扩展名沿用原文件，XMind 8 靠它决定用什么程序打开
        let path = format!("xap:attachments/{tid}.{ext}");
        self.assets.insert(
            tid.clone(),
            Asset { kind: if ext == "jpeg" { "jpg".into() } else { ext }, data },
        );
        let p = self.topic_mut(parent)?;
        p.children.push(Topic {
            id: tid.clone(),
            text: file_name.to_string(),
            link: Some(path),
            expanded: true,
            ..Default::default()
        });
        Some(tid)
    }

    /// 找出附件主题引用的 asset id（`xap:attachments/<id>.<ext>` 里的 `<id>`）。
    pub fn attachment_asset(link: &str) -> Option<&str> {
        let f = link.trim().trim_start_matches("xap:").trim_start_matches("attachments/");
        let id = f.split('.').next()?;
        if id.is_empty() || f == link {
            None
        } else {
            Some(id)
        }
    }

    /// Snapshot for undo/redo (excludes assets — they only grow).
    pub fn snapshot(&self) -> serde_json::Value {
        serde_json::to_value(&self.core).unwrap_or(serde_json::Value::Null)
    }

    pub fn restore(&mut self, v: &serde_json::Value) {
        if let Ok(core) = serde_json::from_value::<DocCore>(v.clone()) {
            self.core = core;
        }
    }
}

impl Default for DocCore {
    fn default() -> Self {
        DocCore { sheets: Vec::new(), current: 0, theme: "classic-blue".into() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> Doc {
        let mut d = Doc::new();
        let root = d.sheet_mut().root.id.clone();
        d.topic_mut(&root).unwrap().insert_child(None, Topic::new("A"));
        d.topic_mut(&root).unwrap().insert_child(None, Topic::new("B"));
        d
    }

    #[test]
    fn new_topic_defaults_to_expanded() {
        // 代码里新建的主题必须是展开的，否则子节点不进排版、Tab 建子主题会卡死
        let t = Topic { id: "x".into(), text: "分支主题 1".into(), ..Default::default() };
        assert!(t.expanded);
        assert!(Topic::default().expanded);
    }

    #[test]
    fn tree_ops() {
        let mut d = doc();
        let root = d.sheet().root.id.clone();
        let a = d.topic(&root).unwrap().children[0].id.clone();
        d.topic_mut(&a).unwrap().insert_child(None, Topic::new("A1"));
        assert_eq!(d.topic(&root).unwrap().children.len(), 2);
        assert!(d.topic(&a).unwrap().children[0].text == "A1");
        let cut = d.sheet_mut().root.detach_subtree(&a).unwrap();
        assert_eq!(cut.children.len(), 1);
        assert_eq!(d.topic(&root).unwrap().children.len(), 1);
    }

    #[test]
    fn snapshot_restore() {
        let mut d = doc();
        let snap = d.snapshot();
        let root = d.sheet().root.id.clone();
        d.topic_mut(&root).unwrap().insert_child(None, Topic::new("C"));
        assert_eq!(d.topic(&root).unwrap().children.len(), 3);
        d.restore(&snap);
        assert_eq!(d.topic(&root).unwrap().children.len(), 2);
    }
}
