//! 甘特图场景构建。
//!
//! 屏幕上的甘特窗口与 PNG / SVG / PDF 导出都吃这里产出的 `Scene`，
//! 这样"屏幕上看到的"和"导出的"是同一套图元，不会各画各的。
//!
//! 坐标系以内容左上角为原点 (0,0)，纵向是任务行，横向是自然日。

use crate::col::Col;
use crate::geo::{Rect, V2};
use crate::marker::Marker;
use crate::model::{Sheet, Topic};
use crate::scene::{Prim, Scene};

/// 一行任务（一个带排期的主题）。
#[derive(Clone, Debug)]
pub struct GanttRow {
    pub id: String,
    pub text: String,
    pub depth: usize,
    /// 起始日：1970-01-01 起算的天数
    pub start: i64,
    pub days: i64,
    pub done: bool,
    pub prog: Option<f32>,
    /// 前置任务：`(前置 id, 关联类型 FS/SS/FF/SF)`
    pub preds: Vec<(String, String)>,
}

/// 版面与配色。默认值等于甘特窗口里的一眼所见，导出沿用同一份。
#[derive(Clone, Debug)]
pub struct GanttOpts {
    pub day_px: f32,
    pub name_w: f32,
    pub row_h: f32,
    /// 顶部月刻度行高
    pub head: f32,
    pub font: f32,
    /// 字体基线占字号的比例（导出端用 FontBook 实测值，屏幕端用 egui 的实测值）
    pub ascent: f32,
    pub today: i64,
    pub bg: Col,
    pub fg: Col,
    pub faint: Col,
}

impl Default for GanttOpts {
    fn default() -> Self {
        GanttOpts {
            day_px: 6.0,
            name_w: 240.0,
            row_h: 21.0,
            // 上行月份 16 + 下行日号 14，对齐 XMind 8 的两层时间轴
            head: 30.0,
            font: 12.0,
            ascent: 0.88,
            today: 0,
            bg: Col::rgb(0xFF, 0xFF, 0xFF),
            fg: Col::rgb(0x33, 0x33, 0x33),
            faint: Col::rgb(0xEF, 0xF3, 0xF7),
        }
    }
}

/// XMind 8 甘特条的三种状态色（与窗口里一致）
pub const C_DONE: Col = Col(0x8F, 0xB3, 0xA0, 255);
pub const C_ACTIVE: Col = Col(0x6F, 0xA8, 0xE6, 255);
pub const C_ZERO: Col = Col(0xC4, 0xC4, 0xC4, 255);
pub const C_PLAN: Col = Col(0xBB, 0xBB, 0xBB, 255);
pub const C_PROGRESS: Col = Col(0x2C, 0x68, 0xC8, 255);
pub const C_TODAY: Col = Col(225, 85, 85, 255);
/// 网格：逐日竖线 / 月边界 / 行分隔线
pub const C_GRID: Col = Col(0xEF, 0xF3, 0xF7, 255);
pub const C_MONTH: Col = Col(0xD9, 0xE1, 0xE9, 255);
pub const C_ROWL: Col = Col(0xE9, 0xE9, 0xE9, 255);

/// 收集画布里所有带排期的主题，按大纲先序。
pub fn rows(sheet: &Sheet) -> Vec<GanttRow> {
    let mut out = Vec::new();
    walk(&sheet.root, &mut out, 0);
    out
}

fn walk(t: &Topic, out: &mut Vec<GanttRow>, depth: usize) {
    if let Some(ti) = &t.task {
        if let Some(start) = parse_day(&ti.start) {
            let days = parse_dur(&ti.duration).max(1);
            let prog = t.markers.iter().find_map(|m| match m {
                Marker::Task(p) => Some(*p),
                _ => None,
            });
            out.push(GanttRow {
                id: t.id.clone(),
                text: t.text.clone(),
                depth,
                start,
                days,
                done: prog.map(|p| p >= 99.5).unwrap_or(false),
                prog,
                preds: ti
                    .predecessors
                    .iter()
                    .map(|p| (p.task_id.clone(), p.kind.clone()))
                    .collect(),
            });
        }
    }
    for c in &t.children {
        walk(c, out, depth + 1);
    }
    for c in &t.detached {
        walk(c, out, depth + 1);
    }
}

