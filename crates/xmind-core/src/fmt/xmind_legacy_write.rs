//! Writer for legacy XMind 8 (`content.xml`) files.
//!
//! Goal: produce a .xmind package that XMind 8 Update 9 can open directly,
//! preserving the tree, markers, labels, notes, structure class, links,
//! boundaries, summaries and relationships. Embedded images are intentionally
//! skipped for now (XMind's `xhtml:img` / `xap:resources` handling is strict and
//! a malformed one makes XMind reject the whole file).

use crate::model::*;
use crate::XRResult;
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
    let xml = build_content(doc);
    let file = std::fs::File::create(path)?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    zip.start_file("content.xml", opts)?;
    zip.write_all(xml.as_bytes())?;
    zip.start_file("meta.xml", opts)?;
    zip.write_all(META.as_bytes())?;
    zip.start_file("styles.xml", opts)?;
    zip.write_all(STYLES.as_bytes())?;
    zip.start_file("META-INF/manifest.xml", opts)?;
    zip.write_all(MANIFEST.as_bytes())?;

    // keep binary assets in the package so nothing is lost even though we
    // don't reference them from content.xml yet
    for (id, a) in &doc.assets {
        let ext = if a.kind.eq_ignore_ascii_case("jpeg") || a.kind.eq_ignore_ascii_case("jpg") { "jpg" } else { "png" };
        zip.start_file(format!("resources/{id}.{ext}"), opts)?;
        zip.write_all(&a.data)?;
    }
    zip.finish()?;
    Ok(())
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

fn build_content(doc: &Doc) -> String {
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
        s.push_str(&format!("<sheet id=\"{}\">", esc(&sh.id)));
        s.push_str(&format!("<title>{}</title>", esc(&sh.title)));
        topic_xml(&mut s, &sh.root);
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

fn topic_xml(s: &mut String, t: &Topic) {
    s.push_str(&format!("<topic id=\"{}\"", esc(&t.id)));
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
            topic_xml(s, &sm.topic);
            s.push_str("</summary>");
        }
        s.push_str("</summaries>");
    }

    if !t.children.is_empty() || !t.detached.is_empty() {
        s.push_str("<children>");
        if !t.children.is_empty() {
            s.push_str("<topics type=\"attached\">");
            for c in &t.children {
                topic_xml(s, c);
            }
            s.push_str("</topics>");
        }
        if !t.detached.is_empty() {
            s.push_str("<topics type=\"detached\">");
            for c in &t.detached {
                topic_xml(s, c);
            }
            s.push_str("</topics>");
        }
        s.push_str("</children>");
    }
    s.push_str("</topic>");
}
