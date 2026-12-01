//! Writer for legacy XMind 8 (`content.xml`) files.
//!
//! Goal: produce a .xmind package that XMind 8 Update 9 can open directly,
//! preserving the tree, markers, labels, notes, structure class, links,
//! boundaries, summaries and relationships. Embedded images are written as
//! `<xhtml:img xhtml:src="xap:resources/…">` alongside the packaged resources.

use crate::model::*;
use crate::XRResult;
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;

const META: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<meta xmlns="urn:xmind:xmap:xmlns:meta:2.0" version="2.0">
<Creator><Name>XMind-RS</Name><Version>0.2.0</Version></Creator>
</meta>"#;

const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<styles xmlns="urn:xmind:xmap:xmlns:style:2.0" version="2.0">
</styles>"#;

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<manifest xmlns="urn:xmind:xmap:xmlns:manifest:1.0">
<file-entry full-path="content.xml" media-type="text/xml"/>
<file-entry full-path="META-INF/" media-type=""/>
<file-entry full-path="META-INF/manifest.xml" media-type="text/xml"/>
<file-entry full-path="meta.xml" media-type="text/xml"/>
<file-entry full-path="styles.xml" media-type="text/xml"/>
</manifest>"#;

pub fn write(doc: &Doc, path: &Path) -> XRResult<()> {
    // 每个 asset 的目标文件名：图片进 resources/（旧版兼容），
    // 附件/录音等其它文件进 attachments/（XMind 8 原生位置）。
    let mut asset_paths: HashMap<String, String> = HashMap::new();
    for (id, a) in &doc.assets {
        if id.starts_with("mk:") {
            continue; // 内置标记图标不写入用户文件
        }
        if is_image(a) {
            asset_paths.insert(id.clone(), format!("resources/{id}.{}", asset_ext(a)));
        } else {
            asset_paths.insert(id.clone(), format!("attachments/{id}.{}", asset_ext(a)));
        }
    }
    let mut style_defs: Vec<(String, String)> = Vec::new();
    let xml = build_content(doc, &asset_paths, &mut style_defs);
    let styles_xml = merge_styles(doc, &style_defs);    let file = std::fs::File::create(path)?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    zip.start_file("content.xml", opts)?;
    zip.write_all(xml.as_bytes())?;

    // 原包里其余条目按原字节写回：styles.xml（主题样式表）、meta.xml、
    // Revisions/*（历史修订）、Thumbnails/*（预览图）、metadata.json 等。
    // 与本次要写的 resources/attachments 同名条目跳过，避免 zip 内重复条目。
    let mut kept: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (name, data) in &doc.passthrough {
        let skip = name == "content.xml"
            || name == "content.json"
            || name == "xmindrs.json"
            || (styles_xml.is_some() && name == "styles.xml")
            || asset_paths.values().any(|p| p == name);
        if skip {
            continue;
        }
        zip.start_file(name.as_str(), opts)?;
        zip.write_all(data)?;
        kept.insert(name.clone());
    }
    // 手上有内联样式定义时用改写后的 styles.xml，否则沿用原来的
    if let Some(sx) = &styles_xml {
        zip.start_file("styles.xml", opts)?;
        zip.write_all(sx.as_bytes())?;
        kept.insert("styles.xml".into());
    }
    // 原包缺失的必备条目补默认模板
    if !kept.contains("meta.xml") {
        zip.start_file("meta.xml", opts)?;
        zip.write_all(META.as_bytes())?;
    }
    if !kept.contains("styles.xml") {
        zip.start_file("styles.xml", opts)?;
        zip.write_all(STYLES.as_bytes())?;
    }
    if !kept.contains("META-INF/manifest.xml") {
        zip.start_file("META-INF/manifest.xml", opts)?;
        zip.write_all(MANIFEST.as_bytes())?;
    }

    for (id, a) in &doc.assets {
        if id.starts_with("mk:") {
            continue;
        }
        let name = asset_paths
            .get(id)
            .cloned()
            .unwrap_or_else(|| format!("resources/{id}.{}", asset_ext(a)));
        zip.start_file(name, opts)?;
        zip.write_all(&a.data)?;
    }
    zip.finish()?;
    Ok(())
}