/// 构建整张甘特图。没有排期数据时返回 `None`。
///
/// `Scene::rects` 里以任务 id 为键存好每根条子的矩形，界面据此做拖拽命中。
pub fn build(sheet: &Sheet, o: &GanttOpts) -> Option<Scene> {
    let mut list = rows(sheet);
    if list.is_empty() {
        return None;
    }
    list.sort_by_key(|r| (r.start, r.depth));
    let min_day = list.iter().map(|r| r.start).min().unwrap_or(0);
    let max_day = list.iter().map(|r| r.start + r.days).max().unwrap_or(1);
    let span = (max_day - min_day).max(1) as f32;

    let width = (o.name_w + span * o.day_px + 60.0).max(420.0);
    let height = o.head + list.len() as f32 * o.row_h + 6.0;

    let mut sc = Scene {
        bg: o.bg,
        bounds: Rect::new(0.0, 0.0, width, height),
        ..Default::default()
    };
    // 背景铺一层，导出 PNG 时即便外部已填底色也不多余
    sc.prims.push(Prim::Rect {
        r: Rect::new(0.0, 0.0, width, height),
        rounding: 0.0,
        fill: Some(o.bg),
        stroke: None,
    });

    // ---- 逐日竖线（对齐 XMind 8 的淡网格）----
    if o.day_px >= 3.0 {
        for d in min_day..=max_day {
            let x = o.name_w + (d - min_day) as f32 * o.day_px;
            sc.prims.push(Prim::Poly {
                pts: vec![V2::new(x, 12.0), V2::new(x, height)],
                closed: false,
                fill: None,
                stroke: Some((0.8, C_GRID)),
            });
        }
    }

    // ---- 时间轴：上行「X月 YYYY」居中、下行日号、月边界竖线 ----
    let (yy0, mm0, _) = civil_from_days(min_day);
    let mut yy = yy0;
    let mut mm = mm0;
    loop {
        let m_start = days_from_civil(yy, mm, 1);
        let (ny, nm) = if mm == 12 { (yy + 1, 1) } else { (yy, mm + 1) };
        let m_end = days_from_civil(ny, nm, 1) - 1;
        let vis_start = m_start.max(min_day);
        let vis_end = m_end.min(max_day);
        let x0 = o.name_w + (vis_start - min_day) as f32 * o.day_px;
        let x1 = o.name_w + (vis_end + 1 - min_day) as f32 * o.day_px;
        if m_start >= min_day {
            sc.prims.push(Prim::Poly {
                pts: vec![V2::new(x0, 0.0), V2::new(x0, height)],
                closed: false,
                fill: None,
                stroke: Some((1.0, C_MONTH)),
            });
        }
        let cn = ["一", "二", "三", "四", "五", "六", "七", "八", "九", "十", "十一", "十二"]
            [(mm - 1) as usize];
        sc.prims.push(Prim::Text {
            p: V2::new((x0 + x1) / 2.0, 1.0 + o.ascent * 11.0),
            text: format!("{cn}月 {yy}"),
            size: 11.0,
            color: o.fg,
            bold: false,
            italic: false,
            center: true,
        });
        // 日号：间距够就逐日标，挤了就按步长跳着标
        if o.day_px >= 5.0 {
            let step = ((8.0 / o.day_px).ceil() as i64).max(1);
            for d in vis_start..=vis_end {
                if (d - min_day) % step != 0 {
                    continue;
                }
                let (_, _, dd) = civil_from_days(d);
                let dx = o.name_w + (d - min_day) as f32 * o.day_px + o.day_px / 2.0;
                sc.prims.push(Prim::Text {
                    p: V2::new(dx, 16.0 + o.ascent * 9.0),
                    text: format!("{dd}"),
                    size: 9.0,
                    color: Col::rgb(0x88, 0x88, 0x88),
                    bold: false,
                    italic: false,
                    center: true,
                });
            }
        }
        if vis_end >= max_day {
            break;
        }
        yy = ny;
        mm = nm;
    }
    // 表头底线 + 任务列分隔线
    sc.prims.push(Prim::Poly {
        pts: vec![V2::new(0.0, o.head), V2::new(width, o.head)],
        closed: false,
        fill: None,
        stroke: Some((1.0, C_MONTH)),
    });
    sc.prims.push(Prim::Poly {
        pts: vec![V2::new(o.name_w, 0.0), V2::new(o.name_w, height)],
        closed: false,
        fill: None,
        stroke: Some((1.0, C_MONTH)),
    });
    // 列头文字
    sc.prims.push(Prim::Text {
        p: V2::new(8.0, 2.0 + o.ascent * 12.0),
        text: "所有主题 ▾".to_string(),
        size: 12.0,
        color: o.fg,
        bold: false,
        italic: false,
        center: false,
    });
    sc.prims.push(Prim::Text {
        p: V2::new(o.name_w - 34.0, 2.0 + o.ascent * 11.0),
        text: "开始".to_string(),
        size: 11.0,
        color: Col::rgb(0x88, 0x88, 0x88),
        bold: false,
        italic: false,
        center: true,
    });

    // ---- 任务行 ----
    let bar_h = 9.0;
    for (i, r) in list.iter().enumerate() {
        let y = o.head + i as f32 * o.row_h;
        sc.prims.push(Prim::Poly {
            pts: vec![V2::new(0.0, y + o.row_h), V2::new(width, y + o.row_h)],
            closed: false,
            fill: None,
            stroke: Some((0.8, C_ROWL)),
        });
        let indent = "  ".repeat(r.depth.min(8));
        sc.prims.push(Prim::Text {
            p: V2::new(8.0, y + 4.0 + o.ascent * o.font),
            text: truncate(&format!("{indent}{}", r.text), 17),
            size: o.font,
            color: o.fg,
            bold: false,
            italic: false,
            center: false,
        });
        // 开始列：XMind 8 只显示年月
        let (sy, sm, _) = civil_from_days(r.start);
        sc.prims.push(Prim::Text {
            p: V2::new(o.name_w - 34.0, y + 4.0 + o.ascent * 11.0),
            text: format!("{sy}-{sm}"),
            size: 11.0,
            color: Col::rgb(0x88, 0x88, 0x88),
            bold: false,
            italic: false,
            center: true,
        });

        let x0 = o.name_w + (r.start - min_day) as f32 * o.day_px;
        let w = (r.days as f32 * o.day_px).max(2.0);
        let bar = Rect::new(x0, y + (o.row_h - bar_h) / 2.0, w, bar_h);
        let base = if r.done {
            C_DONE
        } else {
            match r.prog {
                Some(pg) if pg > 0.0 => C_ACTIVE,
                Some(_) => C_ZERO,
                None => C_PLAN,
            }
        };
        sc.prims.push(Prim::Rect { r: bar, rounding: 1.0, fill: Some(base), stroke: None });
        if let Some(pg) = r.prog {
            let pw = (w * pg / 100.0).clamp(0.0, w);
            if pw > 0.5 {
                sc.prims.push(Prim::Rect {
                    r: Rect::new(bar.x, bar.y, pw, bar.h),
                    rounding: 1.0,
                    fill: Some(C_PROGRESS),
                    stroke: None,
                });
            }
        }
        sc.rects.insert(r.id.clone(), bar);
    }

    // ---- 依赖折线（与窗口里一致：前置接出端 → 本任务接入端）----
    for r in &list {
        let Some(tbar) = sc.rects.get(&r.id).copied() else {
            continue;
        };
        for (pid, kind) in &r.preds {
            let Some(sbar) = sc.rects.get(pid).copied() else {
                continue;
            };
            let k = if kind.len() >= 2 { kind.to_ascii_uppercase() } else { "FS".to_string() };
            let from_start = k.starts_with('S');
            let to_start = k.ends_with('S');
            let sx = if from_start { sbar.x } else { sbar.x + sbar.w };
            let tx = if to_start { tbar.x } else { tbar.x + tbar.w };
            let sy = sbar.y + sbar.h / 2.0;
            let ty = tbar.y + tbar.h / 2.0;
            let mx = (sx + tx) / 2.0;
            let grey = Col::rgb(0xAA, 0xAA, 0xAA);
            let st = Some((1.0, grey));
            for seg in [
                [V2::new(sx, sy), V2::new(mx, sy)],
                [V2::new(mx, sy), V2::new(mx, ty)],
                [V2::new(mx, ty), V2::new(tx, ty)],
            ] {
                sc.prims.push(Prim::Poly { pts: vec![seg[0], seg[1]], closed: false, fill: None, stroke: st });
            }
            let dir = if tx >= mx { 1.0 } else { -1.0 };
            sc.prims.push(Prim::Poly {
                pts: vec![
                    V2::new(tx, ty),
                    V2::new(tx - dir * 5.0, ty - 3.0),
                    V2::new(tx - dir * 5.0, ty + 3.0),
                ],
                closed: true,
                fill: Some(grey),
                stroke: None,
            });
        }
    }

    // ---- 今天的红线 ----
    if o.today >= min_day && o.today <= max_day {
        let x = o.name_w + (o.today - min_day) as f32 * o.day_px;
        sc.prims.push(Prim::Poly {
            pts: vec![V2::new(x, 0.0), V2::new(x, height)],
            closed: false,
            fill: None,
            stroke: Some((1.5, C_TODAY)),
        });
    }

    Some(sc)
}

