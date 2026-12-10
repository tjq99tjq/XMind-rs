//! Editor state: document + selection + undo/redo + view transform, and every
//! document mutation used by the GUI.

use std::collections::HashMap;
use std::path::PathBuf;
use xmind_core::col::Col;
use xmind_core::geo::Rect;
use xmind_core::id::new_id;
use xmind_core::marker::{ColKey, Face, Marker, Sym};
use xmind_core::model::*;
use xmind_core::scene::Scene;
use xmind_core::XRResult;

pub const UNDO_LIMIT: usize = 120;

#[derive(Clone, Copy, Debug, Default)]
pub struct View {
    pub pan_x: f32,
    pub pan_y: f32,
    pub zoom: f32,
}

impl View {
    pub fn new() -> Self {
        View { pan_x: 60.0, pan_y: 60.0, zoom: 1.0 }
    }
    pub fn to_screen(&self, x: f32, y: f32) -> (f32, f32) {
        (x * self.zoom + self.pan_x, y * self.zoom + self.pan_y)
    }
    pub fn to_world(&self, sx: f32, sy: f32) -> (f32, f32) {
        ((sx - self.pan_x) / self.zoom, (sy - self.pan_y) / self.zoom)
    }
    pub fn zoom_at(&mut self, anchor: (f32, f32), factor: f32) {
        let z0 = self.zoom;
        self.zoom = (self.zoom * factor).clamp(0.002, 5.0);
        let k = self.zoom / z0;
        self.pan_x = anchor.0 - (anchor.0 - self.pan_x) * k;
        self.pan_y = anchor.1 - (anchor.1 - self.pan_y) * k;
    }
    pub fn center_on(&mut self, canvas_size: (f32, f32), r: Rect, target_zoom: Option<f32>) {
        if let Some(z) = target_zoom {
            self.zoom = z;
        }
        let (sx, sy) = self.to_screen(r.cx(), r.cy());
        self.pan_x += canvas_size.0 / 2.0 - sx;
        self.pan_y += canvas_size.1 / 2.0 - sy;
    }
}

#[derive(Clone, Debug)]
pub struct FindState {
    pub query: String,
    pub replace: String,
    pub matches: Vec<String>, // topic ids
    pub idx: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub enum DragMode {
    None,
    Pan,
    MoveTopics,
    RectSelect,
}

/// 拖拽主题的临时状态。拖动过程中**不碰模型**（不写 offset），
/// 只画一层跟手的幽灵框；松手时才一次性落位。
/// 这样既不会有拖动中反复重排导致的卡顿，也不会出现旧偏移叠在新布局上的重叠。
pub struct DragState {
    pub ids: Vec<String>,
    pub start: (f32, f32),
    pub cur: (f32, f32),
    pub active: bool,
    /// 被拖节点的世界坐标包围框 (x, y, w, h)
    pub bb: (f32, f32, f32, f32),
}

pub struct Editor {
    pub doc: Doc,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub undo: Vec<serde_json::Value>,
    pub redo: Vec<serde_json::Value>,
    pub sel: Vec<String>,
    /// 选择锚点：shift 时的起点（上一次单击/框选落点的那个主题）
    pub anchor: Option<String>,
    pub sel_boundary: Option<(String, String)>, // (parent topic id, boundary id)
    pub sel_rel: Option<String>,
    pub editing: Option<(String, String)>, // (topic id, live buffer)
    pub view: View,
    /// 应用内剪贴板：可多选，存的是整棵子树（样式、标记、备注都在）
    pub clipboard_topics: Vec<Topic>,
    /// 上一次复制写进系统剪贴板的纯文本，用来判断「系统剪贴板是不是被别的程序换过了」
    pub clipboard_text: String,
    pub find: Option<FindState>,
    pub pending_rel: Option<String>,
    pub drill: Vec<String>,
    pub presentation: Option<(Vec<String>, usize)>,
    pub drag_mode: DragMode,
    pub drag: Option<DragState>,
    pub drag_origin: (f32, f32),
    pub drag_last: (f32, f32),
    pub drag_moved: bool,
    pub scene: Option<Scene>,
    pub scene_key: (u64, usize, String, String, String, bool, String), // (ver, sheet, drill, edit buf, theme, 编号, 筛选)
    pub scene_ver: u64,
    pub scene_edit_buf: String,
    /// 当前原地编辑的是不是刚建出来的新主题（提交时留空则保留默认名）
    pub editing_new: bool,
    pub tex_cache: HashMap<String, egui::TextureHandle>,
    pub toast: Option<(String, f64)>,
    /// 格式刷：复制的主题样式，下一次应用到选中主题
    pub style_clip: Option<xmind_core::model::TopicStyle>,
    /// 切主题/画布等大变更后，下一帧自动“适应画布”重新取景
    pub pending_fit: bool,
    /// 标记图标档位：0=16px、1=24px、2=32px
    pub mk_tier: u8,
    /// 自动编号：画布上按层级显示 1 / 1.1 / 1.1.1，不写入主题文本
    pub numbering: bool,
    /// 筛选：只显示匹配节点的分支（关键字 / 标签 / 标记）
    pub filter: Option<Filter>,
    /// 甘特条拖动中（整体平移 / 拖左端 / 拖右端 / 拉依赖线）
    pub gantt_drag: Option<GanttDrag>,
}

/// 甘特条上可以抓住的四种位置，对应 XMind 8 的三种改期手势与建立关联。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GanttDragKind {
    /// 按住条中间：整体平移，工期不变
    Move,
    /// 按住左端：开始日期与工期同时变，右端不动
    Left,
    /// 按住右端：只改工期
    Right,
    /// 按住端点小圆圈拖到别的任务：建立关联
    Link { from_start: bool },
}

#[derive(Clone, Debug)]
pub struct GanttDrag {
    pub id: String,
    pub kind: GanttDragKind,
    /// 按下那一刻的屏幕 x。每天的偏移都按「当前位置 - 这个固定起点」整体算，
    /// 不能逐帧累加：指针一点点挪时按 6px 一步取整会正负抵消，拖一大段却只动一两天。
    pub press_x: f32,
    pub orig_start: i64,
    pub orig_days: i64,
    /// 已经给后代任务施加过的累计位移（天）。父任务每帧按绝对值写，
    /// 后代只能按增量挪，否则会一帧一帧叠加成雪球。
    pub sub_shifted: i64,
    /// 已经写过一次快照：整段拖动只占一条撤销记录
    pub committed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    pub kind: FilterKind,
    pub value: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterKind {
    Keyword,
    Label,
    Marker,
}

impl Editor {
    pub fn new() -> Editor {
        let mut ed = Editor {
            doc: Doc::new(),
            path: None,
            dirty: false,
            undo: Vec::new(),
            redo: Vec::new(),
            sel: Vec::new(),
            anchor: None,
            sel_boundary: None,
            sel_rel: None,
            editing: None,
            view: View::new(),
            clipboard_topics: Vec::new(),
            clipboard_text: String::new(),
            find: None,
            pending_rel: None,
            drill: Vec::new(),
            presentation: None,
            drag_mode: DragMode::None,
            drag: None,
            drag_origin: (0.0, 0.0),
            drag_last: (0.0, 0.0),
            drag_moved: false,
            scene: None,
            scene_key: (0, 0, String::new(), String::new(), String::new(), false, String::new()),
            scene_ver: 1,
            scene_edit_buf: String::new(),
            editing_new: false,
            tex_cache: HashMap::new(),
            toast: None,
            style_clip: None,
            pending_fit: false,
            mk_tier: 1,
            numbering: false,
            filter: None,
            gantt_drag: None,
        };
        ed.ensure_marker_assets();
        ed
    }

    /// 标记图标统一用高清档（32px 官方图，缩小绘制最锐）。
    /// 环境变量 `XMIND_RS_MK_TIER`（0/1/2）可强制对比，仅用于排查。
    pub fn set_marker_tier(&mut self, pixels_per_point: f32) {
        let locked: u8 = std::env::var("XMIND_RS_MK_TIER")
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(2);
        let tier = locked.min(2);
        let _ = pixels_per_point;
        if tier != self.mk_tier {
            self.mk_tier = tier;
            self.ensure_marker_assets();
            self.scene_ver += 1;
        }
    }

    fn ensure_marker_assets(&mut self) {
        self.doc.assets.retain(|k, _| !k.starts_with("mk:"));
        inject_marker_assets(&mut self.doc, self.mk_tier);
    }

    // ---------- undo ----------

    pub fn commit(&mut self) {
        let snap = self.doc.snapshot();
        self.undo.push(snap);
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
        self.scene_ver += 1;
    }

    pub fn undo(&mut self) {
        if let Some(snap) = self.undo.pop() {
            let cur = self.doc.snapshot();
            self.redo.push(cur);
            self.doc.restore(&snap);
            self.after_history_jump();
        }
    }

    pub fn redo(&mut self) {
        if let Some(snap) = self.redo.pop() {
            let cur = self.doc.snapshot();
            self.undo.push(cur);
            self.doc.restore(&snap);
            self.after_history_jump();
        }
    }