/// 图片类 asset（只有它们用 `<xhtml:img>` 内嵌）；其余按附件处理。
pub fn is_image(a: &Asset) -> bool {
    let k = a.kind.trim_start_matches('.').to_ascii_lowercase();
    if matches!(k.as_str(), "png" | "jpg" | "jpeg" | "gif" | "svg" | "webp" | "bmp") {
        return true;
    }
    a.data.starts_with(b"\x89PNG")
        || a.data.starts_with(b"\xff\xd8")
        || a.data.starts_with(b"GIF8")
        || a.data.starts_with(b"RIFF")
}

fn asset_ext(a: &Asset) -> String {
    let k = a.kind.trim_start_matches('.').to_ascii_lowercase();
    let k = if k == "jpeg" { "jpg".to_string() } else { k };
    if !k.is_empty() && k.len() <= 8 && k.chars().all(|c| c.is_ascii_alphanumeric()) {
        return k;
    }
    if a.data.starts_with(b"\x89PNG") {
        "png".into()
    } else if a.data.starts_with(b"\xff\xd8") {
        "jpg".into()
    } else if a.data.starts_with(b"GIF8") {
        "gif".into()
    } else {
        "bin".into()
    }
}

/// 一条 XMind 8 内联样式定义：`<style id type="topic"><topic-properties …/></style>`
/// 属性名取自真实文件（svg:fill / fo:color / line-color / shape-class …）。
fn style_def(id: &str, st: &TopicStyle) -> String {
    let mut p = String::new();
    if let Some(f) = st.fill {
        p.push_str(&format!(" svg:fill=\"{}\"", f.to_hex()));
    }
    if let Some(c) = st.text {
        p.push_str(&format!(" fo:color=\"{}\"", c.to_hex()));
    }
    if let Some(c) = st.stroke {
        p.push_str(&format!(" line-color=\"{}\"", c.to_hex()));
    }
    if let Some(w) = st.stroke_w {
        p.push_str(&format!(" line-width=\"{}pt\"", w));
    }
    if let Some(sz) = st.font_size {
        p.push_str(&format!(" fo:font-size=\"{}pt\"", sz));
    }
    if let Some(b) = st.bold {
        p.push_str(&format!(" fo:font-weight=\"{}\"", if b { "bold" } else { "normal" }));
    }
    if let Some(i) = st.italic {
        p.push_str(&format!(" fo:font-style=\"{}\"", if i { "italic" } else { "normal" }));
    }
    if let Some(sh) = st.shape {
        p.push_str(&format!(" shape-class=\"{}\"", shape_class(sh)));
    }
    format!("<style id=\"{}\" name=\"\" type=\"topic\"><topic-properties{}/></style>", esc(id), p)
}

fn shape_class(sh: Shape) -> &'static str {
    match sh {
        Shape::Rect => "org.xmind.topicShape.rect",
        Shape::Round => "org.xmind.topicShape.roundedRect",
        Shape::Ellipse => "org.xmind.topicShape.ellipse",
        Shape::Diamond => "org.xmind.topicShape.diamond",
        Shape::Underline => "org.xmind.topicShape.underline",
        Shape::Capsule => "org.xmind.topicShape.capsule",
    }
}