impl GanttOpts {
    /// 月刻度线用的淡色：前景色往背景色上拉一点
    fn faint_mix(&self) -> Col {
        Col(
            (self.fg.0 as u16 + self.bg.0 as u16) as u8 / 2,
            (self.fg.1 as u16 + self.bg.1 as u16) as u8 / 2,
            (self.fg.2 as u16 + self.bg.2 as u16) as u8 / 2,
            255,
        )
    }
}

fn truncate(s: &str, n: usize) -> String {
    let c: String = s.chars().take(n).collect();
    if s.chars().count() > n {
        format!("{c}…")
    } else {
        c
    }
}

fn xml_esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// 导出为 Microsoft Project 能直接打开的 **MSPDI XML**（`Project 文件(*.xml)`）。
///
/// 说明：`.mpp` 是微软未公开的私有二进制格式，没有任何合法的公开规范可依，
/// 第三方只能读不能写；官方对外交换格式就是这份 MSPDI XML，Project 双击打开后
/// 与 `.mpp` 的内容等价（任务、层级、工期、前置关系齐全）。
/// 工期按每天 8 小时折算成 `PT<小时>H0M0S`，前置类型按 MSPDI 枚举 FS=1 / SS=3 / FF=0 / SF=2。
pub fn mspdi(sheet: &Sheet, title: &str) -> Option<String> {
    let mut list = rows(sheet);
    if list.is_empty() {
        return None;
    }
    list.sort_by_key(|r| (r.start, r.depth));

    let mut uids = std::collections::HashMap::new();
    for (i, r) in list.iter().enumerate() {
        uids.insert(r.id.clone(), i + 1);
    }
    let min_day = list.iter().map(|r| r.start).min().unwrap_or(0);
    let max_day = list.iter().map(|r| r.start + r.days.max(1)).max().unwrap_or(1);

    fn stamp(day: i64, hh: u32) -> String {
        let (y, m, d) = civil_from_days(day);
        format!("{y:04}-{m:02}-{d:02}T{hh:02}:00:00")
    }

    let mut s = String::new();
    s.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n");
    s.push_str("<Project xmlns=\"http://schemas.microsoft.com/project\">\n");
    s.push_str(&format!("  <Name>{}</Name>\n", xml_esc(title)));
    s.push_str(&format!("  <Title>{}</Title>\n", xml_esc(title)));
    s.push_str("  <ScheduleFromStart>1</ScheduleFromStart>\n");
    s.push_str("  <MinutesPerDay>480</MinutesPerDay>\n");
    s.push_str("  <MinutesPerWeek>2400</MinutesPerWeek>\n");
    s.push_str("  <DaysPerMonth>20</DaysPerMonth>\n");
    s.push_str(&format!("  <StartDate>{}</StartDate>\n", stamp(min_day, 8)));
    s.push_str(&format!("  <FinishDate>{}</FinishDate>\n", stamp(max_day - 1, 17)));
    s.push_str("  <Tasks>\n");
    for (i, r) in list.iter().enumerate() {
        let uid = i + 1;
        let days = r.days.max(1);
        let fin = r.start + days - 1;
        let hours = days * 8;
        s.push_str("    <Task>\n");
        s.push_str(&format!("      <UID>{uid}</UID>\n"));
        s.push_str(&format!("      <ID>{uid}</ID>\n"));
        s.push_str(&format!("      <Name>{}</Name>\n", xml_esc(&r.text)));
        // 1 = 固定工期，与 XMind 的「工期」语义一致
        s.push_str("      <Type>1</Type>\n");
        s.push_str("      <IsNull>0</IsNull>\n");
        s.push_str(&format!("      <OutlineLevel>{}</OutlineLevel>\n", r.depth.min(9) + 1));
        s.push_str("      <Priority>500</Priority>\n");
        s.push_str(&format!("      <Start>{}</Start>\n", stamp(r.start, 8)));
        s.push_str(&format!("      <Finish>{}</Finish>\n", stamp(fin, 17)));
        s.push_str(&format!("      <Duration>PT{hours}H0M0S</Duration>\n"));
        s.push_str("      <DurationFormat>7</DurationFormat>\n");
        let pc = if r.done { 100 } else { r.prog.unwrap_or(0.0).round().clamp(0.0, 100.0) as u32 };
        s.push_str(&format!("      <PercentComplete>{pc}</PercentComplete>\n"));
        s.push_str(&format!("      <PercentWorkComplete>{pc}</PercentWorkComplete>\n"));
        for (pid, kind) in &r.preds {
            let Some(&pu) = uids.get(pid) else { continue };
            let t = match kind.to_ascii_uppercase().as_str() {
                "FF" => 0,
                "SF" => 2,
                "SS" => 3,
                _ => 1, // FS，缺省
            };
            s.push_str("      <PredecessorLink>\n");
            s.push_str(&format!("        <PredecessorUID>{pu}</PredecessorUID>\n"));
            s.push_str(&format!("        <Type>{t}</Type>\n"));
            s.push_str("        <CrossProject>0</CrossProject>\n");
            s.push_str("        <LinkLag>0</LinkLag>\n");
            s.push_str("        <LagFormat>7</LagFormat>\n");
            s.push_str("      </PredecessorLink>\n");
        }
        s.push_str("    </Task>\n");
    }
    s.push_str("  </Tasks>\n");
    s.push_str("</Project>\n");
    Some(s)
}

/// `YYYY-MM-DD` → 1970-01-01 起算的天数
pub fn parse_day(s: &str) -> Option<i64> {
    let s = s.trim();
    let mut it = s.split('-');
    let y: i64 = it.next()?.parse().ok()?;
    let m: u32 = it.next()?.parse().ok()?;
    let d: u32 = it.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(days_from_civil(y, m, d))
}

/// `15d` / `15` → 15
pub fn parse_dur(s: &str) -> i64 {
    let t: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    t.parse().unwrap_or(1)
}

/// days since 1970-01-01 (Howard Hinnant's civil algorithm)
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u32;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe as i64 - 719468
}

pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn fmt_day(d: i64) -> String {
    let (y, m, dd) = civil_from_days(d);
    format!("{y}-{m:02}-{dd:02}")
}

/// 今天（本地时间按北京时间算，与界面一致）
pub fn today() -> i64 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    (secs + 8 * 3600) / 86400
}