    fn after_history_jump(&mut self) {
        self.dirty = true;
        self.scene_ver += 1;
        self.editing = None;
        let live: std::collections::HashSet<String> = self.all_visible_ids();
        self.sel.retain(|id| live.contains(id));
        self.sel_boundary = None;
        self.sel_rel = None;
        self.pending_rel = None;
    }

    fn all_visible_ids(&self) -> std::collections::HashSet<String> {
        let mut set = std::collections::HashSet::new();
        for sh in &self.doc.sheets {
            sh.walk(&mut |t| {
                set.insert(t.id.clone());
            });
        }
        set
    }

    // ---------- selection helpers ----------

    pub fn primary(&self) -> Option<&String> {
        self.sel.first()
    }

    pub fn select_topic(&mut self, id: &str, extend: bool) {
        self.sel_boundary = None;
        self.sel_rel = None;
        if extend {
            if let Some(p) = self.sel.iter().position(|x| x == id) {
                self.sel.remove(p);
            } else {
                self.sel.push(id.to_string());
            }
        } else {
            self.sel = vec![id.to_string()];
        }
    }

    /// 单击选中：ctrl = 点几个选几个（切换）；shift = 从锚点到最后这个的区间
    pub fn click_select(&mut self, id: &str, ctrl: bool, shift: bool) {
        self.sel_boundary = None;
        self.sel_rel = None;
        if shift {
            if let Some(a) = self.anchor.clone() {
                if a != id {
                    if self.select_between(&a, id) {
                        return;
                    }
                }
            }
            self.anchor = Some(id.to_string());
            self.sel = vec![id.to_string()];
            return;
        }
        if ctrl {
            if let Some(p) = self.sel.iter().position(|x| x == id) {
                self.sel.remove(p);
            } else {
                self.sel.push(id.to_string());
            }
            self.anchor = Some(id.to_string());
        } else {
            self.sel = vec![id.to_string()];
            self.anchor = Some(id.to_string());
        }
    }