/// 把新样式塞进原来的 styles.xml（`<automatic-styles>` 里），没有就补一份最小的
fn merge_styles(doc: &Doc, defs: &[(String, String)]) -> Option<String> {
    if defs.is_empty() {
        return None;
    }
    let ins: String = defs.iter().map(|(_, x)| x.clone()).collect();
    let base = doc
        .passthrough
        .iter()
        .find(|(n, _)| n == "styles.xml")
        .map(|(_, d)| String::from_utf8_lossy(d).to_string());
    match base {
        Some(mut b) => {
            if let Some(pos) = b.find("</automatic-styles>") {
                b.insert_str(pos, &ins);
                return Some(b);
            }
            // 空的自闭合节点要先展开，否则样式塞不进去
            if let Some(pos) = b.find("<automatic-styles/>") {
                let orig = "<automatic-styles/>";
                b.replace_range(
                    pos..pos + orig.len(),
                    &format!("<automatic-styles>{ins}</automatic-styles>"),
                );
                return Some(b);
            }
            // 根元素里还没有 automatic-styles，就在根结束标签前补一段
            for tag in ["</xmap-styles>", "</styles>", "</style-sheet>"] {
                if let Some(pos) = b.find(tag) {
                    b.insert_str(pos, &format!("<automatic-styles>{ins}</automatic-styles>"));
                    return Some(b);
                }
            }
            // 连根结束标签都找不到（自闭合根），改写它也救不回来，按最小新文件处理
            None
        }
        None => Some(format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\
<xmap-styles xmlns=\"urn:xmind:xmap:xmlns:style:2.0\" \
xmlns:fo=\"http://www.w3.org/1999/XSL/Format\" \
xmlns:svg=\"http://www.w3.org/2000/svg\" version=\"2.0\">\
<automatic-styles>{ins}</automatic-styles></xmap-styles>"
        )),
    }
}

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

fn build_content(doc: &Doc, imgs: &HashMap<String, String>, styles: &mut Vec<(String, String)>) -> String {
    let mut s = String::new();
    s.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n");
    s.push_str(
        "<xmap-content xmlns=\"urn:xmind:xmap:xmlns:content:2.0\" \
         xmlns:fo=\"http://www.w3.org/1999/XSL/Format\" \
         xmlns:svg=\"http://www.w3.org/2000/svg\" \
         xmlns:xhtml=\"http://www.w3.org/1999/xhtml\" \
         xmlns:xlink=\"http://www.w3.org/1999/xlink\" version=\"2.0\">",
    );
    for sh in &doc.core.sheets {
        // theme 属性是 sheet 配色的入口，丢了整张图的颜色就回默认
        match &sh.theme {
            Some(th) => s.push_str(&format!("<sheet id=\"{}\" theme=\"{}\">", esc(&sh.id), esc(th))),
            None => s.push_str(&format!("<sheet id=\"{}\">", esc(&sh.id))),
        }
        s.push_str(&format!("<title>{}</title>", esc(&sh.title)));
        topic_xml(&mut s, &sh.root, imgs, styles);
        if !sh.relationships.is_empty() {
            s.push_str("<relationships>");
            for r in &sh.relationships {
                s.push_str(&format!(
                    "<relationship id=\"{}\" end1=\"{}\" end2=\"{}\"/>",
                    esc(&r.id),
                    esc(&r.a),
                    esc(&r.b)
                ));
            }
            s.push_str("</relationships>");
        }
        s.push_str("</sheet>");
    }
    s.push_str("</xmap-content>");
    s
}

