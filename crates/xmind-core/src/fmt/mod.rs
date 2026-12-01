pub mod freemind;
pub mod markdown;
pub mod opml;
pub mod plaintext;
pub mod xmind_legacy;
pub mod xmind_legacy_write;
pub mod xmind_zen;
pub mod xml_util;

use crate::model::Doc;
use crate::XRResult;
use std::path::Path;

/// Load a .xmind file (new JSON format or legacy XMind 8 XML).
pub fn load_xmind(path: &Path) -> XRResult<Doc> {
    let file = std::fs::File::open(path)?;
    let mut zip = zip::ZipArchive::new(file)?;
    let read_entry = |zip: &mut zip::ZipArchive<std::fs::File>, name: &str| -> Option<String> {
        let mut f = zip.by_name(name).ok()?;
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut f, &mut bytes).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    };
    // prefer our own lossless extension
    if let Some(s) = read_entry(&mut zip, "xmindrs.json") {
        if let Ok(core) = serde_json::from_str::<crate::model::DocCore>(&s) {
            let mut doc = Doc { core, assets: Default::default(), passthrough: Vec::new() };
            load_assets(&mut zip, &mut doc);
            return Ok(doc);
        }
    }
    if let Some(s) = read_entry(&mut zip, "content.json") {
        let mut doc = xmind_zen::parse_content(&s)?;
        load_assets(&mut zip, &mut doc);
        return Ok(doc);
    }
    if let Some(s) = read_entry(&mut zip, "content.xml") {
        let mut doc = xmind_legacy::parse(&s)?;
        load_assets(&mut zip, &mut doc);
        load_passthrough(&mut zip, &mut doc);
        return Ok(doc);
    }
    Err(crate::XRErr::Other("不是有效的 .xmind 文件（缺少 content.json / content.xml）".into()))
}

/// 收集包里我们不重写的条目（styles.xml、meta.xml、Revisions/*、Thumbnails/* …），
/// 保存时原样写回，保住修订历史、缩略图与主题样式表。
fn load_passthrough<R: std::io::Read + std::io::Seek>(zip: &mut zip::ZipArchive<R>, doc: &mut Doc) {
    let mut names: Vec<String> = zip.file_names().map(|s| s.to_string()).collect();
    names.sort();
    for name in names {
        let short = name.trim_start_matches('/').to_string();
        if short.is_empty() || short.ends_with('/') {
            continue;
        }
        if short == "content.xml" || short == "content.json" || short == "xmindrs.json" || short.starts_with("resources/") {
            continue;
        }
        if let Ok(mut f) = zip.by_name(&name) {
            let mut data = Vec::new();
            if std::io::Read::read_to_end(&mut f, &mut data).is_ok() && !data.is_empty() {
                doc.passthrough.push((short, data));
            }
        }
    }
}

fn load_assets<R: std::io::Read + std::io::Seek>(zip: &mut zip::ZipArchive<R>, doc: &mut Doc) {
    let names: Vec<String> = zip.file_names().map(|s| s.to_string()).collect();
    for name in names {
        let short = name.trim_start_matches('/');
        // resources/ 放图片，attachments/ 放附件与录音（XMind 8 原生就是这样）
        let file = match short.strip_prefix("resources/").or_else(|| short.strip_prefix("attachments/")) {
            Some(f) if !f.is_empty() => f,
            _ => continue,
        };
        let id = file.split('.').next().unwrap_or(file).to_string();
        let ext = file.rsplit('.').next().unwrap_or("bin").to_ascii_lowercase();
        let kind = match ext.as_str() {
            "jpg" | "jpeg" => "jpeg".to_string(),
            "png" | "gif" | "svg" | "webp" | "bmp" => ext.clone(),
            _ => ext.clone(),
        };
        if let Ok(mut f) = zip.by_name(&name) {
            let mut data = Vec::new();
            if std::io::Read::read_to_end(&mut f, &mut data).is_ok() && !data.is_empty() {
                doc.assets.insert(id, crate::model::Asset { kind, data });
            }
        }
    }
}

/// Save a .xmind file in **legacy XMind 8 format** (`content.xml`), so that
/// XMind 8 / 25 can open the result directly. Falls back nothing: this is the
/// default writer now.
pub fn save_xmind(doc: &Doc, path: &Path) -> XRResult<()> {
    xmind_legacy_write::write(doc, path)
}