    /// 当前可见主题的先序序列（折叠分支的子节点不算，和画布上看到的一致）
    pub fn visible_preorder(&self) -> Vec<String> {
        fn walk(t: &Topic, out: &mut Vec<String>) {
            out.push(t.id.clone());
            if t.expanded {
                for c in t.children.iter() {
                    walk(c, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.doc.sheet().root, &mut out);
        out
    }

    /// 选中 a 到 b 之间的所有可见主题（含两端），顺序按先序
    pub fn select_between(&mut self, a: &str, b: &str) -> bool {
        let ids = self.visible_preorder();
        let ia = ids.iter().position(|x| x == a);
        let ib = ids.iter().position(|x| x == b);
        match (ia, ib) {
            (Some(ia), Some(ib)) => {
                let (lo, hi) = if ia <= ib { (ia, ib) } else { (ib, ia) };
                self.sel = ids[lo..=hi].to_vec();
                true
            }
            _ => false,
        }
    }

    /// 框选（空白处按住拖出的矩形）：shift 时从锚点扩展到框内最远的那个
    pub fn box_select(&mut self, ids_in_box: &[String], shift: bool) {
        self.sel_boundary = None;
        self.sel_rel = None;
        let order = self.visible_preorder();
        let mut hit: Vec<String> = ids_in_box.to_vec();
        hit.sort_by_key(|id| order.iter().position(|x| x == id).unwrap_or(usize::MAX));
        if shift {
            let start = self
                .sel
                .iter()
                .min_by_key(|id| order.iter().position(|x| x == *id).unwrap_or(usize::MAX))
                .cloned()
                .or_else(|| self.anchor.clone());
            if let (Some(a), Some(last)) = (start, hit.last().cloned()) {
                if self.select_between(&a, &last) {
                    return;
                }
            }
        }
        self.sel = hit;
        if let Some(f) = self.sel.first().cloned() {
            self.anchor = Some(f);
        }
    }

    pub fn topic(&self, id: &str) -> Option<&Topic> {
        self.doc.sheet().find(id)
    }

    pub fn topic_mut(&mut self, id: &str) -> Option<&mut Topic> {
        self.doc.sheet_mut().find_mut(id)
    }

    /// (parent id, index) of a topic in the current sheet. Detached children
    /// report index >= 10000. Summary roots return None.
    pub fn parent_info(&self, id: &str) -> Option<(String, usize)> {
        let sheet = self.doc.sheet();
        if sheet.root.id == id {
            return None;
        }
        // search children+detached recursively
        fn walk(t: &Topic, id: &str, path: &mut Vec<String>) -> Option<(String, usize)> {
            for (i, c) in t.children.iter().enumerate() {
                if c.id == id {
                    path.push(t.id.clone());
                    return Some((t.id.clone(), i));
                }
                if let Some(r) = walk(c, id, path) {
                    path.push(t.id.clone());
                    return Some(r);
                }
            }
            for (i, c) in t.detached.iter().enumerate() {
                if c.id == id {
                    return Some((t.id.clone(), 10_000 + i));
                }
                if let Some(r) = walk(c, id, path) {
                    return Some(r);
                }
            }
            for s in &t.summaries {
                if s.topic.id == id {
                    return None; // summary root has no normal parent
                }
                if let Some(r) = walk(&s.topic, id, path) {
                    return Some(r);
                }
            }
            None
        }
        walk(&sheet.root, id, &mut Vec::new())
    }

    // ---------- structural edits ----------

    pub fn add_child(&mut self, parent_id: &str, text: &str) -> Option<String> {
        self.commit();
        let id = new_id();
        self.doc.sheet_mut().find_mut(parent_id).map(|p| {
            p.insert_child(None, Topic { id: id.clone(), text: text.into(), ..Default::default() });
        });
        Some(id)
    }

    pub fn add_sibling(&mut self, id: &str, text: &str) -> Option<String> {
        let (pid, idx) = self.parent_info(id)?;
        if idx >= 10_000 {
            self.commit();
            let nid = new_id();
            self.doc.sheet_mut().find_mut(&pid).map(|p| {
                p.detached.push(Topic { id: nid.clone(), text: text.into(), ..Default::default() });
            });
            return Some(nid);
        }
        self.commit();
        let nid = new_id();
        self.doc.sheet_mut().find_mut(&pid).map(|p| {
            p.insert_child(Some(idx + 1), Topic { id: nid.clone(), text: text.into(), ..Default::default() });
        });
        Some(nid)
    }

    pub fn add_floating(&mut self, abs: (f32, f32)) -> Option<String> {
        self.commit();
        let id = new_id();
        let mut t = Topic { id: id.clone(), text: "自由主题".into(), ..Default::default() };
        t.abs_pos = Some(abs);
        self.doc.sheet_mut().root.detached.push(t);
        Some(id)
    }

    pub fn insert_parent_for(&mut self, id: &str, text: &str) -> Option<String> {
        let (pid, idx) = self.parent_info(id)?;
        if idx >= 10_000 {
            return None;
        }
        self.commit();
        let mut wrapped = Topic::new(text);
        let child = self.doc.sheet_mut().find_mut(&pid)?.remove_child(id)?;
        wrapped.id = new_id();
        let new_id = wrapped.id.clone();
        wrapped.insert_child(None, child);
        self.doc.sheet_mut().find_mut(&pid)?.insert_child(Some(idx), wrapped);
        Some(new_id)
    }

    pub fn delete_selected(&mut self) {
        if !self.sel.is_empty() {
            self.commit();
            let ids: Vec<String> = self.sel.clone();
            for id in ids {
                if self.doc.sheet_mut().delete_topic(&id).is_none() {
                    // 概要主题：删除整个概要（括号 + 概要主题 + 子树）
                    self.doc.sheet_mut().delete_summary_by_topic(&id);
                }
            }
            self.sel.clear();
        } else if let Some(rid) = self.sel_rel.take() {
            self.commit();
            self.doc.sheet_mut().relationships.retain(|r| r.id != rid);
        } else if let Some((pid, bid)) = self.sel_boundary.take() {
            self.commit();
            if let Some(p) = self.doc.sheet_mut().find_mut(&pid) {
                p.boundaries.retain(|b| b.id != bid);
            }
        }
    }

    pub fn move_subtree(&mut self, id: &str, new_parent: &str, index: Option<usize>) -> bool {
        if id == new_parent || self.doc.sheet().root.id == id {
            return false;
        }
        // reject cycles: new_parent must not be inside subtree of id
        if let Some(t) = self.doc.sheet().find(id) {
            if t.find(new_parent).is_some() {
                return false;
            }
        }
        self.commit();
        let Some(mut subtree) = self.doc.sheet_mut().root.detach_subtree(id) else { return false };
        subtree.offset = None;
        let sheet = self.doc.sheet_mut();
        if let Some(p) = sheet.find_mut(new_parent) {
            match index {
                Some(i) => p.insert_child(Some(i.min(p.children.len())), subtree),
                None => p.children.push(subtree),
            }
            true
        } else {
            false
        }
    }

    /// 批量移动（多选拖拽）：把多个主题一起挂到 new_parent 下，
    /// index 为 None 时追加到末尾，否则从该位置开始按先序依次插入。
    /// 选中集合里如果有祖先-后代同时被选中，只移动祖先（后代跟着走）。
    pub fn move_many(&mut self, ids: &[String], new_parent: &str, index: Option<usize>) -> bool {
        let root_id = self.doc.sheet().root.id.clone();
        let order = self.visible_preorder();
        let mut list: Vec<String> = ids.to_vec();
        list.sort_by_key(|id| order.iter().position(|x| *x == *id).unwrap_or(usize::MAX));
        // 去掉祖先已被选中的后代、根节点、概要主题
        let mut keep: Vec<String> = Vec::new();
        for id in &list {
            if *id == root_id || self.parent_info(id).is_none() {
                continue;
            }
            let covered = keep
                .iter()
                .any(|k| self.doc.sheet().find(k).map(|t| t.find(id).is_some() && k != id).unwrap_or(false));
            if !covered {
                keep.push(id.clone());
            }
        }
        if keep.is_empty() {
            return false;
        }
        if keep.iter().any(|id| id == new_parent) {
            return false;
        }
        for id in &keep {
            if let Some(t) = self.doc.sheet().find(id) {
                if t.find(new_parent).is_some() {
                    return false;
                }
            }
        }
        self.commit();
        let mut subs: Vec<Topic> = Vec::new();
        for id in &keep {
            if let Some(mut t) = self.doc.sheet_mut().root.detach_subtree(id) {
                t.offset = None;
                subs.push(t);
            }
        }
        if subs.is_empty() {
            return false;
        }
        let sheet = self.doc.sheet_mut();
        if let Some(p) = sheet.find_mut(new_parent) {
            match index {
                Some(i) => {
                    let mut at = i.min(p.children.len());
                    for t in subs {
                        p.insert_child(Some(at), t);
                        at += 1;
                    }
                }
                None => {
                    for t in subs {
                        p.children.push(t);
                    }
                }
            }
            true
        } else {
            false
        }
    }

    /// 清掉所有主题的手动偏移（浮动主题的绝对位置保留），回到标准布局
    pub fn reset_offsets(&mut self) {
        self.commit();
        let sheet = self.doc.sheet_mut();
        if sheet.root.abs_pos.is_none() {
            sheet.root.offset = None;
        }
        sheet.root.walk_mut(&mut |t: &mut Topic| {
            if t.abs_pos.is_none() {
                t.offset = None;
            }
        });
        self.scene_ver += 1;
    }

    pub fn toggle_expand(&mut self, id: &str) {
        self.commit();
        if let Some(t) = self.doc.sheet_mut().find_mut(id) {
            t.expanded = !t.expanded;
        }
    }

    pub fn set_expand_all(&mut self, expanded: bool) {
        self.commit();
        self.doc.sheet_mut().root.walk_mut(&mut |t: &mut Topic| t.expanded = expanded);
        self.doc.sheet_mut().root.expanded = true;
    }

    /// 同级主题上移/下移（dir = -1 / 1），对应 XMind 8 的「上移/下移主题」
    pub fn move_sibling(&mut self, id: &str, dir: i32) -> bool {
        let Some((pid, idx)) = self.parent_info(id) else { return false };
        if idx >= 10_000 {
            return false;
        }
        let sheet = self.doc.sheet();
        let len = match sheet.find(&pid) {
            Some(p) => p.children.len(),
            None => return false,
        };
        let j = idx as i32 + dir;
        if j < 0 || j as usize >= len {
            return false;
        }
        self.commit();
        if let Some(p) = self.doc.sheet_mut().find_mut(&pid) {
            p.children.swap(idx, j as usize);
        }
        true
    }

    /// 折叠到第 `level` 层（根为第 1 层），对应 XMind 8 的「显示层级」
    pub fn set_expand_level(&mut self, level: usize) {
        fn rec(t: &mut Topic, depth: usize, level: usize) {
            t.expanded = depth + 1 < level;
            for c in t.children.iter_mut() {
                rec(c, depth + 1, level);
            }
            for c in t.detached.iter_mut() {
                rec(c, depth + 1, level);
            }
        }
        self.commit();
        rec(&mut self.doc.sheet_mut().root, 0, level);
        self.doc.sheet_mut().root.expanded = true;
        self.scene_ver += 1;
    }

    /// 格式刷：把主选主题的样式复制到剪贴板
    pub fn copy_style_from_primary(&mut self) -> bool {
        let Some(id) = self.primary().cloned() else { return false };
        let st = self.doc.sheet().find(&id).and_then(|t| t.style.clone());
        self.style_clip = st;
        self.style_clip.is_some()
    }

    /// 格式刷：把样式贴到所有选中主题（主选本身不动）
    pub fn paste_style_to_selection(&mut self) -> bool {
        let Some(st) = self.style_clip.clone() else { return false };
        let ids: Vec<String> = self.sel.clone();
        if ids.is_empty() {
            return false;
        }
        self.commit();
        for id in ids {
            if let Some(t) = self.doc.sheet_mut().find_mut(&id) {
                t.style = Some(st.clone());
            }
        }
        self.scene_ver += 1;
        true
    }

    // ---------- markers / style / meta ----------

    pub fn toggle_marker(&mut self, id: &str, m: Marker) {
        self.commit();
        let mid = m.to_xmind_id();
        let group = marker_group_key(&mid);
        let singleton = matches!(group, "priorityMarkers" | "smileyMarkers" | "taskMakers");
        if let Some(t) = self.doc.sheet_mut().find_mut(id) {
            if let Some(p) = t.markers.iter().position(|x| x.to_xmind_id() == mid) {
                t.markers.remove(p);
            } else {
                // XMind 8：优先级 / 表情 / 任务进度是互斥组，其余组可同类多选
                if singleton {
                    t.markers.retain(|x| marker_group_key(&x.to_xmind_id()) != group);
                }
                t.markers.push(m);
            }
        }
        self.scene_ver += 1;
    }

    /// 删除单个标记（XMind 8 右键单个标记即可移除）
    pub fn remove_marker(&mut self, id: &str, marker_id: &str) {
        self.commit();
        if let Some(t) = self.doc.sheet_mut().find_mut(id) {
            t.markers.retain(|x| x.to_xmind_id() != marker_id);
        }
        self.scene_ver += 1;
    }

    pub fn clear_markers(&mut self, id: &str) {
        self.commit();
        if let Some(t) = self.doc.sheet_mut().find_mut(id) {
            t.markers.clear();
        }
        self.scene_ver += 1;
    }

    pub fn with_style(&mut self, id: &str, f: impl FnOnce(&mut TopicStyle)) {
        self.commit();
        if let Some(t) = self.doc.sheet_mut().find_mut(id) {
            let mut st = t.style.clone().unwrap_or_default();
            f(&mut st);
            t.style = Some(st);
        }
    }

    pub fn set_structure(&mut self, id: &str, st: Option<Structure>) {
        self.commit();
        if let Some(t) = self.doc.sheet_mut().find_mut(id) {
            t.structure = st;
        }
        self.pending_fit = true;
    }

    pub fn set_side(&mut self, id: &str, side: Option<Side>) {
        self.commit();
        if let Some(t) = self.doc.sheet_mut().find_mut(id) {
            t.side = side;
        }
        self.pending_fit = true;
    }

    pub fn add_label(&mut self, id: &str, label: String) {
        if label.trim().is_empty() {
            return;
        }
        self.commit();
        if let Some(t) = self.doc.sheet_mut().find_mut(id) {
            if !t.labels.contains(&label) {
                t.labels.push(label);
            }
        }
    }

    pub fn remove_label(&mut self, id: &str, idx: usize) {
        self.commit();
        if let Some(t) = self.doc.sheet_mut().find_mut(id) {
            if idx < t.labels.len() {
                t.labels.remove(idx);
            }
        }
    }

    pub fn set_note(&mut self, id: &str, note: String) {
        self.commit();
        if let Some(t) = self.doc.sheet_mut().find_mut(id) {
            t.note = if note.trim().is_empty() { None } else { Some(note) };
        }
    }

    pub fn set_link(&mut self, id: &str, link: Option<String>) {
        self.commit();
        if let Some(t) = self.doc.sheet_mut().find_mut(id) {
            t.link = link.filter(|l| !l.trim().is_empty());
        }
    }

    /// 任务信息（XMind 8 甘特：开始日期 / 工期 / 前置任务）
    pub fn set_task(&mut self, id: &str, task: Option<TaskInfo>) {
        self.commit();
        if let Some(t) = self.doc.sheet_mut().find_mut(id) {
            t.task = task;
        }
    }

    /// 插入附件：读入文件字节，落成「文件名当标题 + xlink:href 指向包内文件」的子主题。
    pub fn add_attachment_file(&mut self, parent_id: &str, path: &std::path::Path) -> Option<String> {
        let data = std::fs::read(path).ok()?;
        let name = path.file_name()?.to_string_lossy().to_string();
        let kind = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_else(|| "bin".into());
        self.commit();
        let tid = self.doc.add_attachment(parent_id, &name, &kind, data)?;
        self.scene_ver += 1;
        Some(tid)
    }

    /// 插入图片（剪贴画 / 本地图片文件通用）
    pub fn add_image_file(&mut self, parent_id: &str, path: &std::path::Path) -> Option<()> {
        let bytes = std::fs::read(path).ok()?;
        let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_else(|| "png".into());
        self.insert_image_bytes(parent_id, &ext, bytes)
    }

    /// 直接插入一段图片字节（剪贴画资源内嵌时用）
    pub fn insert_image_bytes(&mut self, parent_id: &str, ext: &str, bytes: Vec<u8>) -> Option<()> {
        let (w, h) = image_dims(&bytes).unwrap_or((120.0, 90.0));
        // 画布上按 160 宽等比缩，太大的图不铺满屏
        let scale = if w > 200.0 { 200.0 / w } else { 1.0 };
        let aid = new_id();
        self.doc.assets.insert(aid.clone(), Asset { kind: ext.to_string(), data: bytes });
        self.commit();
        let t = self.doc.sheet_mut().find_mut(parent_id)?;
        t.image = Some(xmind_core::model::ImageRef { asset: aid, w: w * scale, h: h * scale });
        self.scene_ver += 1;
        Some(())
    }

    /// 子树里所有带排期信息的主题 id（含自身），用于连带平移与依赖推排
    fn subtree_task_ids(&self, id: &str) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(t) = self.doc.sheet().find(id) {
            collect_task_ids(t, &mut out);
        }
        out
    }

    /// 把某任务下面的子孙整体平移（写库，不压快照）
    fn shift_kids_of(&mut self, id: &str, delta: i64) {
        if delta == 0 {
            return;
        }
        if let Some(t) = self.doc.sheet_mut().find_mut(id) {
            shift_descendant_tasks(t, delta);
        }
        self.dirty = true;
    }

    /// 只写开始日期与工期（不 commit，由调用方决定撤销粒度）
    fn write_task_dates(&mut self, id: &str, start: i64, days: i64) {
        let s = crate::app::fmt_day_pub(start);
        let d = format!("{}d", days.max(1));
        let changed = self.doc.sheet().find(id).and_then(|t| t.task.as_ref()).map_or(false, |ti| {
            ti.start != s || ti.duration != d
        });
        if !changed {
            return;
        }
        if let Some(t) = self.doc.sheet_mut().find_mut(id) {
            if let Some(ti) = t.task.as_mut() {
                ti.start = s;
                ti.duration = d;
            }
        }
        self.dirty = true;
        self.scene_ver += 1;
    }

    /// 全表快照：(id, 开始天, 工期, 前置列表)
    fn all_tasks(&self) -> Vec<(String, i64, i64, Vec<(String, String)>)> {
        let mut out = Vec::new();
        collect_task_rows(&self.doc.sheet().root, &mut out);
        out
    }

    /// 该任务所有「约束到开始日」的前置里最晚的那一天（FS 取前置结束、SS 取前置开始）。
    /// 后置的开始不能早于它。没有前置时返回 None。
    pub fn gantt_earliest_start(&self, id: &str) -> Option<i64> {
        let ti = self.doc.sheet().find(id)?.task.as_ref()?;
        let preds = ti.predecessors.clone();
        let mut min: Option<i64> = None;
        for p in preds {
            let kind = if p.kind.is_empty() { "FS" } else { p.kind.as_str() };
            // 只处理约束目标在「开始」的两种：FS / SS
            if !kind.ends_with('S') {
                continue;
            }
            let Some(pti) = self.doc.sheet().find(&p.task_id).and_then(|t| t.task.clone()) else {
                continue;
            };
            let Some(ps) = crate::app::parse_day_pub(&pti.start) else {
                continue;
            };
            let pd = dur_days(&pti.duration);
            let anchor = if kind.starts_with('F') { ps + pd } else { ps };
            min = Some(min.map_or(anchor, |m| m.max(anchor)));
        }
        min
    }

    /// 依赖推排：从 `roots`（含其子任务）向后传播，凡违反前置约束的后置任务往后挪，
    /// 并继续推它的后置。只做最小值约束——前置提前时后置不会被往回拽。
    /// 返回是否真的改动了日期。
    pub fn gantt_reflow(&mut self, roots: &[String]) -> bool {
        use std::collections::{HashMap, HashSet, VecDeque};
        let all = self.all_tasks();
        let mut nodes: HashMap<String, (i64, i64)> = HashMap::new();
        let mut succ: HashMap<String, Vec<(String, String)>> = HashMap::new();
        for (id, s, d, preds) in &all {
            nodes.insert(id.clone(), (*s, *d));
            for (pid, kind) in preds {
                let kind = if kind.is_empty() { "FS".to_string() } else { kind.clone() };
                succ.entry(pid.clone()).or_default().push((id.clone(), kind));
            }
        }
        let mut touched = false;
        let mut q: VecDeque<String> = VecDeque::new();
        let mut seen: HashSet<String> = HashSet::new();
        for r in roots {
            for id in self.subtree_task_ids(r) {
                if seen.insert(id.clone()) {
                    q.push_back(id);
                }
            }
        }
        while let Some(cur) = q.pop_front() {
            let Some((cs, cd)) = nodes.get(&cur).copied() else { continue };
            let cend = cs + cd;
            let Some(list) = succ.get(&cur).cloned() else { continue };
            for (sid, kind) in list {
                if seen.contains(&sid) {
                    continue;
                }
                let Some((ss, sd)) = nodes.get(&sid).copied() else { continue };
                let anchor = if kind.starts_with('F') { cend } else { cs };
                if kind.ends_with('S') {
                    if ss >= anchor {
                        continue;
                    }
                    let delta = anchor - ss;
                    self.write_task_dates(&sid, anchor, sd);
                    self.shift_kids_of(&sid, delta);
                    nodes.insert(sid.clone(), (anchor, sd));
                    let kids = self.subtree_task_ids(&sid);
                    for kid in &kids {
                        if kid == &sid {
                            continue;
                        }
                        if let Some((ks, kd)) = nodes.get(kid).copied() {
                            nodes.insert(kid.clone(), (ks + delta, kd));
                        }
                    }
                    seen.insert(sid.clone());
                    q.push_back(sid.clone());
                    for kid in kids {
                        if seen.insert(kid.clone()) {
                            q.push_back(kid);
                        }
                    }
                    touched = true;
                } else {
                    // 约束在「完成」：只拉长工期，不动开始日
                    let need = anchor - ss + 1;
                    if sd >= need {
                        continue;
                    }
                    self.write_task_dates(&sid, ss, need);
                    nodes.insert(sid.clone(), (ss, need));
                    seen.insert(sid.clone());
                    q.push_back(sid.clone());
                    touched = true;
                }
            }
        }
        touched
    }

    /// 按天微调开始日期；返回新的开始日期
    pub fn shift_task_day(&mut self, id: &str, delta: i64) -> Option<String> {
        let new_start = self.doc.sheet().find(id).and_then(|t| t.task.as_ref()).and_then(|ti| {
            crate::app::parse_day_pub(&ti.start)
                .map(|day| crate::app::fmt_day_pub(day + delta))
        });
        let ns = new_start?;
        self.commit();
        if let Some(t) = self.doc.sheet_mut().find_mut(id) {
            if let Some(ti) = t.task.as_mut() {
                ti.start = ns.clone();
            }
        }
        self.scene_ver += 1;
        Some(ns)
    }

    /// 甘特条拖动改期：把 start 与 duration 一次性写进去（左端拖、右端拖、整体平移都走这里）。
    /// `sub_delta` 是本次要施加到后代任务的位移（天）：拖父任务的结束时间时，
    /// 它下面所有带排期的子孙跟着往后推，多层递归，`0` 表示这次不动后代。
    /// `first` 为 true 表示本次拖动的第一次落地，先压一条撤销快照，
    /// 于是整段拖动在撤销栈里只占一条记录，而不是每挪一天一条。
    pub fn gantt_set_range(&mut self, id: &str, start: i64, days: i64, sub_delta: i64, first: bool) {
        let days = days.max(1);
        let new_start = crate::app::fmt_day_pub(start);
        let changed = self.doc.sheet().find(id).and_then(|t| t.task.as_ref()).map_or(false, |ti| {
            ti.start != new_start || ti.duration != format!("{days}d")
        }) || sub_delta != 0;
        if !changed {
            return;
        }
        if first {
            self.commit();
        }
        if let Some(t) = self.doc.sheet_mut().find_mut(id) {
            if let Some(ti) = t.task.as_mut() {
                ti.start = new_start;
                ti.duration = format!("{days}d");
            }
            if sub_delta != 0 {
                shift_descendant_tasks(t, sub_delta);
            }
        }
        self.dirty = true;
        self.scene_ver += 1;
    }

    /// 建立任务关联（甘特图里把端点小圆圈拖到另一个任务的端点）：
    /// 把 `from` 记成 `to` 的前置任务，`kind` 取 XMind 8 的 FS / SS / FF / SF。
    pub fn gantt_link(&mut self, from: &str, to: &str, kind: &str) -> bool {
        if from == to {
            return false;
        }
        let both = self.doc.sheet().find(to).and_then(|t| t.task.as_ref()).is_some()
            && self.doc.sheet().find(from).and_then(|t| t.task.as_ref()).is_some();
        if !both {
            return false;
        }
        self.commit();
        if let Some(t) = self.doc.sheet_mut().find_mut(to) {
            if let Some(ti) = t.task.as_mut() {
                ti.predecessors.retain(|p| p.task_id != from && p.task_id != to);
                ti.predecessors.push(Predecessor { task_id: from.to_string(), kind: kind.to_string() });
            }
        }
        self.scene_ver += 1;
        true
    }

    /// 清除某个任务的全部前置关联（甘特图右键用来断开线）
    pub fn gantt_clear_links(&mut self, id: &str) -> bool {
        let has = self.doc.sheet().find(id).and_then(|t| t.task.as_ref())
            .map(|ti| !ti.predecessors.is_empty()).unwrap_or(false);
        if !has {
            return false;
        }
        self.commit();
        if let Some(t) = self.doc.sheet_mut().find_mut(id) {
            if let Some(ti) = t.task.as_mut() {
                ti.predecessors.clear();
            }
        }
        self.scene_ver += 1;
        true
    }

    // ---------- boundary / summary / relationship ----------

    /// Create a boundary over the currently selected sibling range.
    pub fn add_boundary_from_selection(&mut self) -> bool {
        if self.sel.len() < 2 {
            return false;
        }
        let first = self.sel[0].clone();
        let Some((pid, _)) = self.parent_info(&first) else { return false };
        // all selected must be siblings of first
        for id in &self.sel {
            match self.parent_info(id) {
                Some((p, _)) if p == pid => {}
                _ => return false,
            }
        }
        let sheet = self.doc.sheet();
        let Some(parent) = sheet.find(&pid) else { return false };
        let idxs: Vec<usize> = parent
            .children
            .iter()
            .enumerate()
            .filter(|(_, c)| self.sel.contains(&c.id))
            .map(|(i, _)| i)
            .collect();
        if idxs.is_empty() {
            return false;
        }
        let (start, end) = (*idxs.first().unwrap(), *idxs.last().unwrap());
        self.commit();
        let bid = new_id();
        self.doc.sheet_mut().find_mut(&pid).unwrap().boundaries.push(Boundary {
            id: bid,
            start,
            end,
            label: None,
            color: None,
        });
        true
    }

    pub fn add_summary_from_selection(&mut self) -> bool {
        if self.sel.is_empty() {
            return false;
        }
        let first = self.sel[0].clone();
        let Some((pid, _)) = self.parent_info(&first) else { return false };
        let sheet = self.doc.sheet();
        let Some(parent) = sheet.find(&pid) else { return false };
        let idxs: Vec<usize> = parent
            .children
            .iter()
            .enumerate()
            .filter(|(_, c)| self.sel.contains(&c.id))
            .map(|(i, _)| i)
            .collect();
        if idxs.is_empty() {
            return false;
        }
        let (start, end) = (*idxs.first().unwrap(), *idxs.last().unwrap());
        self.commit();
        let sid = new_id();
        self.doc
            .sheet_mut()
            .find_mut(&pid)
            .unwrap()
            .summaries
            .push(Summary { id: sid, start, end, topic: Topic::new("概要") });
        true
    }

    pub fn begin_relationship(&mut self, from: &str) {
        self.pending_rel = Some(from.to_string());
    }

    pub fn complete_relationship(&mut self, to: &str) -> bool {
        let Some(from) = self.pending_rel.take() else { return false };
        if from == to {
            return false;
        }
        self.commit();
        self.doc.sheet_mut().relationships.push(Relationship {
            id: new_id(),
            a: from,
            b: to.to_string(),
            label: None,
            color: None,
            dashed: false,
            arrows: Arrows::End,
        });
        true
    }

    pub fn update_relationship(&mut self, rid: &str, f: impl FnOnce(&mut Relationship)) {
        self.commit();
        if let Some(r) = self.doc.sheet_mut().relationships.iter_mut().find(|r| r.id == rid) {
            f(r);
        }
    }

    pub fn update_boundary(&mut self, pid: &str, bid: &str, f: impl FnOnce(&mut Boundary)) {
        self.commit();
        if let Some(p) = self.doc.sheet_mut().find_mut(pid) {
            if let Some(b) = p.boundaries.iter_mut().find(|b| b.id == bid) {
                f(b);
            }
        }
    }

    // ---------- clipboard ----------

    /// 复制当前选中（支持多选）。返回要写进系统剪贴板的缩进大纲文本。
    pub fn copy_selection(&mut self) -> Option<String> {
        let picked = self.selection_forest();
        if picked.is_empty() {
            return None;
        }
        let text = picked.iter().map(|t| t.plain_text()).collect::<Vec<_>>().join("\n");
        self.clipboard_topics = picked;
        self.clipboard_text = text.clone();
        Some(text)
    }

    /// 选中集合 → 主题列表：按文档顺序，父节点被选中时整棵子树一起取走，
    /// 不再重复收集它的子孙（否则粘贴会重复）。
    fn selection_forest(&self) -> Vec<Topic> {
        if self.sel.is_empty() {
            return self
                .primary()
                .and_then(|id| self.doc.sheet().find(id).cloned())
                .map(|t| vec![t])
                .unwrap_or_default();
        }
        let selected: std::collections::HashSet<&str> = self.sel.iter().map(|s| s.as_str()).collect();
        fn walk(t: &Topic, sel: &std::collections::HashSet<&str>, out: &mut Vec<Topic>) {
            if sel.contains(t.id.as_str()) {
                out.push(t.clone());
                return;
            }
            for c in &t.children {
                walk(c, sel, out);
            }
            for c in &t.detached {
                walk(c, sel, out);
            }
            for s in &t.summaries {
                walk(&s.topic, sel, out);
            }
        }
        let mut out = Vec::new();
        for c in &self.doc.sheet().root.children {
            walk(c, &selected, &mut out);
        }
        for c in &self.doc.sheet().root.detached {
            walk(c, &selected, &mut out);
        }
        out
    }

    pub fn cut_selection(&mut self) -> Option<String> {
        let text = self.copy_selection();
        if text.is_some() {
            self.delete_selected();
        }
        text
    }

    /// 粘贴。`external` 是系统剪贴板里的文本：
    /// 与本进程上次复制的文本不同（说明是别的程序复制来的）就按纯文本建树，
    /// 否则粘应用内那份带样式的子树。
    pub fn paste(&mut self, external: Option<&str>) {
        let ext = external
            .map(|s| s.replace("\r\n", "\n").trim_end_matches('\n').to_string())
            .filter(|s| !s.trim().is_empty());
        let external_is_new = match &ext {
            Some(e) if self.clipboard_topics.is_empty() => true,
            Some(e) => *e != self.clipboard_text,
            None => false,
        };
        if external_is_new {
            if let Some(e) = ext {
                self.paste_text_as_tree(&e);
            }
            return;
        }
        if self.clipboard_topics.is_empty() {
            return;
        }
        let target = self.primary().cloned().unwrap_or_else(|| self.doc.sheet().root.id.clone());
        self.commit();
        let items = self.clipboard_topics.clone();
        if let Some(p) = self.doc.sheet_mut().find_mut(&target) {
            for mut t in items {
                reassign_ids(&mut t);
                p.insert_child(None, t);
            }
        }
    }

    /// Paste external text (indented) as a subtree of the selection.
    pub fn paste_text_as_tree(&mut self, text: &str) {
        let Ok(mut doc) = xmind_core::fmt::plaintext::parse(text) else { return };
        let tree = std::mem::take(&mut doc.sheets[0].root);
        let target = self.primary().cloned().unwrap_or_else(|| self.doc.sheet().root.id.clone());
        self.commit();
        let mut copy = tree;
        reassign_ids(&mut copy);
        if let Some(p) = self.doc.sheet_mut().find_mut(&target) {
            for c in copy.children {
                p.insert_child(None, c);
            }
        }
    }

    /// (字号, 文字色, 填充色) of a topic as currently themed — used to make
    /// the in-place editor visually match the node.
    pub fn topic_visual(&self, id: &str) -> (f32, Col, Option<Col>) {
        let sheet = self.doc.sheet();
        let theme_id = sheet.theme.clone().unwrap_or_else(|| self.doc.theme.clone());
        let th = xmind_core::theme::theme_by_id(&theme_id);
        // depth + level-1 index for branch color
        let mut level = 0usize;
        let mut cur = id.to_string();
        let mut l1_idx: Option<usize> = None;
        while let Some((parent, idx)) = self.parent_info(&cur) {
            level += 1;
            if parent == sheet.root.id && idx < 10_000 {
                l1_idx = Some(idx);
            }
            cur = parent;
        }
        if level == 0 && sheet.root.id != id {
            // 概要主题等无常规父级的节点：用树深度估算层级
            fn depth_of(t: &Topic, id: &str, d: usize) -> Option<usize> {
                for s in &t.summaries {
                    if s.topic.id == id {
                        return Some((d + 2).max(2));
                    }
                    if let Some(x) = depth_of(&s.topic, id, d + 2) {
                        return Some(x);
                    }
                }
                for c in t.children.iter().chain(t.detached.iter()) {
                    if c.id == id {
                        return Some(d + 1);
                    }
                    if let Some(x) = depth_of(c, id, d + 1) {
                        return Some(x);
                    }
                }
                None
            }
            level = depth_of(&sheet.root, id, 0).unwrap_or(1);
        }
        let branch = match (&l1_idx, level) {
            (Some(i), l) if l >= 1 => xmind_core::theme::branch_color(th, *i),
            _ => th.root_fill,
        };
        let style = sheet.find(id).and_then(|t| t.style.as_ref());
        let res = xmind_core::theme::resolve(th, level, branch, style, false);
        (res.size, res.text, res.fill)
    }

    // ---------- rename / editing ----------

    pub fn start_editing(&mut self, id: &str) {
        let text = self.doc.sheet().find(id).map(|t| t.text.clone()).unwrap_or_default();
        self.editing = Some((id.to_string(), text));
        self.editing_new = false;
        self.scene_ver += 1;
    }

    /// XMind 8 的默认命名：一级分支叫「分支主题 N」，更深层叫「子主题 N」，
    /// N 取同父下同名前缀的最大序号 +1（都被改过名时退回按兄弟数量编号）。
    pub fn default_new_topic_name(&self, parent_id: &str) -> String {
        let sheet = self.doc.sheet();
        let prefix = if sheet.root.id == parent_id { "分支主题" } else { "子主题" };
        let kids = sheet.find(parent_id).map(|p| p.children.as_slice()).unwrap_or(&[]);
        let mut max = 0usize;
        for c in kids {
            if let Some(rest) = c.text.trim().strip_prefix(prefix) {
                if let Ok(n) = rest.trim().parse::<usize>() {
                    max = max.max(n);
                }
            }
        }
        let n = if max == 0 { kids.len() + 1 } else { max + 1 };
        format!("{} {}", prefix, n)
    }

    /// 建子主题（带默认名），并立刻进入原地编辑（编辑框留空，直接打字覆盖默认名）。
    pub fn add_child_default(&mut self, parent_id: &str) -> Option<String> {
        let name = self.default_new_topic_name(parent_id);
        let id = self.add_child(parent_id, &name)?;
        self.select_topic(&id.clone(), false);
        self.start_editing_new(&id);
        Some(id)
    }

    /// 建同级主题（带默认名）；选中根节点时退化为建子主题。
    pub fn add_sibling_default(&mut self, id: &str) -> Option<String> {
        let nid = match self.parent_info(id) {
            Some((pid, _)) => {
                let name = self.default_new_topic_name(&pid);
                self.add_sibling(id, &name)?
            }
            None => {
                let name = self.default_new_topic_name(id);
                self.add_child(id, &name)?
            }
        };
        self.select_topic(&nid.clone(), false);
        self.start_editing_new(&nid);
        Some(nid)
    }

    fn start_editing_new(&mut self, id: &str) {
        self.editing = Some((id.to_string(), String::new()));
        self.editing_new = true;
        self.scene_ver += 1;
    }

    pub fn cancel_editing(&mut self) {
        if self.editing.take().is_some() {
            self.editing_new = false;
            self.scene_ver += 1;
        }
    }

    pub fn commit_editing(&mut self) {
        if let Some((id, buf)) = self.editing.take() {
            let was_new = std::mem::replace(&mut self.editing_new, false);
            let trimmed = buf.trim_end();
            let cur = self.doc.sheet().find(&id).map(|t| t.text.clone()).unwrap_or_default();
            // 新建节点直接按 Esc/回车留下空文本时，保留 XMind 8 的默认名
            let keep_default = was_new && trimmed.trim().is_empty();
            if !keep_default && trimmed != cur {
                self.commit();
                if let Some(t) = self.doc.sheet_mut().find_mut(&id) {
                    t.text = trimmed.to_string();
                }
            }
            self.scene_ver += 1;
        }
    }

    // ---------- find / replace ----------

    pub fn start_find(&mut self) {
        let q = self.find.as_ref().map(|f| f.query.clone()).unwrap_or_default();
        self.find = Some(FindState { query: q, replace: String::new(), matches: Vec::new(), idx: 0 });
        self.recompute_find();
    }

    pub fn recompute_find(&mut self) {
        let Some(f) = &mut self.find else { return };
        f.matches.clear();
        let q = f.query.to_lowercase();
        if q.is_empty() {
            f.idx = 0;
            return;
        }
        let mut ms = Vec::new();
        let drill_top = self.drill.last().cloned();
        let scope = drill_top.and_then(|d| self.doc.sheet().find(&d).map(|r| r.subtree_ids()));
        self.doc.sheet().walk(&mut |t| {
            let in_scope = match &scope {
                Some(ids) => ids.contains(&t.id),
                None => true,
            };
            if in_scope
                && (t.text.to_lowercase().contains(&q)
                    || t.note.as_ref().map(|n| n.to_lowercase().contains(&q)).unwrap_or(false))
            {
                ms.push(t.id.clone());
            }
        });
        f.matches = ms;
        f.idx = f.idx.min(f.matches.len().saturating_sub(1));
    }

    pub fn find_jump(&mut self, forward: bool) {
        let Some(f) = &mut self.find else { return };
        if f.matches.is_empty() {
            return;
        }
        if forward {
            f.idx = (f.idx + 1) % f.matches.len();
        } else {
            f.idx = (f.idx + f.matches.len() - 1) % f.matches.len();
        }
        let id = f.matches[f.idx].clone();
        self.select_topic(&id, false);
    }

    pub fn replace_current(&mut self) {
        let Some(f) = self.find.clone() else { return };
        if f.matches.is_empty() {
            return;
        }
        let id = f.matches[f.idx].clone();
        let rep = f.replace.clone();
        let q = f.query.clone();
        self.commit();
        if let Some(t) = self.doc.sheet_mut().find_mut(&id) {
            t.text = t.text.replace(&q, &rep);
        }
        self.recompute_find();
    }

    pub fn replace_all(&mut self) {
        let Some(f) = self.find.clone() else { return };
        if f.query.is_empty() {
            return;
        }
        self.commit();
        let (q, rep) = (f.query.clone(), f.replace.clone());
        self.doc.sheet_mut().root.walk_mut(&mut |t: &mut Topic| {
            t.text = t.text.replace(&q, &rep);
        });
        self.recompute_find();
    }

    // ---------- file io ----------

    /// 按当前筛选条件裁剪出用于渲染的画布（不修改文档本身）。
    pub fn filtered_sheet(&self, f: &Filter) -> Option<xmind_core::model::Sheet> {
        let q = f.value.trim();
        match f.kind {
            FilterKind::Keyword if q.is_empty() => None,
            FilterKind::Marker if q.is_empty() => None,
            _ => Some(self.doc.sheet().filtered(&|t: &Topic| match f.kind {
                FilterKind::Keyword => t.text.to_lowercase().contains(&q.to_lowercase()) || t.note.as_deref().unwrap_or("").to_lowercase().contains(&q.to_lowercase()),
                FilterKind::Label => t.labels.iter().any(|l| l == q),
                FilterKind::Marker => t.markers.iter().any(|m| m.to_xmind_id() == q),
            })),
        }
    }

    pub fn save(&mut self) -> XRResult<()> {
        let Some(path) = self.path.clone() else { return Ok(()) };
        xmind_core::fmt::save_xmind(&self.doc, &path)?;
        self.dirty = false;
        Ok(())
    }

    pub fn save_as(&mut self, path: PathBuf) -> XRResult<()> {
        xmind_core::fmt::save_xmind(&self.doc, &path)?;
        self.path = Some(path);
        self.dirty = false;
        Ok(())
    }

    pub fn load(&mut self, path: PathBuf) -> XRResult<()> {
        let doc = xmind_core::export::import(&path)?;
        self.doc = doc;
        self.ensure_marker_assets();
        self.path = Some(path);
        self.dirty = false;
        self.undo.clear();
        self.redo.clear();
        // 打开文件即选中中心主题：否则一进来没有任何选中项，
        // 按 Tab / 回车都没反应（XMind 8 同样是选中中心主题）
        self.sel.clear();
        let root = self.doc.sheet().root.id.clone();
        self.sel = vec![root];
        self.editing = None;
        self.drill.clear();
        self.presentation = None;
        self.scene_ver += 1;
        self.view = View::new();
        // 打开文件后必须取景：否则 view 停在 zoom=1.0 / pan=0 的原点，
        // 节点数多的图首屏就是一片空白
        self.pending_fit = true;
        Ok(())
    }

    pub fn load_doc(&mut self, doc: Doc) {
        self.doc = doc;
        self.ensure_marker_assets();
        self.path = None;
        // 刚载入的文档还没被改过；空文档若算“脏”，启动后 25 秒就会被写进自动存档
        self.dirty = false;
        self.undo.clear();
        self.redo.clear();
        // 打开文件即选中中心主题：否则一进来没有任何选中项，
        // 按 Tab / 回车都没反应（XMind 8 同样是选中中心主题）
        self.sel.clear();
        let root = self.doc.sheet().root.id.clone();
        self.sel = vec![root];
        self.editing = None;
        self.drill.clear();
        self.presentation = None;
        self.scene_ver += 1;
        self.view = View::new();
        self.pending_fit = true;
    }

    // ---------- presentation ----------

    pub fn start_presentation(&mut self) {
        let root_id = self.drill.last().cloned().unwrap_or_else(|| self.doc.sheet().root.id.clone());
        let mut order = Vec::new();
        if let Some(t) = self.doc.sheet().find(&root_id) {
            collect_dfs(t, &mut order);
        }
        self.presentation = Some((order, 0));
    }

    pub fn present_step(&mut self, forward: bool) {
        if let Some((order, idx)) = &mut self.presentation {
            if order.is_empty() {
                return;
            }
            if forward {
                *idx = (*idx + 1).min(order.len() - 1);
            } else {
                *idx = idx.saturating_sub(1);
            }
            let id = order[*idx].clone();
            self.select_topic(&id, false);
        }
    }

    pub fn current_present_id(&self) -> Option<String> {
        self.presentation.as_ref().and_then(|(o, i)| o.get(*i).cloned())
    }
}

fn collect_dfs(t: &Topic, out: &mut Vec<String>) {
    out.push(t.id.clone());
    for c in &t.children {
        collect_dfs(c, out);
    }
}

fn reassign_ids(t: &mut Topic) {
    t.id = new_id();
    for c in t.children.iter_mut() {
        reassign_ids(c);
    }
    for d in t.detached.iter_mut() {
        reassign_ids(d);
    }
    for s in t.summaries.iter_mut() {
        s.id = new_id();
        reassign_ids(&mut s.topic);
    }
}

// color helpers for the GUI ------------------------------------------------

pub fn swatches() -> Vec<Col> {
    vec![
        Col::rgb(239, 68, 68),
        Col::rgb(249, 115, 22),
        Col::rgb(245, 158, 11),
        Col::rgb(34, 197, 94),
        Col::rgb(16, 185, 129),
        Col::rgb(6, 182, 212),
        Col::rgb(29, 122, 243),
        Col::rgb(99, 102, 241),
        Col::rgb(139, 92, 246),
        Col::rgb(236, 72, 153),
        Col::rgb(17, 24, 39),
        Col::rgb(107, 114, 128),
    ]
}

/// 标记分组（数据来自 XMind 8 官方 markerSheet.xml，图标已内嵌）
pub fn marker_groups() -> Vec<(&'static str, Vec<Marker>)> {
    xmind_core::marker_sheet::GROUPS
        .iter()
        .map(|g| {
            (
                g.name,
                g.ids.iter().filter_map(|id| Marker::from_xmind_id(id)).collect::<Vec<_>>(),
            )
        })
        .filter(|(_, v)| !v.is_empty())
        .collect()
}

/// marker id 所属分组 key（未知归入 otherMarkers）
pub fn marker_group_key(mid: &str) -> &'static str {
    xmind_core::marker_sheet::GROUPS
        .iter()
        .find(|g| g.ids.iter().any(|x| *x == mid))
        .map(|g| g.key)
        .unwrap_or("otherMarkers")
}

/// 把 143 个 XMind 8 标记图标塞进 doc.assets（id 前缀 mk:，保存时被过滤掉）
fn inject_marker_assets(doc: &mut Doc, tier: u8) {
    for (id, _) in xmind_core::marker::ICONS_32.iter() {
        if let Some(png) = xmind_core::marker::icon_png_tier(id, tier) {
            doc.assets
                .entry(format!("mk:{id}"))
                .or_insert_with(|| Asset { kind: "png".into(), data: png.to_vec() });
        }
    }
}

/// 标记图标按钮：有 PNG 用图片，没有则退回文字；选中时描一圈高亮
pub fn marker_button(
    ui: &mut egui::Ui,
    tex: Option<&egui::TextureHandle>,
    mid: &str,
    on: bool,
) -> egui::Response {
    let size = egui::vec2(18.0, 18.0);
    let resp = match tex {
        Some(h) => {
            let img = egui::Image::new(egui::load::SizedTexture::new(h.id(), size));
            ui.add(egui::Button::image(img).frame(on))
        }
        None => ui.add(egui::Button::new(egui::RichText::new("▪").size(12.0)).frame(on)),
    };
    if on {
        ui.painter().rect_stroke(
            resp.rect.expand(1.0),
            3.0,
            egui::Stroke::new(1.5, ui.visuals().selection.bg_fill),
        );
    }
    resp.on_hover_text(mid)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn child_texts(ed: &Editor, pid: &str) -> Vec<String> {
        ed.doc
            .sheet()
            .find(pid)
            .map(|t| t.children.iter().map(|c| c.text.clone()).collect())
            .unwrap_or_default()
    }

    #[test]
    fn move_sibling_reorders_and_stops_at_edges() {
        let mut ed = Editor::new();
        let root = ed.doc.sheet().root.id.clone();
        let a = ed.add_child(&root, "A").unwrap();
        let b = ed.add_child(&root, "B").unwrap();
        assert!(ed.move_sibling(&b, -1));
        assert_eq!(child_texts(&ed, &root), vec!["B".to_string(), "A".to_string()]);
        // 已在首位，再上移应失败
        assert!(!ed.move_sibling(&b, -1));
        // 下移回原位
        assert!(ed.move_sibling(&b, 1));
        assert_eq!(child_texts(&ed, &root), vec!["A".to_string(), "B".to_string()]);
        // 不允许移动根
        assert!(!ed.move_sibling(&root, 1));
    }

    #[test]
    fn expand_level_only_shows_requested_depth() {
        let mut ed = Editor::new();
        let root = ed.doc.sheet().root.id.clone();
        let a = ed.add_child(&root, "A").unwrap();
        let a1 = ed.add_child(&a, "A1").unwrap();
        ed.set_expand_level(1);
        assert!(ed.doc.sheet().find(&root).unwrap().expanded, "根始终展开");
        assert!(!ed.doc.sheet().find(&a).unwrap().expanded);
        ed.set_expand_level(3);
        assert!(ed.doc.sheet().find(&a).unwrap().expanded);
        assert!(!ed.doc.sheet().find(&a1).unwrap().expanded);
        ed.set_expand_all(true);
        assert!(ed.doc.sheet().find(&a1).unwrap().expanded);
    }

    #[test]
    fn style_brush_copies_style_to_selection() {
        let mut ed = Editor::new();
        let root = ed.doc.sheet().root.id.clone();
        let a = ed.add_child(&root, "A").unwrap();
        let b = ed.add_child(&root, "B").unwrap();
        ed.with_style(&a, |s| {
            s.fill = Some(Col::rgb(255, 0, 0));
            s.bold = Some(true);
        });
        ed.select_topic(&a, false);
        assert!(ed.copy_style_from_primary());
        ed.select_topic(&b, false);
        assert!(ed.paste_style_to_selection());
        let st = ed.doc.sheet().find(&b).unwrap().style.clone().unwrap();
        assert_eq!(st.fill, Some(Col::rgb(255, 0, 0)));
        assert!(st.bold == Some(true));
    }

    /// 甘特改期：一次拖动 = 一条撤销记录；左端拖动同时挪开始日期和工期。
    #[test]
    fn gantt_drag_edits_start_and_duration_once_per_gesture() {
        let mut ed = Editor::new();
        let root = ed.doc.sheet().root.id.clone();
        let a = ed.add_child(&root, "A").unwrap();
        ed.set_task(&a, Some(TaskInfo { start: "2026-01-05".into(), duration: "5d".into(), predecessors: vec![] }));
        let d0 = crate::app::parse_day_pub("2026-01-05").unwrap();
        let undo_len = ed.undo.len();

        // 拖左端向右 2 天：开始日期 +2，右端不动 → 工期 -2
        ed.gantt_set_range(&a, d0 + 2, 3, 0, true);
        let ti = ed.doc.sheet().find(&a).unwrap().task.clone().unwrap();
        assert_eq!(ti.start, "2026-01-07");
        assert_eq!(ti.duration, "3d");
        assert_eq!(ed.undo.len(), undo_len + 1, "第一次落地压一条快照");

        // 同一次拖动继续向右：不再新增撤销记录
        ed.gantt_set_range(&a, d0 + 4, 1, 0, false);
        assert_eq!(ed.doc.sheet().find(&a).unwrap().task.as_ref().unwrap().duration, "1d");
        assert_eq!(ed.undo.len(), undo_len + 1);

        // 右端拖回：只改工期，开始日期不动
        ed.gantt_set_range(&a, d0 + 4, 6, 0, false);
        let ti = ed.doc.sheet().find(&a).unwrap().task.clone().unwrap();
        assert_eq!(ti.start, "2026-01-09");
        assert_eq!(ti.duration, "6d");

        // 值没变就不该弄脏文档、也不该多记快照
        let undo_now = ed.undo.len();
        ed.gantt_set_range(&a, d0 + 4, 6, 0, true);
        assert_eq!(ed.undo.len(), undo_now);
    }

    /// 拖父任务的结束时间：下面所有带排期的子孙整体顺延同样天数，多层递归；
    /// 旁支、没有排期信息的分组标题都不动。
    #[test]
    fn gantt_parent_resize_shifts_descendants() {
        let mut ed = Editor::new();
        let root = ed.doc.sheet().root.id.clone();
        let p = ed.add_child(&root, "父任务").unwrap();
        let c1 = ed.add_child(&p, "子一").unwrap();
        let c2 = ed.add_child(&p, "子二").unwrap();
        let g = ed.add_child(&c1, "孙").unwrap();
        let other = ed.add_child(&root, "旁支").unwrap();
        ed.set_task(&p, Some(TaskInfo { start: "2026-01-05".into(), duration: "10d".into(), predecessors: vec![] }));
        ed.set_task(&c1, Some(TaskInfo { start: "2026-01-08".into(), duration: "3d".into(), predecessors: vec![] }));
        ed.set_task(&c2, Some(TaskInfo { start: "2026-01-15".into(), duration: "2d".into(), predecessors: vec![] }));
        ed.set_task(&g, Some(TaskInfo { start: "2026-01-20".into(), duration: "1d".into(), predecessors: vec![] }));
        ed.set_task(&other, Some(TaskInfo { start: "2026-01-08".into(), duration: "3d".into(), predecessors: vec![] }));
        let d0 = crate::app::parse_day_pub("2026-01-05").unwrap();
        let start_of = |ed: &Editor, id: &str| {
            ed.doc.sheet().find(id).unwrap().task.as_ref().unwrap().start.clone()
        };

        // 拖右端：父任务 10d → 13d（结束日期 +3），子孙整体 +3
        ed.gantt_set_range(&p, d0, 13, 3, true);
        assert_eq!(ed.doc.sheet().find(&p).unwrap().task.as_ref().unwrap().duration, "13d");
        assert_eq!(start_of(&ed, &c1), "2026-01-11", "子任务顺延 3 天");
        assert_eq!(start_of(&ed, &c2), "2026-01-18");
        assert_eq!(start_of(&ed, &g), "2026-01-23", "孙任务递归顺延");
        assert_eq!(start_of(&ed, &other), "2026-01-08", "旁支不动");

        // 拖左端：开始日期前移、结束日期不变 → 子孙不动
        ed.gantt_set_range(&p, d0 - 2, 15, 0, false);
        assert_eq!(start_of(&ed, &c1), "2026-01-11", "结束日期没动，子任务保持原位");

        // 拖回起点：父与子孙一起回到原位
        ed.gantt_set_range(&p, d0, 13, -3, false);
        assert_eq!(start_of(&ed, &c1), "2026-01-08");
        assert_eq!(start_of(&ed, &g), "2026-01-20");
    }

    /// 依赖推排：拖前置的结束日期，后置按 FS 顺延；再后置继续顺延（多级）；
    /// 后置的开始被夹在「前置结束 + 1」这条约束上。
    #[test]
    fn gantt_reflow_pushes_successors() {
        let mut ed = Editor::new();
        let root = ed.doc.sheet().root.id.clone();
        let a = ed.add_child(&root, "前置甲").unwrap();
        let b = ed.add_child(&root, "后置乙").unwrap();
        let c = ed.add_child(&root, "再后置丙").unwrap();
        ed.set_task(&a, Some(TaskInfo { start: "2026-01-05".into(), duration: "5d".into(), predecessors: vec![] }));
        ed.set_task(
            &b,
            Some(TaskInfo {
                start: "2026-01-12".into(),
                duration: "3d".into(),
                predecessors: vec![Predecessor { task_id: a.clone(), kind: "FS".into() }],
            }),
        );
        ed.set_task(
            &c,
            Some(TaskInfo {
                start: "2026-01-20".into(),
                duration: "2d".into(),
                predecessors: vec![Predecessor { task_id: b.clone(), kind: "FS".into() }],
            }),
        );
        let d0 = crate::app::parse_day_pub("2026-01-05").unwrap();
        let start_of = |ed: &Editor, id: &str| {
            ed.doc.sheet().find(id).unwrap().task.as_ref().unwrap().start.clone()
        };

        // 前置 5d → 9d：结束 01-09 → 01-13，后置最早 01-14
        ed.gantt_set_range(&a, d0, 9, 0, true);
        ed.gantt_reflow(&[a.clone()]);
        assert_eq!(start_of(&ed, &b), "2026-01-14", "FS：后置开始 = 前置结束 + 1");
        assert_eq!(start_of(&ed, &c), "2026-01-20", "原期已满足约束，不动");

        // 前置再拉到 14d：结束 01-18 → 后置 01-19，再后置 01-22
        ed.gantt_set_range(&a, d0, 14, 0, false);
        ed.gantt_reflow(&[a.clone()]);
        assert_eq!(start_of(&ed, &b), "2026-01-19");
        assert_eq!(start_of(&ed, &c), "2026-01-22", "多级顺延");

        // 约束上界：后置不得早于前置结束的次日
        assert_eq!(
            ed.gantt_earliest_start(&b),
            Some(crate::app::parse_day_pub("2026-01-18").unwrap() + 1)
        );

        // 前置往回缩，后置不被往回拽（只做最小值约束）
        ed.gantt_set_range(&a, d0, 5, 0, false);
        ed.gantt_reflow(&[a.clone()]);
        assert_eq!(start_of(&ed, &b), "2026-01-19", "提前前置不抢后置的期");
    }

    /// 甘特关联：端点小圆圈拖到别的任务，按 FS/SS/FF/SF 写进 predecessors，重复拖只留一条。
    #[test]
    fn gantt_link_writes_predecessor_once() {
        let mut ed = Editor::new();
        let root = ed.doc.sheet().root.id.clone();
        let a = ed.add_child(&root, "A").unwrap();
        let b = ed.add_child(&root, "B").unwrap();
        ed.set_task(&a, Some(TaskInfo { start: "2026-01-05".into(), duration: "5d".into(), predecessors: vec![] }));
        ed.set_task(&b, Some(TaskInfo { start: "2026-01-10".into(), duration: "5d".into(), predecessors: vec![] }));

        assert!(ed.gantt_link(&a, &b, "FS"));
        let preds = ed.doc.sheet().find(&b).unwrap().task.as_ref().unwrap().predecessors.clone();
        assert_eq!(preds.len(), 1);
        assert_eq!(preds[0].task_id, a);
        assert_eq!(preds[0].kind, "FS");

        // 同一条再拖一次：只换类型，不留重复
        assert!(ed.gantt_link(&a, &b, "SS"));
        let preds = ed.doc.sheet().find(&b).unwrap().task.as_ref().unwrap().predecessors.clone();
        assert_eq!(preds.len(), 1);
        assert_eq!(preds[0].kind, "SS");

        // 自己连自己不成立；没有排期数据的主题也连不上
        assert!(!ed.gantt_link(&a, &a, "FS"));
        assert!(!ed.gantt_link(&root, &a, "FS"));

        assert!(ed.gantt_clear_links(&b));
        assert!(ed.doc.sheet().find(&b).unwrap().task.as_ref().unwrap().predecessors.is_empty());
        assert!(!ed.gantt_clear_links(&b));
    }
}

/// 读图片原始宽高（PNG / JPEG），失败返回 None。
pub fn image_dims(bytes: &[u8]) -> Option<(f32, f32)> {
    let img = image::load_from_memory(bytes).ok()?;
    Some((img.width() as f32, img.height() as f32))
}

/// 把 `t` 下面所有带排期的子孙任务整体平移 `delta` 天（多层递归，含自由主题）。
/// 只动开始日期、工期不变，所以它们彼此的相对位置完全保持；
/// 没有排期信息的主题（纯分组标题）直接跳过。
fn shift_descendant_tasks(t: &mut Topic, delta: i64) {
    for c in t.children.iter_mut().chain(t.detached.iter_mut()) {
        if let Some(ti) = c.task.as_mut() {
            if let Some(d) = crate::app::parse_day_pub(&ti.start) {
                ti.start = crate::app::fmt_day_pub(d + delta);
            }
        }
        shift_descendant_tasks(c, delta);
    }
}

/// 解析 "3d" / "3" 这类工期串
fn dur_days(s: &str) -> i64 {
    s.trim()
        .trim_end_matches(['d', 'D'])
        .trim()
        .parse::<i64>()
        .unwrap_or(1)
        .max(1)
}

/// 收集子树里所有带排期信息的主题 id（含自身）
fn collect_task_ids(t: &Topic, out: &mut Vec<String>) {
    if t.task.is_some() {
        out.push(t.id.clone());
    }
    for c in t.children.iter().chain(t.detached.iter()) {
        collect_task_ids(c, out);
    }
}

/// 收集全表排期：id / 开始天 / 工期 / 前置
fn collect_task_rows(t: &Topic, out: &mut Vec<(String, i64, i64, Vec<(String, String)>)>) {
    if let Some(ti) = &t.task {
        if let Some(s) = crate::app::parse_day_pub(&ti.start) {
            out.push((
                t.id.clone(),
                s,
                dur_days(&ti.duration),
                ti.predecessors.iter().map(|p| (p.task_id.clone(), p.kind.clone())).collect(),
            ));
        }
    }
    for c in t.children.iter().chain(t.detached.iter()) {
        collect_task_rows(c, out);
    }
}