fn topic_xml(s: &mut String, t: &Topic, imgs: &HashMap<String, String>, styles: &mut Vec<(String, String)>) {
    // 有自绘样式就保证有一条能引用到的 <style> 定义；只是从原文件带出来的
    // style-id 则原样写回（定义还在原来的 styles.xml 里）。
    let style_id = if t.style.is_some() {
        let sid = match &t.style_id {
            Some(id) if id.starts_with("xr") => id.clone(),
            _ => format!("xr{}", t.id),
        };
        if !styles.iter().any(|(id, _)| id == &sid) {
            styles.push((sid.clone(), style_def(&sid, t.style.as_ref().unwrap())));
        }
        Some(sid)
    } else {
        t.style_id.clone()
    };
    s.push_str(&format!("<topic id=\"{}\"", esc(&t.id)));
    if let Some(sid) = &style_id {
        s.push_str(&format!(" style-id=\"{}\"", esc(sid)));
    }
    if let Some(st) = &t.structure {
        s.push_str(&format!(" structure-class=\"{}\"", st.to_xmind_class()));
    }
    if let Some(l) = &t.link {
        s.push_str(&format!(" xlink:href=\"{}\"", esc(l)));
    }
    if !t.expanded {
        s.push_str(" branch=\"folded\"");
    }
    s.push('>');
    s.push_str(&format!("<title>{}</title>", esc(&t.text)));

    // embedded image, referenced through the packaged resources folder
    if let Some(im) = &t.image {
        let src = imgs
            .get(&im.asset)
            .cloned()
            .unwrap_or_else(|| format!("resources/{}.png", im.asset));
        let (w, h) = (if im.w > 0.0 { im.w } else { 120.0 }, if im.h > 0.0 { im.h } else { 90.0 });
        s.push_str(&format!(
            "<xhtml:img xhtml:src=\"xap:{}\" svg:width=\"{}\" svg:height=\"{}\" xhtml:alt=\"图片\"/>",
            esc(&src),
            w,
            h
        ));
    }

    if !t.markers.is_empty() {
        s.push_str("<marker-refs>");
        for m in &t.markers {
            s.push_str(&format!("<marker-ref marker-id=\"{}\"/>", esc(&m.to_xmind_id())));
        }
        s.push_str("</marker-refs>");
    }
    if !t.labels.is_empty() {
        s.push_str("<labels>");
        for l in &t.labels {
            s.push_str(&format!("<label>{}</label>", esc(l)));
        }
        s.push_str("</labels>");
    }
    if let Some(n) = &t.note {
        if !n.trim().is_empty() {
            s.push_str(&format!("<notes><plain>{}</plain></notes>", esc(n)));
        }
    }
    // keep XMind 8 gantt scheduling data intact
    if let Some(ti) = &t.task {
        s.push_str("<extensions><extension provider=\"org.xmind.ui.taskInfo\"><content>");
        if !ti.start.is_empty() {
            s.push_str(&format!("<start-date>{}</start-date>", esc(&ti.start)));
        }
        if !ti.duration.is_empty() {
            s.push_str(&format!("<duration>{}</duration>", esc(&ti.duration)));
        }
        if !ti.predecessors.is_empty() {
            s.push_str("<predecessors>");
            for p in &ti.predecessors {
                let k = if p.kind.is_empty() { "FS" } else { p.kind.as_str() };
                s.push_str(&format!("<predecessor task-id=\"{}\" type=\"{}\"/>", esc(&p.task_id), esc(k)));
            }
            s.push_str("</predecessors>");
        }
        s.push_str("</content></extension></extensions>");
    }

    if !t.boundaries.is_empty() {
        s.push_str("<boundaries>");
        for b in &t.boundaries {
            s.push_str(&format!("<boundary id=\"{}\" range=\"({},{})\">", esc(&b.id), b.start, b.end));
            if let Some(lbl) = &b.label {
                s.push_str(&format!("<title>{}</title>", esc(lbl)));
            }
            s.push_str("</boundary>");
        }
        s.push_str("</boundaries>");
    }
    if !t.summaries.is_empty() {
        s.push_str("<summaries>");
        for sm in &t.summaries {
            s.push_str(&format!("<summary id=\"{}\" range=\"({},{})\">", esc(&sm.id), sm.start, sm.end));
            topic_xml(s, &sm.topic, imgs, styles);
            s.push_str("</summary>");
        }
        s.push_str("</summaries>");
    }

    if !t.children.is_empty() || !t.detached.is_empty() {
        s.push_str("<children>");
        if !t.children.is_empty() {
            s.push_str("<topics type=\"attached\">");
            for c in &t.children {
                topic_xml(s, c, imgs, styles);
            }
            s.push_str("</topics>");
        }
        if !t.detached.is_empty() {
            s.push_str("<topics type=\"detached\">");
            for c in &t.detached {
                topic_xml(s, c, imgs, styles);
            }
            s.push_str("</topics>");
        }
        s.push_str("</children>");
    }
    s.push_str("</topic>");
}
