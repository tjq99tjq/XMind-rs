//! 附件 / 录音备注 / 内联样式 的往返（XMind 8 兼容格式）。

use xmind_core::col::Col;
use xmind_core::model::{Doc, Shape, TopicStyle};

fn tmp(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(name)
}

#[test]
fn attachment_survives_roundtrip() {
    let mut doc = Doc::new();
    let root = doc.sheet().root.id.clone();
    let tid = doc
        .add_attachment(&root, "员工辞职申请表.doc", "doc", b"DOC-BYTES".to_vec())
        .expect("add attachment");
    let p = tmp("xr_attach_rt.xmind");
    xmind_core::fmt::save_xmind(&doc, &p).unwrap();

    let back = xmind_core::fmt::load_xmind(&p).unwrap();
    let t = back.topic(&tid).expect("附件主题还在");
    let link = t.link.clone().expect("附件必须保留 xlink:href");
    assert!(link.starts_with("xap:attachments/"), "link={link}");
    assert_eq!(t.text, "员工辞职申请表.doc");
    let aid = Doc::attachment_asset(&link).expect("能解析出包内文件名").to_string();
    let data = &back.assets.get(&aid).expect("附件字节装回来了").data;
    assert_eq!(data, &b"DOC-BYTES".to_vec());
}

#[test]
fn audio_note_is_attachment_with_mp3_ext() {
    let mut doc = Doc::new();
    let root = doc.sheet().root.id.clone();
    let tid = doc.add_attachment(&root, "录音 12-01.mp3", "mp3", vec![0u8; 64]).unwrap();
    let p = tmp("xr_audio_rt.xmind");
    xmind_core::fmt::save_xmind(&doc, &p).unwrap();
    let back = xmind_core::fmt::load_xmind(&p).unwrap();
    let link = back.topic(&tid).unwrap().link.clone().unwrap();
    assert!(link.ends_with(".mp3"), "录音应以 mp3 存在包里: {link}");
}

#[test]
fn inline_style_is_written_back_with_style_id() {    let mut doc = Doc::new();
    let root = doc.sheet().root.id.clone();
    let tid = doc.topic_mut(&root).map(|t| t.id.clone()).unwrap();
    if let Some(t) = doc.topic_mut(&tid) {
        t.style = Some(TopicStyle {
            fill: Some(Col::rgb(0x33, 0x99, 0xFF)),
            text: Some(Col::rgb(0xFF, 0xFF, 0xFF)),
            stroke: Some(Col::rgb(0x22, 0x66, 0xAA)),
            stroke_w: Some(2.0),
            font_size: Some(14.0),
            bold: Some(true),
            italic: None,
            shape: Some(Shape::Round),
        });
    }
    let p = tmp("xr_style_rt.xmind");
    xmind_core::fmt::save_xmind(&doc, &p).unwrap();

    let back = xmind_core::fmt::load_xmind(&p).unwrap();
    let sid = back.topic(&tid).unwrap().style_id.clone().expect("style-id 必须写回");
    assert!(sid.starts_with("xr"), "sid={sid}");

    // styles.xml 里要有对应定义，且颜色/形状都对
    let z = std::fs::File::open(&p).unwrap();
    let mut zip = zip::ZipArchive::new(z).unwrap();
    let mut styles = String::new();
    {
        use std::io::Read;
        zip.by_name("styles.xml").unwrap().read_to_string(&mut styles).unwrap();
    }
    assert!(styles.contains(&format!("id=\"{sid}\"")), "styles.xml 缺少定义: {styles}");
    assert!(styles.contains("svg:fill=\"#3399FF\""), "{styles}");
    assert!(styles.contains("org.xmind.topicShape.roundedRect"), "{styles}");
    assert!(styles.contains("fo:font-weight=\"bold\""), "{styles}");
}

fn styled_doc() -> (Doc, String) {
    let mut doc = Doc::new();
    let root = doc.sheet().root.id.clone();
    let tid = doc.topic_mut(&root).map(|t| t.id.clone()).unwrap();
    if let Some(t) = doc.topic_mut(&tid) {
        t.style = Some(TopicStyle {
            fill: Some(Col::rgb(0xFF, 0x00, 0x00)),
            text: None,
            stroke: None,
            stroke_w: None,
            font_size: None,
            bold: None,
            italic: None,
            shape: Some(Shape::Round),
        });
    }
    (doc, tid)
}

fn styles_of(p: &std::path::Path) -> String {
    let z = std::fs::File::open(p).unwrap();
    let mut zip = zip::ZipArchive::new(z).unwrap();
    let mut s = String::new();
    {
        use std::io::Read;
        zip.by_name("styles.xml").unwrap().read_to_string(&mut s).unwrap();
    }
    s
}

#[test]
fn style_merges_into_shell_styles_xml() {
    // 包里已有 styles.xml，但只有空根节点（没有任何 automatic-styles）
    let (mut doc, tid) = styled_doc();
    doc.passthrough.push((
        "styles.xml".into(),
        br#"<?xml version="1.0" encoding="UTF-8" standalone="no"?><styles xmlns="urn:xmind:xmap:xmlns:style:2.0" version="2.0"></styles>"#
            .to_vec(),
    ));
    let p = tmp("xr_style_shell.xmind");
    xmind_core::fmt::save_xmind(&doc, &p).unwrap();
    let styles = styles_of(&p);
    let back = xmind_core::fmt::load_xmind(&p).unwrap();
    let sid = back.topic(&tid).unwrap().style_id.clone().expect("style-id");
    assert!(styles.contains(&format!("id=\"{sid}\"")), "空壳 styles.xml 里没塞进定义: {styles}");
    assert!(styles.contains("svg:fill=\"#FF0000\""), "{styles}");
}

#[test]
fn style_merges_into_self_closing_automatic_styles() {
    let (mut doc, tid) = styled_doc();
    doc.passthrough.push((
        "styles.xml".into(),
        br#"<?xml version="1.0" encoding="UTF-8" standalone="no"?><xmap-styles xmlns="urn:xmind:xmap:xmlns:style:2.0" xmlns:fo="http://www.w3.org/1999/XSL/Format" xmlns:svg="http://www.w3.org/2000/svg" version="2.0"><automatic-styles/></xmap-styles>"#
            .to_vec(),
    ));
    let p = tmp("xr_style_selfclose.xmind");
    xmind_core::fmt::save_xmind(&doc, &p).unwrap();
    let styles = styles_of(&p);
    let back = xmind_core::fmt::load_xmind(&p).unwrap();
    let sid = back.topic(&tid).unwrap().style_id.clone().expect("style-id");
    assert!(styles.contains(&format!("id=\"{sid}\"")), "自闭合 automatic-styles 没展开: {styles}");
    assert!(!styles.contains("<automatic-styles/>"), "应当已展开: {styles}");
}
