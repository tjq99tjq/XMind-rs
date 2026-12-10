//! Application shell: toolbar, outline, properties, sheets bar, dialogs,
//! global shortcuts, autosave and preferences.

use crate::canvas;
use crate::editor::{swatches, Editor, GanttDrag, GanttDragKind};
use crate::i18n::{tr, Lang};
use crate::prefs::Prefs;
use egui::{Color32, Context, FontId, RichText};
use std::path::PathBuf;
use std::time::Instant;
use xmind_core::col::Col;
use xmind_core::id::new_id;
use xmind_core::marker::Marker;
use xmind_core::model::*;
use xmind_core::theme::THEMES;
use xmind_core::XRResult;

pub struct App {
    pub ed: Editor,
    pub lang: Lang,
    /// 上一帧是否有可编辑文本框正在输入（egui 只在 TextEdit 有焦点时写 ime 输出）。
    /// 用来决定 Tab/回车是画布建主题，还是交给文本框。
    pub text_typing: bool,
    /// 本帧从原始输入里摘下来的 Tab/回车/空格事件，稍后交回给画布处理
    pub held_nav_keys: Vec<egui::Event>,
    pub outline_visible: bool,
    pub props_visible: bool,
    pub ui_dark: bool,
    /// 界面深浅色跟随系统
    pub ui_follow_system: bool,
    /// 已经提示过「设为 .xmind 默认打开程序」
    pub assoc_prompted: bool,
    /// `.xmind` 当前默认是不是本程序。启动算一次、点「设为默认」后刷新，
    /// 菜单渲染只读这个缓存 —— 每帧去查注册表会不停拉起 reg.exe（弹黑框 + 卡顿）。
    pub assoc_is_default: bool,
    /// 首次启动的默认打开方式提示窗
    pub show_assoc_tip: bool,
    /// 设置默认打开方式的一次性提示（成功 / 需要去系统设置）
    pub assoc_msg: Option<(String, f64)>,
    pub show_new: bool,
    pub show_help: bool,
    pub show_about: bool,
    pub show_gantt: bool,
    pub show_filter: bool,
    pub filter_kind: crate::editor::FilterKind,
    pub filter_value: String,
    pub gantt_day_px: f32,
    pub rename_sheet: Option<(usize, String)>,
    pub recent: Vec<PathBuf>,
    pub note_buf: Option<(String, String)>,
    pub link_buf: Option<(String, String)>,
    pub bnd_buf: Option<(String, String)>,
    pub rel_buf: Option<(String, String)>,
    pub label_input: String,
    /// (topic id, 开始日期缓冲, 工期缓冲)
    pub task_buf: Option<(String, String, String)>,
    pub selftest_frames: Option<u32>,
    pub last_autosave: Instant,
    pub recovery: Vec<PathBuf>,
    /// 剪贴画窗口是否打开
    pub show_clipart: bool,
    /// 剪贴画缩略图缓存（按索引懒加载）
    pub clip_tex: Vec<Option<egui::TextureHandle>>,
    /// 关窗确认：有未保存改动时先问一句，别直接丢修改
    pub close_confirm: bool,
    /// 用户已经确认退出（保存完 / 选了不保存），这一帧放行
    pub allow_close: bool,
    /// 导出向导窗口
    pub show_export: bool,
    pub exp_filter: String,
    /// 选中的导出格式（扩展名）
    pub exp_sel: Option<&'static str>,
}

/// 导出向导的分组（照 XMind 8 的分类方式，只列本程序真能导出的格式）
const EXPORT_GROUPS: &[(&str, &[(&str, &str, &str)])] = &[
    (
        "文档",
        &[
            ("md", "Markdown 文本", "纯文本 + 层级标题"),
            ("txt", "纯文本大纲", "缩进大纲，每行一条主题"),
            ("html", "HTML 网页", "整图网页，浏览器里可缩放"),
            ("docx", "Microsoft Word", "层级大纲文档"),
            ("opml", "OPML 文件", "大纲交换格式"),
        ],
    ),
    ("甘特图", &[("xml", "Microsoft Project", "MSPDI XML，Project 双击即可打开")]),
    (
        "图片",
        &[
            ("png", "PNG 图片", "2 倍位图，贴报告够清"),
            ("svg", "SVG 矢量图", "无限缩放不糊"),
            ("pdf", "PDF 文档", "单页 PDF"),
        ],
    ),
    ("其他思维导图文件", &[("mm", "FreeMind", "FreeMind 的 .mm")]),
    ("表格文件", &[("xlsx", "Microsoft Excel", "按层级生成表格")]),
];

/// 向导里每个格式前面的小色块（只是分类提示，不追求和系统图标一致）
fn exp_icon_color(ext: &str) -> egui::Color32 {
    let c = match ext {
        "md" => (0x5B, 0x7A, 0x9E),
        "txt" => (0x8C, 0x8C, 0x8C),
        "html" => (0xD9, 0x77, 0x57),
        "docx" => (0x2B, 0x57, 0x9A),
        "opml" => (0x7A, 0x5A, 0xA6),
        "xml" => (0x3E, 0x8E, 0x5A),
        "png" => (0x2A, 0xA1, 0x98),
        "svg" => (0x9B, 0x59, 0xB6),
        "pdf" => (0xC0, 0x39, 0x2B),
        "mm" => (0x4C, 0x9A, 0x2A),
        _ => (0x21, 0x73, 0x46),
    };
    egui::Color32::from_rgb(c.0, c.1, c.2)
}

/// 界面样式：跟随系统交给 egui 的 System 偏好（系统切深浅色时自动跟着变），
/// 否则按 ui_dark 固定深/浅。
fn apply_theme(ctx: &Context, dark: bool, follow_system: bool) {
    let pref = if follow_system {
        egui::ThemePreference::System
    } else if dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    };
    ctx.set_theme(pref);
}

impl App {
    pub fn new(cc: &eframe::CreationContext, open_path: Option<PathBuf>, selftest: bool) -> App {
        let prefs = Prefs::load();
        // 界面样式：跟随系统 / 深色 / 浅色
        apply_theme(&cc.egui_ctx, prefs.ui_dark, prefs.ui_follow_system);
        let assoc_is_default = crate::assoc::is_default_handler();
        let show_assoc_tip = !prefs.assoc_prompted && !assoc_is_default;
        let mut app = App {
            ed: Editor::new(),
            lang: prefs.lang,
            text_typing: false,
            held_nav_keys: Vec::new(),
            outline_visible: prefs.outline,
            props_visible: true,
            ui_dark: prefs.ui_dark,
            ui_follow_system: prefs.ui_follow_system,
            assoc_prompted: prefs.assoc_prompted,
            assoc_is_default,
            show_assoc_tip,
            assoc_msg: None,
            show_new: false,
            show_help: false,
            show_about: false,
            show_gantt: std::env::var("XMIND_RS_GANTT").is_ok(),
            show_filter: false,
            filter_kind: crate::editor::FilterKind::Keyword,
            filter_value: String::new(),
            gantt_day_px: 6.0,
            rename_sheet: None,
            recent: prefs.recent.clone(),
            note_buf: None,
            link_buf: None,
            bnd_buf: None,
            rel_buf: None,
            label_input: String::new(),
            task_buf: None,
            selftest_frames: selftest.then_some(40),
            last_autosave: Instant::now(),
            recovery: Vec::new(),
            show_clipart: false,
            clip_tex: (0..crate::clipart::CLIPART.len()).map(|_| None).collect(),
            close_confirm: false,
            allow_close: false,
            show_export: false,
            exp_filter: String::new(),
            exp_sel: None,
        };
        // fonts
        if let Some(fam) = crate::fonts::install(&cc.egui_ctx) {
            eprintln!("[xmind-rs] CJK font: {fam}");
        }
        // 标记图标按屏幕缩放选档（16/24/32px），保证小尺寸下不糊
        app.ed.set_marker_tier(cc.egui_ctx.pixels_per_point());
        // startup state
        match open_path {
            Some(p) => {
                if let Err(e) = app.ed.load(p.clone()) {
                    eprintln!("打开失败: {e}");
                } else {
                    app.push_recent(p);
                }
            }
            None => {
                app.ed.load_doc(xmind_core::templates::make("blank"));
            }
        }
        app.scan_recovery();
        // 自测用的启动开关（不影响正常使用）
        if std::env::var("XMIND_RS_NUMBERING").is_ok() {
            app.ed.numbering = true;
        }
        if let Ok(v) = std::env::var("XMIND_RS_FILTER") {
            let (k, val) = match v.split_once(':') {
                Some((k, val)) => (k, val.to_string()),
                None => ("k", v),
            };
            app.ed.filter = Some(crate::editor::Filter {
                kind: match k {
                    "l" => crate::editor::FilterKind::Label,
                    "m" => crate::editor::FilterKind::Marker,
                    _ => crate::editor::FilterKind::Keyword,
                },
                value: val,
            });
        }
        app.ed.scene_ver += 1;
        app
    }

    fn push_recent(&mut self, p: PathBuf) {
        self.recent.retain(|x| x != &p);
        self.recent.insert(0, p);
        self.recent.truncate(10);
        // 记完立刻落盘：eframe 的 save 回调不保证被调用（未启用持久化时根本不触发），
        // 之前只改内存，关掉程序记录就没了
        self.save_prefs();
    }

    /// 关窗这一下：有未保存改动先拦下来问一句；干净状态则顺手清掉自动存档，
    /// 保证「正常关闭」不留恢复文件，下次启动不会平白弹一次恢复提示。
    fn confirm_close(&mut self, ctx: &Context) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if self.allow_close {
            clear_autosave();
            return;
        }
        if self.ed.dirty {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.close_confirm = true;
        } else {
            clear_autosave();
        }
    }

    fn scan_recovery(&mut self) {
        let dir = autosave_dir();
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().and_then(|e| e.to_str()) == Some("xmind") {
                    self.recovery.push(p);
                }
            }
        }
    }

    fn autosave_path(&self) -> PathBuf {
        let stem = self
            .ed
            .path
            .as_ref()
            .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
            .unwrap_or_else(|| "untitled".into());
        let mut name = String::new();
        for c in stem.chars() {
            if c.is_ascii_alphanumeric() || "._-".contains(c) {
                name.push(c);
            }
        }
        if name.is_empty() {
            name = "untitled".into();
        }
        autosave_dir().join(format!("{name}.xmind"))
    }

    fn autosave(&mut self) {
        if !self.ed.dirty {
            // 干净状态：清掉遗留自动存档，避免下次启动误弹恢复
            let _ = std::fs::remove_file(self.autosave_path());
            return;
        }
        let p = self.autosave_path();
        if xmind_core::fmt::save_xmind(&self.ed.doc, &p).is_ok() {
            self.ed.dirty = true; // autosave does not clear dirty
        }
    }

    // ---------- file actions ----------

    fn act_open(&mut self) {
        // 切文件前先落盘，不把未保存的改动悄悄丢掉
        if !self.ensure_saved() {
            return;
        }
        let Some(p) = rfd::FileDialog::new()
            .add_filter("XMind 及可导入格式", &["xmind", "md", "txt", "opml", "mm"])
            .pick_file()
        else {
            return;
        };
        match self.ed.load(p.clone()) {
            Ok(()) => {
                clear_autosave();
                self.push_recent(p);
            }
            Err(e) => self.toast(format!("打开失败: {e}")),
        }
    }

    /// 有未保存改动就先保存；用户取消另存为则返回 false（调用方中止后续动作）
    fn ensure_saved(&mut self) -> bool {
        if !self.ed.dirty {
            return true;
        }
        self.act_save();
        !self.ed.dirty
    }

    fn act_save(&mut self) {
        if self.ed.path.is_none() {
            self.act_save_as();
            return;
        }
        if let Err(e) = self.ed.save() {
            self.toast(format!("保存失败: {e}"));
        } else {
            self.toast("已保存");
            let _ = std::fs::remove_file(self.autosave_path());
            let p = self.ed.path.clone().unwrap();
            self.push_recent(p);
        }
    }

    /// 把 .xmind 的默认打开程序设成本程序（写 HKCU，不需要管理员权限）。
    fn act_set_xmind_default(&mut self) {
        match crate::assoc::register() {
            Ok(()) => {
                self.assoc_prompted = true;
                self.assoc_is_default = crate::assoc::is_default_handler();
                self.save_prefs();
                let msg = if crate::assoc::pinned_to_other() {
                    "已登记关联；系统「默认应用」里已指定了别的程序，请到 设置 → 应用 → 默认应用 里选 XMind-RS"
                } else {
                    "已把 XMind-RS 设为 .xmind 的默认打开程序"
                };
                self.ed.toast = Some((msg.to_string(), 6.0));
            }
            Err(e) => self.ed.toast = Some((format!("设置默认打开方式失败：{e}"), 6.0)),
        }
    }

    fn act_save_as(&mut self) {
        let Some(p) = rfd::FileDialog::new()
            .add_filter("XMind", &["xmind"])
            .set_file_name("未命名.xmind")
            .save_file()
        else {
            return;
        };
        match self.ed.save_as(p.clone()) {
            Ok(()) => {
                self.toast("已保存");
                self.push_recent(p);
            }
            Err(e) => self.toast(format!("保存失败: {e}")),
        }
    }

    fn act_new_template(&mut self, id: &str) {
        if !self.ensure_saved() {
            return;
        }
        clear_autosave();
        self.ed.load_doc(xmind_core::templates::make(id));
        // 模板生成了实际内容，属于“没保存过的新文档”，关掉时该问一句
        self.ed.dirty = id != "blank";
        self.show_new = false;
    }

    fn act_export(&mut self, ext: &str) {
        let name = self
            .ed
            .path
            .as_ref()
            .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
            .unwrap_or_else(|| "导出".into());
        let Some(p) = rfd::FileDialog::new()
            .add_filter(ext, &[ext])
            .set_file_name(format!("{name}.{ext}"))
            .save_file()
        else {
            return;
        };
        match xmind_core::export::export(&self.ed.doc, &p, 2.0) {
            Ok(()) => self.toast(format!("已导出 {}", p.display())),
            Err(e) => self.toast(format!("导出失败: {e}")),
        }
    }

    /// 甘特图导出：与窗口里看到的是同一套图元（`xmind_core::gantt`），
    /// 只是把 egui 自绘换成 PNG / SVG / PDF 三个落盘格式。
    /// 配色固定走浅色（白底深字），导出的图多半拿去打印或贴到报告里，不跟界面深浅走。
    fn act_gantt_export(&mut self, ext: &str) {
        let name = self
            .ed
            .path
            .as_ref()
            .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
            .unwrap_or_else(|| "甘特图".into());
        let Some(p) = rfd::FileDialog::new()
            .add_filter(ext, &[ext])
            .set_file_name(format!("{name}-甘特图.{ext}"))
            .save_file()
        else {
            return;
        };
        let book = xmind_core::export::raster::FontBook::load();
        let opts = xmind_core::gantt::GanttOpts {
            day_px: self.gantt_day_px.max(6.0),
            today: xmind_core::gantt::today(),
            ..Default::default()
        };
        let scene = {
            let sheet = self.ed.doc.sheet();
            xmind_core::gantt::build(sheet, &opts)
        };
        let Some(sc) = scene else {
            self.toast("这个画布没有排期数据，没有可导出的甘特图");
            return;
        };
        // 2 倍出图给打印用；任务多、横向拉得宽时按像素上限退让，别撞到光栅化上限
        let scale = (11000.0 / sc.bounds.w.max(1.0)).min(2.0).max(1.0);
        let res = match ext {
            "png" => xmind_core::export::raster::render_png_with(&sc, &self.ed.doc, scale, &book)
                .map_err(|e| e.to_string())
                .and_then(|b| std::fs::write(&p, b).map_err(|e| e.to_string())),
            "svg" => std::fs::write(&p, xmind_core::export::svg::render(&sc, &self.ed.doc, 1.0))
                .map_err(|e| e.to_string()),
            "pdf" => xmind_core::export::pdf::render_pdf(&sc, &self.ed.doc, scale)
                .map_err(|e| e.to_string())
                .and_then(|b| std::fs::write(&p, b).map_err(|e| e.to_string())),
            // Microsoft Project 只认 MSPDI XML（.mpp 是私有二进制格式，写不了）
            "xml" => xmind_core::gantt::mspdi(self.ed.doc.sheet(), &name)
                .ok_or_else(|| "没有可导出的排期数据".to_string())
                .and_then(|s| std::fs::write(&p, s).map_err(|e| e.to_string())),
            other => Err(format!("不支持的导出格式: .{other}")),
        };
        match res {
            Ok(()) => self.toast(format!("已导出甘特图 {}", p.display())),
            Err(e) => self.toast(format!("导出失败: {e}")),
        }
    }

    /// 导出向导：照 XMind 8 的导出对话框来做——按类分组的格式树、顶部关键词过滤、
    /// 底部「取消 / 导出」。选中的格式落到既有的 `act_export` / `act_gantt_export`。
    fn export_wizard(&mut self, ctx: &Context) {
        if !self.show_export {
            return;
        }
        let has_sched = !xmind_core::gantt::rows(self.ed.doc.sheet()).is_empty();
        let mut open = true;
        let mut close = false;
        let mut go: Option<&'static str> = None;
        let mut filter = std::mem::take(&mut self.exp_filter);
        let mut sel = self.exp_sel;
        egui::Window::new("导出")
            .open(&mut open)
            .resizable(true)
            .collapsible(false)
            .default_width(480.0)
            .default_height(560.0)
            .show(ctx, |ui| {
                ui.set_min_width(430.0);
                ui.label(egui::RichText::new("选择").size(20.0).strong());
                ui.label(
                    egui::RichText::new("Choose export wizard.")
                        .size(12.0)
                        .color(ui.visuals().weak_text_color()),
                );
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("选择导出格式：");
                    let w = (ui.available_width() - 4.0).max(160.0);
                    ui.add_sized(
                        [w, 22.0],
                        egui::TextEdit::singleline(&mut filter).hint_text("输入过滤文本"),
                    );
                });
                ui.add_space(4.0);
                let kw = filter.trim().to_lowercase();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, true])
                    .max_height(380.0)
                    .show(ui, |ui| {
                        for (group, items) in EXPORT_GROUPS {
                            let hit_group = kw.is_empty()
                                || items.iter().any(|it| {
                                    it.1.to_lowercase().contains(&kw) || it.0.contains(&kw)
                                });
                            if !hit_group {
                                continue;
                            }
                            egui::CollapsingHeader::new(*group)
                                .default_open(true)
                                .show(ui, |ui| {
                                    for (ext, label, desc) in items.iter() {
                                        let hit = kw.is_empty()
                                            || label.to_lowercase().contains(&kw)
                                            || ext.contains(&kw);
                                        if !hit {
                                            continue;
                                        }
                                        ui.horizontal(|ui| {
                                            let (r, _) = ui.allocate_exact_size(
                                                egui::vec2(12.0, 12.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                r.shrink2(egui::vec2(1.0, 2.0)),
                                                2.0,
                                                exp_icon_color(ext),
                                            );
                                            let mut rt = egui::RichText::new(*label).size(13.0);
                                            if sel == Some(*ext) {
                                                rt = rt.strong();
                                            }
                                            if ui.selectable_label(sel == Some(*ext), rt).clicked() {
                                                sel = Some(*ext);
                                            }
                                            ui.label(
                                                egui::RichText::new(*desc)
                                                    .size(11.0)
                                                    .color(ui.visuals().weak_text_color()),
                                            );
                                        });
                                    }
                                });
                        }
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(6.0);
                        if ui
                            .add_enabled(sel.is_some(), egui::Button::new("导出"))
                            .clicked()
                        {
                            go = sel;
                        }
                        if ui.button("取消").clicked() {
                            close = true;
                        }
                    });
                });
            });
        self.exp_filter = filter;
        self.exp_sel = sel;
        if close || !open {
            self.show_export = false;
            return;
        }
        if let Some(ext) = go {
            self.show_export = false;
            if ext == "xml" {
                if has_sched {
                    self.act_gantt_export("xml");
                } else {
                    self.toast("这个画布没有排期数据，导不出 Project 甘特图");
                }
            } else {
                self.act_export(ext);
            }
        }
    }

    fn act_insert_image(&mut self) {
        let Some(id) = self.ed.primary().cloned() else {
            self.toast("请先选择主题");
            return;
        };
        let Some(p) = rfd::FileDialog::new()
            .add_filter("图片", &["png", "jpg", "jpeg"])
            .pick_file()
        else {
            return;
        };
        let Ok(raw) = std::fs::read(&p) else {
            self.toast("读取图片失败");
            return;
        };
        let Ok(img) = image::load_from_memory(&raw) else {
            self.toast("不支持的图片格式");
            return;
        };
        let (w, h) = (img.width() as f32, img.height() as f32);
        // normalize to png
        let mut png_bytes = Vec::new();
        {
            let rgba = img.to_rgba8();
            let mut enc = image::codecs::png::PngEncoder::new(&mut png_bytes);
            use image::ImageEncoder as _;
            let _ = enc.write_image(rgba.as_raw(), img.width(), img.height(), image::ExtendedColorType::Rgba8);
        }
        let asset = new_id();
        self.ed.commit();
        self.ed.doc.assets.insert(asset.clone(), Asset { kind: "png".into(), data: png_bytes });
        if let Some(t) = self.ed.doc.sheet_mut().find_mut(&id) {
            t.image = Some(ImageRef { asset, w, h });
        }
        self.ed.scene_ver += 1;
    }

    fn toast(&mut self, msg: impl Into<String>) {
        self.ed.toast = Some((msg.into(), 2.5));
    }

    // ---------- 附件 / 录音 / 剪贴画 ----------

    /// 插入附件：XMind 8 里附件就是「以文件名命名的子主题」，文件本体打进包里。
    fn act_attach_files(&mut self, audio_only: bool) {
        let Some(id) = self.ed.primary().cloned() else {
            self.toast("请先选择主题");
            return;
        };
        let dlg = rfd::FileDialog::new();
        let dlg = if audio_only {
            dlg.add_filter("音频", &["mp3", "wav", "m4a", "aac", "ogg", "flac"])
        } else {
            dlg
        };
        let Some(paths) = dlg.pick_files() else { return };
        let mut n = 0;
        for p in paths {
            if self.ed.add_attachment_file(&id, &p).is_some() {
                n += 1;
            }
        }
        if n > 0 {
            let word = if audio_only { "录音备注" } else { "附件" };
            self.toast(format!("已添加 {n} 个{word}"));
        }
    }

    /// 附件主题 -> (包内资源 id, 文件名)
    fn attachment_of(&self, tid: &str) -> Option<(String, String)> {
        let t = self.ed.doc.sheet().find(tid)?;
        let link = t.link.as_deref()?;
        let aid = xmind_core::model::Doc::attachment_asset(link)?.to_string();
        self.ed.doc.assets.contains_key(&aid).then(|| (aid, t.text.clone()))
    }

    /// 把包内附件写到临时文件并用系统默认程序打开
    fn act_open_attachment(&mut self, tid: &str) {
        let Some((aid, name)) = self.attachment_of(tid) else {
            self.toast("这个主题没有内嵌附件");
            return;
        };
        let Some(a) = self.ed.doc.assets.get(&aid) else { return };
        let dir = std::env::temp_dir().join("xmind-rs-attach");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(&name);
        if std::fs::write(&path, &a.data).is_err() {
            self.toast("写出附件失败");
            return;
        }
        #[cfg(windows)]
        {
            let _ = std::process::Command::new("cmd").args(["/C", "start", ""]).arg(&path).spawn();
        }
        #[cfg(not(windows))]
        {
            let _ = std::process::Command::new("xdg-open").arg(&path).spawn();
        }
    }

    /// 附件另存为
    fn act_save_attachment_as(&mut self, tid: &str) {
        let Some((aid, name)) = self.attachment_of(tid) else {
            self.toast("这个主题没有内嵌附件");
            return;
        };
        let Some(a) = self.ed.doc.assets.get(&aid) else { return };
        let Some(p) = rfd::FileDialog::new().set_file_name(&name).save_file() else { return };
        match std::fs::write(&p, &a.data) {
            Ok(_) => self.toast("附件已另存"),
            Err(e) => self.toast(format!("另存失败: {e}")),
        }
    }

    /// 插入剪贴画到选中主题
    fn act_insert_clipart(&mut self, idx: usize) {
        let Some(id) = self.ed.primary().cloned() else {
            self.toast("请先选择主题");
            return;
        };
        let c = &crate::clipart::CLIPART[idx];
        if self.ed.insert_image_bytes(&id, "png", c.bytes.to_vec()).is_some() {
            self.toast("剪贴画已插入");
        }
    }

    /// 剪贴画窗口：网格缩略图，双击插入到选中主题
    fn clipart_window(&mut self, ctx: &Context) {
        if !self.show_clipart {
            return;
        }
        let mut open = self.show_clipart;
        let mut insert: Option<usize> = None;
        egui::Window::new("剪贴画")
            .open(&mut open)
            .default_size([520.0, 460.0])
            .resizable(true)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(format!("XMind 8 图库 · {} 张（双击插入到选中主题）", crate::clipart::CLIPART.len()))
                        .size(12.0)
                        .weak(),
                );
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let cols = 4;
                    for row in 0..crate::clipart::CLIPART.len().div_ceil(cols) {
                        ui.horizontal(|ui| {
                            for c in 0..cols {
                                let i = row * cols + c;
                                if i >= crate::clipart::CLIPART.len() {
                                    break;
                                }
                                if self.clip_tex[i].is_none() {
                                    if let Ok(img) = image::load_from_memory(crate::clipart::CLIPART[i].bytes) {
                                        let rgba = img.to_rgba8();
                                        let (w, h) = rgba.dimensions();
                                        let ci = egui::ColorImage::from_rgba_unmultiplied(
                                            [w as usize, h as usize],
                                            rgba.as_raw(),
                                        );
                                        self.clip_tex[i] = Some(ui.ctx().load_texture(
                                            format!("clip{i}"),
                                            ci,
                                            egui::TextureOptions::LINEAR,
                                        ));
                                    }
                                }
                                if let Some(tex) = &self.clip_tex[i] {
                                    let r = ui.add(
                                        egui::Image::new(tex)
                                            .fit_to_exact_size(egui::vec2(88.0, 88.0))
                                            .sense(egui::Sense::click()),
                                    );
                                    if r.double_clicked() {
                                        insert = Some(i);
                                    }
                                    r.on_hover_text(crate::clipart::CLIPART[i].name);
                                }
                            }
                        });
                    }
                });
            });
        self.show_clipart = open;
        if let Some(i) = insert {
            self.act_insert_clipart(i);
        }
    }

    // ---------- frame ----------

    pub fn frame_update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        // 每帧强制应用界面样式：系统主题/eframe 默认会覆盖一次设置，这里兜底
        apply_theme(ctx, self.ui_dark, self.ui_follow_system);
        self.confirm_close(ctx);
        if let Some(n) = &mut self.selftest_frames {
            *n = n.saturating_sub(1);
            if *n == 0 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
        }
        self.global_keys(ctx);
        self.restore_nav_keys(ctx);
        self.clipboard_events(ctx);
        self.canvas_keys(ctx);
        self.dropped_files(ctx);
        self.autosave_tick();
        // 窗口在不同 DPI 显示器间移动时，重新挑标记图标档位
        self.ed.set_marker_tier(ctx.pixels_per_point());
        self.update_title(ctx);

        let zen = false; // zen handled below via editor-less flag; keep simple
        let _ = zen;

        // top toolbar
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.add_space(3.0);
            ui.horizontal_wrapped(|ui| {
                self.toolbar(ui, ctx);
            });
            ui.add_space(2.0);
        });

        // find bar
        if self.ed.find.is_some() {
            egui::TopBottomPanel::top("findbar").show(ctx, |ui| {
                self.find_bar(ui);
            });
        }

        // bottom sheets bar
        egui::TopBottomPanel::bottom("sheets").show(ctx, |ui| {
            self.sheets_bar(ui);
        });

        // outline
        if self.outline_visible {
            egui::SidePanel::left("outline")
                .resizable(true)
                .default_width(240.0)
                .show(ctx, |ui| {
                    ui.add_space(4.0);
                    ui.label(RichText::new(tr(self.lang, "outline")).size(13.0).strong());
                    ui.separator();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        let root = self.ed.doc.sheet().root.clone();
                        self.outline_row(ui, &root, 0);
                    });
                });
        }

        // properties
        if self.props_visible {
            egui::SidePanel::right("props")
                .resizable(true)
                .default_width(280.0)
                .show(ctx, |ui| {
                    ui.add_space(4.0);
                    ui.label(RichText::new(tr(self.lang, "props")).size(13.0).strong());
                    ui.separator();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        self.properties(ui);
                    });
                });
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                canvas::show(ui, &mut self.ed, self.lang);
            });

        self.dialogs(ctx);
        self.clipart_window(ctx);
        // 文件拖到画布上（非导图文件）直接变成附件
        self.dropped_attachments(ctx);
    }

    // ---------- toolbar ----------

    fn save_prefs(&self) {
        let prefs = Prefs {
            lang: self.lang,
            outline: self.outline_visible,
            recent: self.recent.clone(),
            ui_dark: self.ui_dark,
            ui_follow_system: self.ui_follow_system,
            assoc_prompted: self.assoc_prompted,
        };
        prefs.save();
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, _ctx: &Context) {
        // 工具条统一规格：字号 13、控件高 24、内边距与间距一致。
        // 之前菜单项（文件/主题风格）走默认 14 号字且没有固定高度，和旁边 24 高的按钮错位。
        ui.spacing_mut().interact_size.y = 24.0;
        ui.spacing_mut().button_padding = egui::vec2(6.0, 3.0);
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
        let b = |ui: &mut egui::Ui, label: &str| ui.add_sized([0.0, 24.0], egui::Button::new(RichText::new(label).size(13.0)));
        ui.menu_button(RichText::new(tr(self.lang, "file")).size(13.0), |ui| {
            self.file_menu(ui);
        });
        ui.separator();
        ui.menu_button(RichText::new("插入").size(13.0), |ui| {
            if ui.button("附件…").on_hover_text("附件就是主题的子主题，文件打进 xmind 包内").clicked() {
                self.act_attach_files(false);
                ui.close_menu();
            }
            if ui.button("录音备注…").on_hover_text("选择一个音频文件作为该主题的录音备注").clicked() {
                self.act_attach_files(true);
                ui.close_menu();
            }
            if ui.button("剪贴画").clicked() {
                self.show_clipart = true;
                ui.close_menu();
            }
            if ui.button("本地图片…").clicked() {
                self.act_insert_image();
                ui.close_menu();
            }
            ui.separator();
            let has = self.ed.primary().cloned();
            if ui.add_enabled(has.is_some(), egui::Button::new("打开附件")).clicked() {
                if let Some(id) = has.clone() {
                    self.act_open_attachment(&id);
                }
                ui.close_menu();
            }
            if ui.add_enabled(has.is_some(), egui::Button::new("附件另存为…")).clicked() {
                if let Some(id) = has.clone() {
                    self.act_save_attachment_as(&id);
                }
                ui.close_menu();
            }
        });
        ui.separator();
        if b(ui, tr(self.lang, "new")).clicked() {
            self.show_new = true;
        }
        if b(ui, tr(self.lang, "open")).clicked() {
            self.act_open();
        }
        if b(ui, tr(self.lang, "save")).clicked() {
            self.act_save();
        }
        ui.separator();
        if b(ui, "↩").on_hover_text(tr(self.lang, "undo")).clicked() && self.ed.undo.is_empty() == false {
            self.ed.undo();
        }
        if b(ui, "↪").on_hover_text(tr(self.lang, "redo")).clicked() && !self.ed.redo.is_empty() {
            self.ed.redo();
        }
        ui.separator();
        if b(ui, tr(self.lang, "find")).clicked() {
            self.ed.start_find();
        }
        ui.separator();
        if b(ui, "−").clicked() {
            let c = ui.ctx().screen_rect().center();
            self.ed.view.zoom_at((c.x, c.y), 1.0 / 1.2);
        }
        let z = format!("{:.0}%", self.ed.view.zoom * 100.0);
        // 固定宽度：缩放比例数字位数变化时工具条不跟着左右跳
        if ui.add_sized([56.0, 24.0], egui::Button::new(RichText::new(&z).size(13.0))).clicked() {
            self.ed.view.zoom = 1.0;
        }
        if b(ui, "+").clicked() {
            let c = ui.ctx().screen_rect().center();
            self.ed.view.zoom_at((c.x, c.y), 1.2);
        }
        if b(ui, "⤢").on_hover_text(tr(self.lang, "fit")).clicked() {
            if let Some(sc) = &self.ed.scene {
                let b = sc.bounds;
                let sz = ui.ctx().screen_rect().size();
                let z_fit = ((sz.x - 200.0) / b.w.max(1.0)).min((sz.y - 160.0) / b.h.max(1.0));
                if z_fit >= 0.08 {
                    let z = z_fit.clamp(0.15, 1.6);
                    self.ed.view.zoom = z;
                    self.ed.view.center_on((sz.x, sz.y), b, None);
                } else {
                    // 超大图：改为定位到根节点，按可读比例显示
                    let root_id = self.ed.doc.sheet().root.id.clone();
                    let target = sc.rect_of(&root_id).unwrap_or(b);
                    self.ed.view.center_on((sz.x, sz.y), target, Some(0.6));
                }
            }
        }
        ui.separator();
        ui.menu_button(RichText::new(tr(self.lang, "theme")).size(13.0), |ui| {
            ui.label("界面样式");
            let row = |ui: &mut egui::Ui, on: bool, text: &str| -> bool {
                ui.horizontal(|ui| {
                    let mut r = ui.selectable_label(on, RichText::new(text).size(13.0)).clicked();
                    if on {
                        ui.label(RichText::new("●").size(11.0).weak());
                    }
                    r
                })
                .inner
            };
            if row(ui, self.ui_follow_system, "跟随系统") {
                self.ui_follow_system = true;
                apply_theme(ui.ctx(), self.ui_dark, true);
                self.save_prefs();
                ui.close_menu();
            }
            if row(ui, !self.ui_follow_system && self.ui_dark, "深色") {
                self.ui_follow_system = false;
                self.ui_dark = true;
                apply_theme(ui.ctx(), true, false);
                self.save_prefs();
                ui.close_menu();
            }
            if row(ui, !self.ui_follow_system && !self.ui_dark, "浅色") {
                self.ui_follow_system = false;
                self.ui_dark = false;
                apply_theme(ui.ctx(), false, false);
                self.save_prefs();
                ui.close_menu();
            }
            ui.separator();
            ui.label("画布主题");
            for th in THEMES {
                ui.horizontal(|ui| {
                    if ui.button(RichText::new(th.name).size(13.0)).clicked() {
                        self.ed.commit();
                        let cur = self.ed.doc.current;
                        self.ed.doc.sheets[cur].theme = Some(th.id.to_string());
                        self.ed.scene_ver += 1;
                        ui.close_menu();
                    }
                    // 调色板色块：固定 10×10 精确尺寸 + 自己画，避免按钮内边距把方块顶歪
                    for c in th.palette.iter().take(5) {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                        let painter = ui.painter();
                        painter.rect_filled(r, 2.0, Color32::from_rgb(c.0, c.1, c.2));
                        painter.rect_stroke(
                            r,
                            2.0,
                            egui::Stroke::new(1.0, ui.visuals().weak_text_color()),
                        );
                    }
                });
            }
        });
        ui.separator();
        ui.menu_button(RichText::new("视图").size(13.0), |ui| {
            if ui.button("全部展开").clicked() {
                self.ed.set_expand_all(true);
                ui.close_menu();
            }
            if ui.button("全部收起").clicked() {
                self.ed.set_expand_all(false);
                ui.close_menu();
            }
            ui.separator();
            for lv in 1..=5usize {
                if ui.button(format!("折叠到第 {lv} 层")).clicked() {
                    self.ed.set_expand_level(lv);
                    ui.close_menu();
                }
            }
            ui.separator();
            // 自动编号是显示态：只在画布上加 1 / 1.1 / 1.1.1 前缀，不改主题原文
            if ui.checkbox(&mut self.ed.numbering, "自动编号（1、1.1、1.1.1…）").changed() {
                self.ed.scene_ver += 1;
            }
            ui.separator();
            // 早先拖拽会把临时位移写进主题，遗留的偏移会让节点挤在一起
            if ui.button("重置手动位置（清除偏移）").clicked() {
                self.ed.reset_offsets();
                self.toast("已按标准布局重新排布");
                ui.close_menu();
            }
        });
        ui.separator();
        let filtering = self.ed.filter.is_some();
        if b(ui, if filtering { "筛选◉" } else { "筛选" })
            .on_hover_text("按关键字 / 标签 / 标记只显示匹配的分支")
            .clicked()
        {
            self.show_filter = true;
        }
        ui.separator();
        let ol = if self.outline_visible { "☰◉" } else { "☰" };
        if b(ui, ol).on_hover_text(tr(self.lang, "outline")).clicked() {
            self.outline_visible = !self.outline_visible;
        }
        let pp = if self.props_visible { "▶◉" } else { "▶" };
        if b(ui, pp).on_hover_text(tr(self.lang, "props")).clicked() {
            self.props_visible = !self.props_visible;
        }
        ui.separator();
        if b(ui, "甘特图").on_hover_text("按 XMind 8 排期显示甘特图").clicked() {
            self.show_gantt = true;
        }
        if b(ui, tr(self.lang, "present")).clicked() {
            self.ed.start_presentation();
        }
        if b(ui, tr(self.lang, "help")).clicked() {
            self.show_help = true;
        }
        if b(ui, "ⓘ").on_hover_text(tr(self.lang, "about")).clicked() {
            self.show_about = true;
        }
    }

    fn file_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button(tr(self.lang, "new")).clicked() {
            self.show_new = true;
            ui.close_menu();
        }
        if ui.button(tr(self.lang, "open")).clicked() {
            self.act_open();
            ui.close_menu();
        }
        if ui.button(tr(self.lang, "save")).clicked() {
            self.act_save();
            ui.close_menu();
        }
        if ui.button(tr(self.lang, "save_as")).clicked() {
            self.act_save_as();
            ui.close_menu();
        }
        ui.separator();
        ui.menu_button(tr(self.lang, "import"), |ui| {
            if ui.button("Markdown / OPML / FreeMind / TXT / XMind…").clicked() {
                self.act_open();
                ui.close_menu();
            }
        });
        ui.menu_button(tr(self.lang, "export"), |ui| {
            if ui.button("导出向导…").clicked() {
                self.show_export = true;
                ui.close_menu();
            }
            ui.separator();
            for (ext, name) in [
                ("png", "PNG 图片"),
                ("svg", "SVG 矢量图"),
                ("pdf", "PDF 文档"),
                ("md", "Markdown"),
                ("txt", "纯文本大纲"),
                ("opml", "OPML"),
                ("mm", "FreeMind"),
                ("html", "HTML 网页"),
                ("docx", "Word 文档"),
                ("xlsx", "Excel 表格"),
            ] {
                if ui.button(name).clicked() {
                    self.act_export(ext);
                    ui.close_menu();
                }
            }
        });
        ui.separator();
        // 关联设置：随时可点一下把 .xmind 交给本程序打开
        let is_default = self.assoc_is_default;
        let label = if is_default { "已设为 .xmind 默认打开程序" } else { "设为 .xmind 默认打开程序" };
        if ui.add_enabled(!is_default, egui::Button::new(label)).clicked() {
            self.act_set_xmind_default();
            ui.close_menu();
        }
        ui.separator();
        // 始终显示「最近文件」，空时给出提示，否则用户会以为这个功能不存在
        ui.menu_button(tr(self.lang, "recent"), |ui| {
            ui.set_min_width(260.0);
            if self.recent.is_empty() {
                ui.add_enabled(false, egui::Button::new("还没有打开过文件"));
                return;
            }
            for p in self.recent.clone() {
                let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| p.display().to_string());
                let resp = ui.add(egui::Button::new(name).wrap_mode(egui::TextWrapMode::Truncate));
                if resp.on_hover_text(p.display().to_string()).clicked() {
                    if self.ed.load(p.clone()).is_ok() {
                        self.push_recent(p);
                    } else {
                        self.toast("打开失败");
                    }
                    ui.close_menu();
                }
            }
            ui.separator();
            if ui.button("清除记录").clicked() {
                self.recent.clear();
                self.save_prefs();
                ui.close_menu();
            }
        });
        ui.separator();
        if ui.button(format!("{} ({} / English)", tr(self.lang, "lang"), "中文")).clicked() {
            self.lang = if self.lang == Lang::Zh { Lang::En } else { Lang::Zh };
            ui.close_menu();
        }
        if ui.button(tr(self.lang, "about")).clicked() {
            self.show_about = true;
            ui.close_menu();
        }
        if ui.button(tr(self.lang, "quit")).clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    // ---------- find bar ----------

    fn find_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("🔍");
            let mut q = self.ed.find.as_ref().unwrap().query.clone();
            let resp = ui.add(
                egui::TextEdit::singleline(&mut q)
                    .hint_text(tr(self.lang, "find_placeholder"))
                    .desired_width(180.0),
            );
            if resp.changed() {
                self.ed.find.as_mut().unwrap().query = q;
                self.ed.recompute_find();
            }
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.ed.find_jump(true);
            }
            let n = self.ed.find.as_ref().unwrap().matches.len();
            ui.label(format!("{}/{} {}", self.ed.find.as_ref().unwrap().idx + 1.min(n), n, tr(self.lang, "matches")));
            if ui.button("↑").clicked() {
                self.ed.find_jump(false);
            }
            if ui.button("↓").clicked() {
                self.ed.find_jump(true);
            }
            let mut rep = self.ed.find.as_ref().unwrap().replace.clone();
            let r2 = ui.add(egui::TextEdit::singleline(&mut rep).hint_text(tr(self.lang, "replace")).desired_width(140.0));
            if r2.changed() {
                self.ed.find.as_mut().unwrap().replace = rep;
            }
            if ui.button(tr(self.lang, "replace")).clicked() {
                self.ed.replace_current();
            }
            if ui.button(tr(self.lang, "replace_all")).clicked() {
                self.ed.replace_all();
            }
            if ui.button("✕").clicked() {
                self.ed.find = None;
            }
        });
    }

    // ---------- sheets bar ----------

    fn sheets_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let cur = self.ed.doc.current;
            let titles: Vec<String> = self.ed.doc.sheets.iter().map(|s| s.title.clone()).collect();
            for (i, t) in titles.iter().enumerate() {
                let is_cur = i == cur;
                let label = RichText::new(format!(" {} ", t)).size(13.0).color(if is_cur {
                    Color32::WHITE
                } else {
                    Color32::from_gray(90)
                });
                let btn = ui.add_sized([0.0, 20.0], egui::Button::new(label).fill(if is_cur {
                    Color32::from_rgb(29, 122, 243)
                } else {
                    Color32::from_gray(225)
                }));
                if btn.clicked() {
                    self.ed.doc.current = i;
                    self.ed.scene_ver += 1;
                    self.ed.sel.clear();
                    self.ed.pending_fit = true;
                }
                if btn.double_clicked() {
                    self.rename_sheet = Some((i, t.clone()));
                }
            }
            if ui.add_sized([22.0, 20.0], egui::Button::new(RichText::new("＋").size(13.0))).on_hover_text(tr(self.lang, "add_sheet")).clicked() {
                self.ed.commit();
                self.ed.doc.add_sheet();
                self.ed.scene_ver += 1;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let count = self.ed.doc.sheet().topic_count();
                ui.label(
                    RichText::new(format!("{} {} · {}", count, tr(self.lang, "topic_count"), if self.ed.dirty {
                        tr(self.lang, "modified")
                    } else {
                        tr(self.lang, "saved")
                    }))
                    .size(12.0)
                    .color(ui.visuals().weak_text_color()),
                );
                if self.ed.doc.sheets.len() > 1 {
                    if ui.add_sized([22.0, 20.0], egui::Button::new(RichText::new("✕").size(13.0))).on_hover_text(tr(self.lang, "del_sheet")).clicked() {
                        self.ed.commit();
                        let i = self.ed.doc.current;
                        self.ed.doc.sheets.remove(i);
                        self.ed.doc.current = self.ed.doc.current.min(self.ed.doc.sheets.len() - 1);
                        self.ed.scene_ver += 1;
                        self.ed.sel.clear();
                        self.ed.sel_rel = None;
                        self.ed.sel_boundary = None;
                        self.ed.pending_fit = true;
                    }
                    if ui.add_sized([22.0, 20.0], egui::Button::new(RichText::new("⧉").size(13.0))).on_hover_text(tr(self.lang, "dup_sheet")).clicked() {
                        self.ed.commit();
                        let dup = self.ed.doc.sheet().clone();
                        let title = format!("{} 副本", dup.title);
                        self.ed.doc.sheets.push(Sheet { id: new_id(), title, root: dup.root, relationships: dup.relationships, theme: dup.theme });
                        self.ed.scene_ver += 1;
                    }
                }
            });
        });
    }

    // ---------- outline ----------

    fn outline_row(&mut self, ui: &mut egui::Ui, t: &Topic, depth: usize) {
        let is_sel = self.ed.primary().map(|p| *p == t.id).unwrap_or(false);
        let has_children = !t.children.is_empty();
        ui.horizontal(|ui| {
            ui.add_space(6.0 + depth as f32 * 16.0);
            let chev = if !has_children {
                "·"
            } else if t.expanded {
                "▾"
            } else {
                "▸"
            };
            // 展开箭头固定 14x14 居中绘制：原先用 small_button，按钮自带内边距，
            // 与右侧 13 号正文的基线和行高对不齐，整行看起来是抖的。
            let (r_chev, resp_chev) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::click());
            ui.painter().text(
                r_chev.center(),
                egui::Align2::CENTER_CENTER,
                chev,
                egui::FontId::proportional(12.0),
                ui.visuals().weak_text_color(),
            );
            if resp_chev.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && has_children {
                let id = t.id.clone();
                self.ed.toggle_expand(&id);
            }
            let color = if is_sel { Color32::from_rgb(29, 122, 243) } else { ui.visuals().text_color() };
            let max_w = ui.available_width() - 34.0;
            let text = t.text.clone();
            let galley = ui.ctx().fonts(|f| f.layout(text, egui::FontId::proportional(13.0), color, max_w));
            let size = egui::vec2(galley.size().x.max(8.0), galley.size().y.max(14.0));
            let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
            let p = ui.painter().clone();
            p.galley(rect.min, galley, Color32::PLACEHOLDER);
            if resp.clicked() {
                let id = t.id.clone();
                self.ed.select_topic(&id, false);
                // 大纲点选后把画布滚到该节点（对齐 XMind 8 行为，保持当前缩放）
                let target = self.ed.scene.as_ref().and_then(|sc| sc.rect_of(&id));
                if let Some(r) = target {
                    let sz = ui.ctx().screen_rect().size();
                    self.ed.view.center_on((sz.x, sz.y), r, None);
                }
            }
            if resp.double_clicked() {
                let id = t.id.clone();
                self.ed.start_editing(&id);
            }
        });
        if t.expanded {
            for c in &t.children {
                self.outline_row(ui, c, depth + 1);
            }
            for c in &t.detached {
                self.outline_row(ui, c, depth + 1);
            }
            for s in &t.summaries {
                self.outline_row(ui, &s.topic, depth + 1);
            }
        }
    }

    // ---------- properties ----------

    fn properties(&mut self, ui: &mut egui::Ui) {
        if let Some((pid, bid)) = self.ed.sel_boundary.clone() {
            ui.label(RichText::new(tr(self.lang, "boundary")).size(14.0).strong());
            ui.add_space(4.0);
            ui.label(tr(self.lang, "color"));
            ui.horizontal(|ui| {
                for c in swatches() {
                    if ui.add(egui::Button::new("  ").fill(Color32::from_rgb(c.0, c.1, c.2))).clicked() {
                        let (pid2, bid2) = (pid.clone(), bid.clone());
                        self.ed.update_boundary(&pid2, &bid2, move |b| b.color = Some(c));
                    }
                }
            });
            ui.add_space(6.0);
            ui.label(tr(self.lang, "text"));
            let cur = self
                .ed
                .doc
                .sheet()
                .find(&pid)
                .and_then(|p| p.boundaries.iter().find(|b| b.id == bid))
                .and_then(|b| b.label.clone())
                .unwrap_or_default();
            let mut buf = self.bnd_buf.clone().map(|(id, b)| if id == bid { b } else { cur.clone() }).unwrap_or(cur);
            let r = ui.add(egui::TextEdit::singleline(&mut buf).desired_width(f32::INFINITY));
            self.bnd_buf = Some((bid.clone(), buf.clone()));
            if r.lost_focus() {
                let (pid2, bid2) = (pid.clone(), bid.clone());
                self.ed.update_boundary(&pid2, &bid2, move |b| b.label = if buf.trim().is_empty() { None } else { Some(buf.clone()) });
                self.bnd_buf = None;
            }
            ui.add_space(8.0);
            if ui.button(tr(self.lang, "delete")).clicked() {
                self.ed.delete_selected();
            }
            return;
        }
        if let Some(rid) = self.ed.sel_rel.clone() {
            ui.label(RichText::new(tr(self.lang, "relationship")).size(14.0).strong());
            let rel = self.ed.doc.sheet().relationships.iter().find(|r| r.id == rid).cloned();
            let Some(rel) = rel else { return };
            ui.add_space(4.0);
            ui.label(tr(self.lang, "text"));
            let mut buf = self.rel_buf.clone().map(|(id, b)| if id == rid { b } else { rel.label.clone().unwrap_or_default() }).unwrap_or_default();
            let r = ui.add(egui::TextEdit::singleline(&mut buf).desired_width(f32::INFINITY));
            self.rel_buf = Some((rid.clone(), buf.clone()));
            if r.lost_focus() {
                let rid2 = rid.clone();
                let b2 = buf.clone();
                self.ed.update_relationship(&rid2, move |x| x.label = if b2.trim().is_empty() { None } else { Some(b2.clone()) });
                self.rel_buf = None;
            }
            ui.add_space(4.0);
            let mut dashed = rel.dashed;
            if ui.checkbox(&mut dashed, "虚线").changed() {
                let rid2 = rid.clone();
                self.ed.update_relationship(&rid2, move |x| x.dashed = dashed);
            }
            ui.horizontal(|ui| {
                if ui.selectable_label(rel.arrows == Arrows::None, "无箭头").clicked() {
                    let rid2 = rid.clone();
                    self.ed.update_relationship(&rid2, |x| x.arrows = Arrows::None);
                }
                if ui.selectable_label(rel.arrows == Arrows::End, "→").clicked() {
                    let rid2 = rid.clone();
                    self.ed.update_relationship(&rid2, |x| x.arrows = Arrows::End);
                }
                if ui.selectable_label(rel.arrows == Arrows::Both, "↔").clicked() {
                    let rid2 = rid.clone();
                    self.ed.update_relationship(&rid2, |x| x.arrows = Arrows::Both);
                }
            });
            ui.label(tr(self.lang, "color"));
            ui.horizontal(|ui| {
                for c in swatches() {
                    if ui.add(egui::Button::new("  ").fill(Color32::from_rgb(c.0, c.1, c.2))).clicked() {
                        let rid2 = rid.clone();
                        self.ed.update_relationship(&rid2, move |x| x.color = Some(c));
                    }
                }
            });
            ui.add_space(8.0);
            if ui.button(tr(self.lang, "delete")).clicked() {
                self.ed.delete_selected();
            }
            return;
        }
        let Some(id) = self.ed.primary().cloned() else {
            ui.label(
                RichText::new("选择一个主题查看属性\n\n提示：Tab 新建子主题 · Enter 新建同级 · 双击编辑 · 右键更多操作")
                    .size(12.5)
                    .color(ui.visuals().weak_text_color()),
            );
            return;
        };
        let Some(topic) = self.ed.doc.sheet().find(&id).cloned() else { return };
        let is_root = self.ed.doc.sheet().root.id == id;

        // marker quick rows —— 图标形式，按 XMind 8 分组
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr(self.lang, "marker")).size(13.0).strong());
            if topic.markers.is_empty() {
                ui.label(RichText::new("未设置").size(12.0).color(ui.visuals().weak_text_color()));
            } else {
                for m in topic.markers.clone() {
                    let mid = m.to_xmind_id();
                    let h = self.ed.tex_cache.get(&format!("mk:{mid}")).cloned();
                    let r = crate::editor::marker_button(ui, h.as_ref(), &mid, true);
                    if r.clicked() {
                        self.ed.remove_marker(&id, &mid);
                    }
                    r.on_hover_text(format!("{mid} · 点击移除"));
                }
                if ui.small_button(tr(self.lang, "remove_marker")).clicked() {
                    self.ed.clear_markers(&id);
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (name, ms) in crate::editor::marker_groups() {
                ui.menu_button(RichText::new(name).size(12.0), |ui| {
                    ui.set_max_width(220.0);
                    ui.horizontal_wrapped(|ui| {
                        for m in &ms {
                            let mid = m.to_xmind_id();
                            let on = topic.markers.iter().any(|x| x.to_xmind_id() == mid);
                            let h = self.ed.tex_cache.get(&format!("mk:{mid}")).cloned();
                            let r = crate::editor::marker_button(ui, h.as_ref(), &mid, on);
                            if r.clicked() {
                                self.ed.toggle_marker(&id, m.clone());
                            }
                        }
                    });
                });
            }
        });
        ui.add_space(6.0);

        // text style
        ui.label(RichText::new(tr(self.lang, "style")).size(13.0).strong());
        ui.horizontal(|ui| {
            ui.label(tr(self.lang, "font_size"));
            let size = topic.style.as_ref().and_then(|s| s.font_size).unwrap_or(14.0);
            if ui.button("−").clicked() {
                let s2 = (size - 1.0).max(10.0);
                self.ed.with_style(&id, move |st| st.font_size = Some(s2));
            }
            ui.label(format!("{size:.0}"));
            if ui.button("＋").clicked() {
                let s2 = (size + 1.0).min(40.0);
                self.ed.with_style(&id, move |st| st.font_size = Some(s2));
            }
            let bold = topic.style.as_ref().and_then(|s| s.bold).unwrap_or(false);
            if ui.selectable_label(bold, "B").clicked() {
                self.ed.with_style(&id, move |st| st.bold = Some(!bold));
            }
        });
        ui.label(tr(self.lang, "fill"));
        ui.horizontal_wrapped(|ui| {
            if ui.small_button(tr(self.lang, "auto")).clicked() {
                self.ed.with_style(&id, |st| st.fill = None);
            }
            for c in swatches() {
                if ui.add(egui::Button::new("  ").fill(Color32::from_rgb(c.0, c.1, c.2))).clicked() {
                    self.ed.with_style(&id, move |st| st.fill = Some(c));
                }
            }
        });
        ui.label(tr(self.lang, "text"));
        ui.horizontal_wrapped(|ui| {
            if ui.small_button(tr(self.lang, "auto")).clicked() {
                self.ed.with_style(&id, |st| st.text = None);
            }
            for c in swatches() {
                if ui.add(egui::Button::new(RichText::new("A").color(Color32::from_rgb(c.0, c.1, c.2)))).clicked() {
                    self.ed.with_style(&id, move |st| st.text = Some(c));
                }
            }
        });
        ui.label(tr(self.lang, "shape"));
        ui.horizontal_wrapped(|ui| {
            for sh in [Shape::Round, Shape::Rect, Shape::Underline, Shape::Capsule, Shape::Ellipse, Shape::Diamond] {
                if ui.small_button(sh.name_zh()).clicked() {
                    self.ed.with_style(&id, move |st| st.shape = Some(sh));
                }
            }
        });
        ui.add_space(6.0);

        // structure (for children)
        ui.label(RichText::new(tr(self.lang, "structure")).size(13.0).strong());
        ui.horizontal_wrapped(|ui| {
            for st in [Structure::LogicRight, Structure::LogicLeft, Structure::Map, Structure::OrgDown, Structure::OrgUp, Structure::Tree, Structure::Timeline, Structure::Fishbone, Structure::Matrix] {
                if ui.small_button(st.name_zh()).clicked() {
                    self.ed.set_structure(&id, Some(st));
                }
            }
        });
        ui.add_space(6.0);

        // labels
        ui.label(RichText::new(tr(self.lang, "label")).size(13.0).strong());
        ui.horizontal(|ui| {
            let mut inp = self.label_input.clone();
            let r = ui.add(egui::TextEdit::singleline(&mut inp).desired_width(140.0).hint_text("新标签…"));
            self.label_input = inp;
            let add = ui.input(|i| i.key_pressed(egui::Key::Enter)) && (r.has_focus() || r.lost_focus());
            let blur_add = r.lost_focus();
            if ui.small_button("＋").clicked() || add || blur_add {
                let l = self.label_input.trim().to_string();
                if !l.is_empty() {
                    self.ed.add_label(&id, l);
                    self.label_input.clear();
                }
            }
        });
        for (i, l) in topic.labels.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(format!("🏷 {l}"));
                if ui.small_button("✕").clicked() {
                    self.ed.remove_label(&id, i);
                }
            });
        }
        ui.add_space(6.0);

        // note
        ui.label(RichText::new(tr(self.lang, "note")).size(13.0).strong());
        let cur_note = topic.note.clone().unwrap_or_default();
        let mut buf = self
            .note_buf
            .clone()
            .map(|(nid, b)| if nid == id { b } else { cur_note.clone() })
            .unwrap_or(cur_note);
        let r = ui.add(
            egui::TextEdit::multiline(&mut buf)
                .desired_rows(4)
                .desired_width(f32::INFINITY),
        );
        self.note_buf = Some((id.clone(), buf.clone()));
        if r.lost_focus() || ui.button("保存备注").clicked() {
            self.ed.set_note(&id, buf.clone());
            self.note_buf = None;
        }

        // attachment —— XMind 8 里附件就是带 xlink:href 的子主题
        if let Some((_aid, name)) = self.attachment_of(&id) {
            ui.add_space(4.0);
            ui.label(RichText::new("附件").size(13.0).strong());
            ui.label(RichText::new(&name).size(12.5).color(ui.visuals().weak_text_color()));
            ui.horizontal(|ui| {
                if ui.button("打开").clicked() {
                    self.act_open_attachment(&id);
                }
                if ui.button("另存为…").clicked() {
                    self.act_save_attachment_as(&id);
                }
                if ui.button("移除").clicked() {
                    self.ed.commit();
                    self.ed.doc.sheet_mut().delete_topic(&id);
                    self.ed.sel.clear();
                    self.ed.scene_ver += 1;
                }
            });
        }

        // link
        ui.add_space(4.0);
        let is_attachment = topic
            .link
            .as_deref()
            .map(|l| xmind_core::model::Doc::attachment_asset(l).is_some())
            .unwrap_or(false);
        if !is_attachment {
            ui.label(RichText::new(tr(self.lang, "link")).size(13.0).strong());
            let cur_link = topic.link.clone().unwrap_or_default();
            let mut lbuf = self
                .link_buf
                .clone()
                .map(|(lid, b)| if lid == id { b } else { cur_link.clone() })
                .unwrap_or_else(|| cur_link.clone());
            let r = ui.add(egui::TextEdit::singleline(&mut lbuf).desired_width(f32::INFINITY).hint_text("https://…"));
            self.link_buf = Some((id.clone(), lbuf.clone()));
            if r.lost_focus() {
                let l = lbuf.trim().to_string();
                self.ed.set_link(&id, if l.is_empty() { None } else { Some(l) });
                self.link_buf = None;
            }
            if !cur_link.is_empty() {
                if ui.small_button("打开链接").clicked() {
                    ui.ctx().output_mut(|o| o.open_url = Some(egui::OpenUrl::new_tab(cur_link.clone())));
                }
            }
        }

        // image
        ui.add_space(6.0);
        ui.label(RichText::new(tr(self.lang, "image")).size(13.0).strong());
        ui.horizontal(|ui| {
            if ui.button("插入图片…").clicked() {
                self.act_insert_image();
            }
            if topic.image.is_some() && ui.button("移除").clicked() {
                self.ed.commit();
                if let Some(t) = self.ed.doc.sheet_mut().find_mut(&id) {
                    t.image = None;
                }
                self.ed.scene_ver += 1;
            }
        });

        // task info —— XMind 8 甘特排期（开始日期 / 工期 / 前置任务）
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("任务信息").size(13.0).strong());
            ui.label(RichText::new("甘特视图数据").size(11.0).weak());
        });
        match topic.task.clone() {
            None => {
                ui.horizontal(|ui| {
                    if ui.button("＋ 添加排期").clicked() {
                        self.ed.set_task(
                            &id,
                            Some(TaskInfo {
                                start: today_str(),
                                duration: "1d".into(),
                                predecessors: Vec::new(),
                            }),
                        );
                    }
                    ui.label(RichText::new("未排期的主题不会出现在甘特视图").size(11.5).weak());
                });
            }
            Some(ti) => {
                let (mut sbuf, dbuf) = match &self.task_buf {
                    Some((tid, s, d)) if tid == &id => (s.clone(), d.clone()),
                    _ => (ti.start.clone(), parse_dur(&ti.duration).max(1).to_string()),
                };
                let mut d_edit = dbuf.clone();
                let mut ti_new = ti.clone();
                let mut touched = false;

                ui.horizontal(|ui| {
                    ui.label("开始");
                    if ui.small_button("‹").on_hover_text("前一天").clicked() {
                        if let Some(ns) = self.ed.shift_task_day(&id, -1) {
                            sbuf = ns;
                        }
                    }
                    let mut s_edit = sbuf.clone();
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut s_edit)
                            .desired_width(100.0)
                            .hint_text("2026-12-01"),
                    );
                    if r.lost_focus() {
                        let s = s_edit.trim().to_string();
                        if s != ti.start {
                            if parse_day(&s).is_some() {
                                ti_new.start = s.clone();
                                sbuf = s;
                                touched = true;
                            } else {
                                sbuf = ti.start.clone();
                            }
                        } else {
                            sbuf = s;
                        }
                    }
                    if ui.small_button("›").on_hover_text("后一天").clicked() {
                        if let Some(ns) = self.ed.shift_task_day(&id, 1) {
                            sbuf = ns;
                        }
                    }
                    ui.add_space(8.0);
                    ui.label("工期");
                    let rd = ui.add(
                        egui::TextEdit::singleline(&mut d_edit)
                            .desired_width(38.0)
                            .hint_text("5"),
                    );
                    ui.label("天");
                    if rd.lost_focus() {
                        match d_edit.trim().parse::<i64>() {
                            Ok(n) => {
                                let n = n.clamp(1, 9999);
                                d_edit = n.to_string();
                                if n != parse_dur(&ti.duration).max(1) {
                                    ti_new.duration = format!("{n}d");
                                    touched = true;
                                }
                            }
                            Err(_) => d_edit = parse_dur(&ti.duration).max(1).to_string(),
                        }
                    }
                });
                if let Some(day) = parse_day(&ti_new.start) {
                    let n = parse_dur(&ti_new.duration).max(1);
                    let end = fmt_day(day + n);
                    ui.label(
                        RichText::new(format!("{} → {}（{n} 天）", ti_new.start, end))
                            .size(11.5)
                            .weak(),
                    );
                }

                for i in 0..ti.predecessors.len() {
                    ui.horizontal(|ui| {
                        let p = ti_new.predecessors[i].clone();
                        let title = self
                            .ed
                            .doc
                            .sheet()
                            .find(&p.task_id)
                            .map(|t| t.text.clone())
                            .unwrap_or_else(|| p.task_id.clone());
                        ui.label(RichText::new(format!("↳ {}", truncate(&title, 16))).size(12.0));
                        let mut kind = if p.kind.is_empty() { "FS".to_string() } else { p.kind.clone() };
                        if ui.small_button(kind.clone()).on_hover_text("点击切换 FS/SS/FF/SF").clicked() {
                            kind = match kind.as_str() {
                                "FS" => "SS",
                                "SS" => "FF",
                                "FF" => "SF",
                                _ => "FS",
                            }
                            .to_string();
                            ti_new.predecessors[i].kind = kind.clone();
                            touched = true;
                        }
                        if ui.small_button("✕").on_hover_text("移除这个前置任务").clicked() {
                            ti_new.predecessors.remove(i);
                            touched = true;
                        }
                    });
                }
                let mut cands = Vec::new();
                topics_with_task(&self.ed.doc.sheet().root, &mut cands, 0);
                ui.menu_button(RichText::new("＋ 前置任务").size(12.0), |ui| {
                    ui.set_max_width(280.0);
                    let mut any = false;
                    for (cid, ctext, cdepth) in cands.iter() {
                        if cid == &id || ti.predecessors.iter().any(|p| &p.task_id == cid) {
                            continue;
                        }
                        any = true;
                        let pad = "    ".repeat(*cdepth);
                        if ui.button(format!("{pad}{}", truncate(ctext, 24))).clicked() {
                            ti_new.predecessors.push(Predecessor {
                                task_id: cid.clone(),
                                kind: "FS".into(),
                            });
                            touched = true;
                            ui.close_menu();
                        }
                    }
                    if !any {
                        ui.label(
                            RichText::new("没有其他已排期的主题").size(11.5).weak(),
                        );
                    }
                });
                if ui.small_button("清除排期").on_hover_text("删除该主题的开始/工期/前置任务").clicked() {
                    self.ed.set_task(&id, None);
                }

                self.task_buf = Some((id.clone(), sbuf.clone(), d_edit.clone()));
                if touched {
                    self.ed.set_task(&id, Some(ti_new));
                }
            }
        }

        // actions
        ui.add_space(8.0);
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr(self.lang, "drill")).clicked() {
                self.ed.drill.push(id.clone());
                self.ed.scene_ver += 1;
                self.ed.view = crate::editor::View::new();
            }
            if !self.ed.drill.is_empty() && ui.button(tr(self.lang, "drill_exit")).clicked() {
                self.ed.drill.pop();
                self.ed.scene_ver += 1;
                self.ed.pending_fit = true;
            }
            if !is_root && ui.button(tr(self.lang, "delete")).clicked() {
                self.ed.delete_selected();
            }
        });
    }

    // ---------- dialogs ----------

    fn dialogs(&mut self, ctx: &Context) {
        if self.show_new {
            let mut open = true;
            egui::Window::new(tr(self.lang, "new"))
                .open(&mut open)
                .resizable(false)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                        egui::Grid::new("tpl").num_columns(3).spacing([10.0, 10.0]).show(ui, |ui| {
                            for t in xmind_core::templates::TEMPLATES {
                                let picked = ui.add_sized(
                                    [140.0, 64.0],
                                    egui::Button::new(
                                        egui::RichText::new(format!("{}\n{}", t.name, t.desc)).small().weak(),
                                    ),
                                );
                                if picked.clicked() {
                                    let id = t.id;
                                    self.act_new_template(id);
                                }
                            }
                        });
                    });
                });
            self.show_new = open;
        }
        if self.show_gantt {
            let mut open = true;
            let mut day_px = self.gantt_day_px;
            let mut act = None;
            egui::Window::new("甘特图")
                .open(&mut open)
                .default_size([980.0, 640.0])
                .show(ctx, |ui| act = gantt_ui(&mut self.ed, &mut day_px, ui));
            self.gantt_day_px = day_px;
            self.show_gantt = open;
            if let Some(GanttAct::Export { ext }) = act {
                self.act_gantt_export(ext);
            }
        }
        if self.show_filter {
            let mut open = true;
            // 闭包里不能同时借用 open，动作先记下来，关窗后再执行
            let mut act: Option<bool> = None;
            egui::Window::new("筛选").open(&mut open).resizable(false).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("按");
                    egui::ComboBox::from_id_salt("filter-kind")
                        .width(84.0)
                        .selected_text(match self.filter_kind {
                            crate::editor::FilterKind::Keyword => "关键字",
                            crate::editor::FilterKind::Label => "标签",
                            crate::editor::FilterKind::Marker => "标记",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.filter_kind, crate::editor::FilterKind::Keyword, "关键字");
                            ui.selectable_value(&mut self.filter_kind, crate::editor::FilterKind::Label, "标签");
                            ui.selectable_value(&mut self.filter_kind, crate::editor::FilterKind::Marker, "标记");
                        });
                    ui.label("筛选");
                });
                match self.filter_kind {
                    crate::editor::FilterKind::Keyword => {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.filter_value)
                                .hint_text("输入关键字，主题文字或备注包含即保留")
                                .desired_width(240.0),
                        );
                    }
                    crate::editor::FilterKind::Label => {
                        // 从文档里已有的标签里挑，避免拼错
                        let mut labels: Vec<String> = Vec::new();
                        let mut seen = std::collections::HashSet::new();
                        self.ed.doc.sheet().root.walk(&mut |t| {
                            for l in &t.labels {
                                if seen.insert(l.clone()) {
                                    labels.push(l.clone());
                                }
                            }
                        });
                        labels.sort();
                        egui::ComboBox::from_id_salt("filter-label")
                            .width(240.0)
                            .selected_text(if self.filter_value.is_empty() { "选择标签".to_string() } else { self.filter_value.clone() })
                            .show_ui(ui, |ui| {
                                for l in labels {
                                    ui.selectable_value(&mut self.filter_value, l.clone(), l);
                                }
                            });
                    }
                    crate::editor::FilterKind::Marker => {
                        egui::ComboBox::from_id_salt("filter-marker")
                            .width(240.0)
                            .selected_text(if self.filter_value.is_empty() { "选择标记".to_string() } else { self.filter_value.clone() })
                            .show_ui(ui, |ui| {
                                for (group, ms) in crate::editor::marker_groups() {
                                    for m in ms {
                                        let id = m.to_xmind_id();
                                        let h = self.ed.tex_cache.get(&format!("mk:{id}")).cloned();
                                        ui.horizontal(|ui| {
                                            if let Some(h) = h.as_ref() {
                                                ui.image((h.id(), egui::vec2(16.0, 16.0)));
                                            }
                                            if ui.selectable_label(self.filter_value == id, format!("{group} · {id}")).clicked() {
                                                self.filter_value = id.clone();
                                            }
                                        });
                                    }
                                }
                            });
                    }
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("应用").clicked() {
                        if self.filter_value.trim().is_empty() {
                            self.toast("先选一个筛选条件");
                        } else {
                            act = Some(true);
                        }
                    }
                    if ui.button("清除筛选").clicked() {
                        act = Some(false);
                    }
                });
                if self.ed.filter.is_some() {
                    ui.add_space(2.0);
                    ui.label(
                        egui::RichText::new("当前处于筛选视图，只显示命中的分支")
                            .size(11.5)
                            .color(ui.visuals().weak_text_color()),
                    );
                }
            });
            match act {
                Some(true) => {
                    self.ed.filter = Some(crate::editor::Filter {
                        kind: self.filter_kind,
                        value: self.filter_value.clone(),
                    });
                    self.ed.scene_ver += 1;
                    self.show_filter = false;
                }
                Some(false) => {
                    self.ed.filter = None;
                    self.ed.scene_ver += 1;
                    self.filter_value.clear();
                    self.show_filter = false;
                }
                None => self.show_filter = open,
            }
        }
        if self.show_help {
            let mut open = true;
            egui::Window::new(tr(self.lang, "shortcuts"))
                .open(&mut open)
                .resizable(true)
                .default_width(480.0)
                .show(ctx, |ui| {
                    ui.set_min_width(450.0);
                    ui.monospace(help_text());
                });
            self.show_help = open;
        }
        self.export_wizard(ctx);
        if self.show_about {
            let mut open = true;
            egui::Window::new(tr(self.lang, "about"))
                .open(&mut open)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.set_min_width(380.0);
                    ui.vertical_centered(|ui| {
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new("XMind-RS").size(24.0).strong());
                        ui.label(
                            egui::RichText::new(format!("版本 v{}", env!("CARGO_PKG_VERSION")))
                                .size(13.0)
                                .color(ui.visuals().weak_text_color()),
                        );
                        ui.add_space(8.0);
                    });
                    ui.separator();
                    egui::Grid::new("about-grid")
                        .num_columns(2)
                        .spacing([16.0, 7.0])
                        .show(ui, |ui| {
                            ui.label("作者");
                            ui.hyperlink_to("tjq99tjq", "https://github.com/tjq99tjq");
                            ui.end_row();
                            ui.label("GitHub 仓库");
                            ui.hyperlink_to("github.com/tjq99tjq/XMind-rs", "https://github.com/tjq99tjq/XMind-rs");
                            ui.end_row();
                            ui.label("发布下载");
                            ui.hyperlink_to("Releases", "https://github.com/tjq99tjq/XMind-rs/releases/latest");
                            ui.end_row();
                            ui.label("问题反馈");
                            ui.hyperlink_to("Issues", "https://github.com/tjq99tjq/XMind-rs/issues");
                            ui.end_row();
                            ui.label("上游项目");
                            ui.hyperlink_to("wooluo/XMind-rs", "https://github.com/wooluo/XMind-rs");
                            ui.end_row();
                            ui.label("开源协议");
                            ui.label("MIT License");
                            ui.end_row();
                        });
                    ui.separator();
                    ui.label(
                        egui::RichText::new(
                            "开源思维导图 · 完全本地运行 · 无账号 · 无订阅 · 无遥测\n\
                             默认存为 XMind 8 格式，XMind 8 与 XMind Zen / 2020+ 都能打开\n\
                             本项目由 tjq99tjq 维护，fork 自 woorluo/XMind-rs · Rust + egui\n\
                             与 XMind Ltd. 无关联",
                        )
                        .size(12.0)
                        .color(Color32::from_gray(100)),
                    );
                });
            self.show_about = open;
        }
        if let Some((idx, name)) = &mut self.rename_sheet {
            let mut open = true;
            let mut done = false;
            egui::Window::new(tr(self.lang, "rename_sheet"))
                .open(&mut open)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(egui::TextEdit::singleline(name).desired_width(200.0));
                    if ui.button("确定").clicked() {
                        done = true;
                    }
                });
            if done || !open {
                let title = name.clone();
                if let Some(s) = self.ed.doc.sheets.get_mut(*idx) {
                    s.title = title;
                    self.ed.dirty = true;
                }
                self.rename_sheet = None;
            }
        }
        // 关窗前的“是否保存”
        if self.close_confirm {
            let ctx = ctx.clone();
            egui::Window::new("关闭前确认")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(&ctx, |ui| {
                    ui.label("当前文件有未保存的修改，关闭前要保存吗？");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("保存并关闭").clicked() {
                            self.act_save();
                            // 保存被取消（另存为对话框按了取消）或保存失败时，继续留在编辑器里
                            if !self.ed.dirty {
                                clear_autosave();
                                self.allow_close = true;
                                self.close_confirm = false;
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        }
                        if ui.button("不保存，直接关闭").clicked() {
                            clear_autosave();
                            self.allow_close = true;
                            self.close_confirm = false;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if ui.button("取消").clicked() {
                            self.close_confirm = false;
                        }
                    });
                });
        }

        if !self.recovery.is_empty() {
            let mut open = true;
            let files = self.recovery.clone();
            egui::Window::new(tr(self.lang, "autosaved_found"))
                .open(&mut open)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("上次退出不是正常关闭（崩溃或被强制结束），这里有它的自动存档：");
                    ui.add_space(6.0);
                    for p in &files {
                        ui.horizontal(|ui| {
                            ui.monospace(p.display().to_string());
                            if ui.button(tr(self.lang, "restore")).clicked() {
                                if self.ed.load(p.clone()).is_ok() {
                                    self.ed.path = None;
                                    self.ed.dirty = true;
                                    // 恢复出来的存档已经从磁盘读进内存，留着只会在下次启动时又弹一遍
                                    let _ = std::fs::remove_file(p);
                                    self.toast("已恢复，请用“另存为”保存到正式位置");
                                    self.recovery.clear();
                                }
                            }
                        });
                    }
                    ui.add_space(6.0);
                    if ui.button(tr(self.lang, "discard")).clicked() {
                        for p in &files {
                            let _ = std::fs::remove_file(p);
                        }
                        self.recovery.clear();
                    }
                });
            if !open {
                // 用户直接关掉提示窗＝不打算恢复，这些存档没用了
                for p in &files {
                    let _ = std::fs::remove_file(p);
                }
                self.recovery.clear();
            }
        }

        if self.show_assoc_tip {
            let mut open = true;
            egui::Window::new("默认打开方式")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label("现在双击 .xmind 文件，还不是由 XMind-RS 打开。");
                    ui.label(
                        egui::RichText::new("把它设为 .xmind 的默认打开程序吗？（随时可在「文件」菜单里改）")
                            .size(12.0)
                            .weak(),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("设为默认").clicked() {
                            self.act_set_xmind_default();
                            self.show_assoc_tip = false;
                        }
                        if ui.button("以后再说").clicked() {
                            self.assoc_prompted = true;
                            self.save_prefs();
                            self.show_assoc_tip = false;
                        }
                    });
                });
            if !open {
                self.assoc_prompted = true;
                self.save_prefs();
                self.show_assoc_tip = false;
            }
        }
    }

    // ---------- global shortcuts / misc ----------

    /// 画布键盘：Tab 建子主题、回车建同级主题、方向键导航、Delete 删除…
    ///
    /// 必须在画控件之前调用。egui 会把 Tab 当焦点导航，在内存里先于任何控件生效：
    /// 一旦焦点落到工具栏按钮上，`wants_keyboard_input()` 变真，画布的键盘处理
    /// 就会被整段跳过 —— 这就是「按 Tab / 回车不生成主题」的根因。
    fn canvas_keys(&mut self, ctx: &Context) {
        if self.ed.editing.is_some() || self.text_typing {
            // 原地编辑框 / 侧栏输入框在打字：键盘归它们
            return;
        }
        if !ctx.is_using_pointer() {
            canvas::keyboard(ctx, &mut self.ed);
        }
    }

    /// 把 raw_input_hook 摘下来的 Tab/回车/空格放回本帧事件流。
    /// 必须在画任何控件之前调用：焦点导航已经在 begin_pass 里错过了它们，
    /// 而画布、文本框照旧能在 `i.events` 里看到这三个键。
    fn restore_nav_keys(&mut self, ctx: &Context) {
        if !self.held_nav_keys.is_empty() {
            let held = std::mem::take(&mut self.held_nav_keys);
            ctx.input_mut(|i| i.events.extend(held));
        }
    }

    /// 剪贴板：Ctrl+C / X / V 在 egui-winit 里就被换成了 `Event::Copy` / `Event::Cut` /
    /// `Event::Paste(文本)`，普通按键事件根本不会发出来——所以只能从事件流里取。
    /// 复制时把选中子树写成缩进大纲放进系统剪贴板（能粘到别的程序），
    /// 粘贴时若剪贴板里的文本不是本进程刚写的，就当外部纯文本建树。
    fn clipboard_events(&mut self, ctx: &Context) {
        if self.ed.editing.is_some() || self.text_typing {
            return; // 原地编辑框 / 侧栏输入框在打字：交给它们
        }
        let (copy, cut, paste_text) = ctx.input(|i| {
            let mut copy = false;
            let mut cut = false;
            let mut paste: Option<String> = None;
            for e in &i.events {
                match e {
                    egui::Event::Copy => copy = true,
                    egui::Event::Cut => cut = true,
                    egui::Event::Paste(t) => paste = Some(t.clone()),
                    _ => {}
                }
            }
            (copy, cut, paste)
        });
        if !copy && !cut && paste_text.is_none() {
            return;
        }
        // 吃掉这三个事件，别让后面的控件再处理一遍
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                !matches!(e, egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_))
            })
        });
        if cut {
            if let Some(t) = self.ed.cut_selection() {
                ctx.copy_text(t);
            }
        } else if copy {
            if let Some(t) = self.ed.copy_selection() {
                ctx.copy_text(t);
            }
        }
        if let Some(t) = paste_text {
            self.ed.paste(Some(&t));
        }
    }

    fn global_keys(&mut self, ctx: &Context) {
        let pressed = |k: egui::Key| ctx.input(|i| i.key_pressed(k) && i.modifiers.command);
        if self.ed.editing.is_some() {
            return;
        }
        if pressed(egui::Key::S) {
            self.act_save();
        } else if pressed(egui::Key::O) {
            self.act_open();
        } else if pressed(egui::Key::N) {
            self.show_new = true;
        } else if pressed(egui::Key::F) {
            self.ed.start_find();
        } else if pressed(egui::Key::Z) {
            if ctx.input(|i| i.modifiers.shift) {
                self.ed.redo();
            } else {
                self.ed.undo();
            }
        } else if pressed(egui::Key::A) {
            // select all topics
            let mut ids = Vec::new();
            self.ed.doc.sheet().walk(&mut |t| ids.push(t.id.clone()));
            self.ed.sel = ids;
        } else if pressed(egui::Key::P) {
            self.ed.start_presentation();
        }
    }

    fn dropped_files(&mut self, ctx: &Context) {
        let dropped: Vec<PathBuf> = ctx
            .input(|i| i.raw.dropped_files.clone())
            .iter()
            .filter_map(|d| d.path.clone())
            .filter(|p| matches!(p.extension().and_then(|e| e.to_str()), Some("xmind") | Some("md") | Some("opml") | Some("mm") | Some("txt")))
            .collect();
        if let Some(p) = dropped.first() {
            if self.ed.path.as_ref() != Some(p) {
                if self.ed.load(p.clone()).is_ok() {
                    self.push_recent(p.clone());
                    self.toast("已打开拖入的文件");
                }
            }
        }
    }

    /// 把拖进画布的非导图文件挂成当前主题的附件（XMind 8 同样的行为）
    fn dropped_attachments(&mut self, ctx: &Context) {
        let files: Vec<PathBuf> = ctx
            .input(|i| i.raw.dropped_files.clone())
            .iter()
            .filter_map(|d| d.path.clone())
            .filter(|p| {
                !matches!(
                    p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(),
                    Some("xmind") | Some("md") | Some("opml") | Some("mm") | Some("txt")
                )
            })
            .collect();
        if files.is_empty() {
            return;
        }
        // 落点：优先当前选中主题，否则根节点
        let target = self
            .ed
            .primary()
            .cloned()
            .unwrap_or_else(|| self.ed.doc.sheet().root.id.clone());
        let n = files.iter().filter(|p| self.ed.add_attachment_file(&target, p).is_some()).count();
        if n > 0 {
            self.toast(format!("已把 {n} 个文件添加为附件"));
        }
    }

    fn autosave_tick(&mut self) {        if self.ed.dirty && self.last_autosave.elapsed().as_secs() >= 25 {
            self.autosave();
            self.last_autosave = Instant::now();
        }
    }

    fn update_title(&mut self, ctx: &Context) {
        let name = self
            .ed
            .path
            .as_ref()
            .map(|p| p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default())
            .unwrap_or_else(|| "未命名".into());
        let mark = if self.ed.dirty { " ●" } else { "" };
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!("XMind-RS — {name}{mark}")));
    }
}

fn autosave_dir() -> PathBuf {
    let dir = dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("xmind-rs").join("autosave");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// 正常退出/已保存时清掉自动存档：只有异常退出才会留下文件，
/// 下次启动的“恢复”提示才是真的有用信息。
fn clear_autosave() {
    if let Ok(rd) = std::fs::read_dir(autosave_dir()) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|e| e.to_str()) == Some("xmind") {
                let _ = std::fs::remove_file(p);
            }
        }
    }
}

/// 平台修饰键前缀：macOS 写 `⌘`，Windows / Linux 写 `Ctrl+`。
/// 快捷键文案里统一用 `⌘` 占位（紧跟按键或符号），显示时按编译目标替换，
/// 于是 Windows 上是 `Ctrl+Z`、macOS 上是 `⌘Z`；`⇧` 在 Windows 上也换回 `Shift+`，
/// 不会出现 `Ctrl⇧Z` 这种半苹果半 PC 的写法。
pub fn mod_key() -> &'static str {
    if cfg!(target_os = "macos") {
        "⌘"
    } else {
        "Ctrl+"
    }
}

fn help_text() -> String {
    let s = HELP_TEXT.replace('⌘', mod_key());
    if cfg!(target_os = "macos") {
        s
    } else {
        s.replace('⇧', "Shift+")
    }
}

const HELP_TEXT: &str = "\
快捷键（macOS 用 Command，Windows / Linux 用 Ctrl）

  Tab          新建子主题并编辑
  Enter        新建同级主题并编辑
  F2 / Space   编辑当前主题
  Delete       删除当前主题（含子树）
  ↑ ↓          上/下一个同级主题
  ← →          父主题 / 子主题
  双击         编辑主题
  右键         完整菜单（插入/标记/样式/结构/下钻）
  拖拽主题     自由摆放；拖到其他主题上 = 移动为其子主题
  Shift+拖拽空隙 框选多个主题
  滚轮 / 触控板 平移画布；⌘滚轮 / 双指捏合 = 缩放
  ⌘加号 / ⌘减号 / ⌘0  放大 / 缩小 / 100%
  ⌘F           查找替换（Enter 跳到下一个）
  ⌘Z / ⌘⇧Z     撤销 / 重做
  ⌘C / ⌘X / ⌘V 复制 / 剪切 / 粘贴子树
  ⌘A           全选主题
  ⌘S / ⌘O / ⌘N 保存 / 打开 / 新建
  ⌘P           演示模式（← → 翻页，Esc 退出）
  Esc          取消编辑 / 退出下钻 / 清除选择
  拖入 .xmind/.md/.opml/.mm 文件直接打开";

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        self.frame_update(ctx, frame);
        // 记录「有文本框在输入」：egui 的 ime 输出只在可编辑 TextEdit 拿到焦点时才有值，
        // 每帧结束后会被取空，所以必须在这里存一份给下一帧判断。
        // 本程序没有 DragValue，egui 里只有 TextEdit 会主动抢焦点，所以「有焦点」也视为在输入。
        self.text_typing = ctx.output(|o| o.ime.is_some()) || ctx.memory(|m| m.focused().is_some());
    }

    /// 在 egui 处理输入之前下手：Tab / 回车 / 空格是画布的快捷键，
    /// 不能让它们参与 egui 的焦点导航（否则焦点会跳到菜单栏、工具栏按钮上，
    /// 按钮被选中后还会画焦点环，再多按几次就在一组按钮里乱窜）。
    /// 这里把这三个键从原始输入里摘出来，等本帧 UI 开始前再放回事件流：
    /// 焦点导航看不到它们，画布和文本框照旧能拿到。
    fn raw_input_hook(&mut self, _ctx: &Context, raw_input: &mut egui::RawInput) {
        let mut held = Vec::new();
        raw_input.events.retain(|e| {
            if matches!(
                e,
                egui::Event::Key {
                    key: egui::Key::Tab | egui::Key::Enter | egui::Key::Space,
                    pressed: true,
                    ..
                }
            ) {
                held.push(e.clone());
                false
            } else {
                true
            }
        });
        self.held_nav_keys = held;
    }

    fn save(&mut self, _storage: &mut dyn eframe::Storage) {
        let prefs = Prefs {
            lang: self.lang,
            outline: self.outline_visible,
            recent: self.recent.clone(),
            ui_dark: self.ui_dark,
            ui_follow_system: self.ui_follow_system,
            assoc_prompted: self.assoc_prompted,
        };
        prefs.save();
    }
}

// ---------- gantt ----------

struct TaskRow {
    id: String,
    text: String,
    start: i64,
    days: i64,
    prog: Option<f32>,
    depth: usize,
    done: bool,
    /// 前置任务：(task-id, FS/SS/FF/SF)
    preds: Vec<(String, String)>,
    /// 下级还有带排期的任务：改这条的结束日期会把它们一起顺延
    has_kids: bool,
}

/// 子树里有没有带排期信息的任务（用来判断"拖这条会连带谁"）
fn subtree_has_task(t: &Topic) -> bool {
    if t.task.is_some() {
        return true;
    }
    t.children.iter().chain(t.detached.iter()).any(subtree_has_task)
}

fn collect_tasks(t: &Topic, out: &mut Vec<TaskRow>, depth: usize) {
    if let Some(ti) = &t.task {
        if let Some(s) = parse_day(&ti.start) {
            let days = parse_dur(&ti.duration).max(1);
            let prog = t.markers.iter().find_map(|m| match m {
                Marker::Task(p) => Some(*p),
                _ => None,
            });
            out.push(TaskRow {
                id: t.id.clone(),
                text: t.text.clone(),
                start: s,
                days,
                prog,
                depth,
                done: prog.map(|p| p >= 99.5).unwrap_or(false),
                preds: ti.predecessors.iter().map(|p| (p.task_id.clone(), p.kind.clone())).collect(),
                has_kids: t.children.iter().chain(t.detached.iter()).any(subtree_has_task),
            });
        }
    }
    for c in &t.children {
        collect_tasks(c, out, depth + 1);
    }
    for c in &t.detached {
        collect_tasks(c, out, depth + 1);
    }
}

fn parse_day(s: &str) -> Option<i64> {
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

/// 供 editor 复用
pub(crate) fn parse_day_pub(s: &str) -> Option<i64> {
    parse_day(s)
}

pub(crate) fn fmt_day_pub(d: i64) -> String {
    fmt_day(d)
}

/// 今天（本地时间），`YYYY-MM-DD`
fn today_str() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    // UTC → 本地（中国无夏令时，固定 +8）
    fmt_day((secs + 8 * 3600) / 86400)
}

/// 收集带排期信息的主题（id, 标题, 缩进深度），供「前置任务」选择
fn topics_with_task(t: &Topic, out: &mut Vec<(String, String, usize)>, depth: usize) {
    if t.task.is_some() {
        out.push((t.id.clone(), t.text.clone(), depth));
    }
    for c in &t.children {
        topics_with_task(c, out, depth + 1);
    }
    for c in &t.detached {
        topics_with_task(c, out, depth + 1);
    }
}

fn parse_dur(s: &str) -> i64 {
    let t: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    t.parse().unwrap_or(1)
}

/// days since 1970-01-01 (Howard Hinnant's civil algorithm)
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u32;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe as i64 - 719468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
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

fn fmt_day(d: i64) -> String {
    let (y, m, dd) = civil_from_days(d);
    format!("{y}-{m:02}-{dd:02}")
}

fn truncate(s: &str, n: usize) -> String {
    let c: String = s.chars().take(n).collect();
    if s.chars().count() > n {
        format!("{c}…")
    } else {
        c
    }
}

/// 甘特窗口里点了什么、需要窗口外面执行的活儿（导出要弹文件对话框，闭包里借不到 App）
enum GanttAct {
    Export { ext: &'static str },
}

fn gantt_ui(ed: &mut crate::editor::Editor, day_px: &mut f32, ui: &mut egui::Ui) -> Option<GanttAct> {
    let mut rows = Vec::new();
    collect_tasks(&ed.doc.sheet().root, &mut rows, 0);
    if rows.is_empty() {
        ui.label("这个画布没有排期数据。选中主题后在右侧「任务信息」里设开始日期和工期，就会出现在甘特图。");
        return None;
    }
    rows.sort_by_key(|r| (r.start, r.depth));
    let min_day = rows.iter().map(|r| r.start).min().unwrap_or(0);
    let max_day = rows.iter().map(|r| r.start + r.days).max().unwrap_or(1);
    let span = (max_day - min_day).max(1) as f32;

    let mut act: Option<GanttAct> = None;
    ui.horizontal(|ui| {
        ui.menu_button("导出 ▾", |ui| {
            for (label, ext) in [
                ("PNG 图片", "png"),
                ("SVG 矢量图", "svg"),
                ("PDF 文档", "pdf"),
                ("Microsoft Project（.xml）", "xml"),
            ] {
                if ui.button(label).clicked() {
                    act = Some(GanttAct::Export { ext });
                    ui.close_menu();
                }
            }
        });
        ui.label(format!("{} 个任务 · {} → {}", rows.len(), fmt_day(min_day), fmt_day(max_day)));
        ui.add(egui::Slider::new(day_px, 1.0..=20.0).text("每天像素"));
        ui.label(egui::RichText::new("绿=已完成 蓝=进行中 灰=未开始 红竖线=今天").size(11.0).weak());
    });
    ui.separator();

    let name_w = 240.0_f32;
    let row_h = 21.0_f32;
    // 上行月份 16 + 下行日号 14，对齐 XMind 8 的两层时间轴
    let head = 30.0_f32;
    let head_month_h = 16.0_f32;
    let bar_h = 9.0_f32;
    let text_color = ui.visuals().text_color();
    let weak = ui.visuals().weak_text_color();
    // XMind 8 的甘特是白底细网格：日竖线很淡、月边界稍深、行与行之间一条横线
    let grid_c = egui::Color32::from_rgb(0xEF, 0xF3, 0xF7);
    let month_c = egui::Color32::from_rgb(0xD9, 0xE1, 0xE9);
    let row_c = egui::Color32::from_rgb(0xE9, 0xE9, 0xE9);

    egui::ScrollArea::both().show(ui, |ui| {
        let width = (name_w + span * *day_px + 40.0).max(420.0);
        let height = head + rows.len() as f32 * row_h + 6.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
        let p = ui.painter();

        // 表头：左边两列标题，右边两层时间轴
        p.text(
            egui::pos2(rect.left() + 8.0, rect.top() + 2.0),
            egui::Align2::LEFT_TOP,
            "所有主题 ▾",
            egui::FontId::proportional(12.0),
            text_color,
        );
        p.text(
            egui::pos2(rect.left() + name_w - 10.0, rect.top() + 2.0),
            egui::Align2::RIGHT_TOP,
            "开始",
            egui::FontId::proportional(11.0),
            weak,
        );
        p.line_segment(
            [egui::pos2(rect.left(), rect.top() + head), egui::pos2(rect.left() + width, rect.top() + head)],
            egui::Stroke::new(1.0, month_c),
        );
        // 任务列与日期列的分隔线
        p.line_segment(
            [egui::pos2(rect.left() + name_w, rect.top()), egui::pos2(rect.left() + name_w, rect.bottom())],
            egui::Stroke::new(1.0, month_c),
        );

        // 逐日竖线
        if *day_px >= 3.0 {
            for d in min_day..=max_day {
                let x = rect.left() + name_w + (d - min_day) as f32 * *day_px;
                p.line_segment(
                    [egui::pos2(x, rect.top() + head_month_h - 4.0), egui::pos2(x, rect.bottom())],
                    egui::Stroke::new(0.8, grid_c),
                );
            }
        }

        // 月份块：上行「X月 YYYY」居中，下行日号，月边界竖线
        let mut yy = civil_from_days(min_day).0;
        let mut mm = civil_from_days(min_day).1;
        loop {
            let m_start = days_from_civil(yy, mm, 1);
            let (ny, nm) = if mm == 12 { (yy + 1, 1) } else { (yy, mm + 1) };
            let m_end = days_from_civil(ny, nm, 1) - 1;
            let vis_start = m_start.max(min_day);
            let vis_end = m_end.min(max_day);
            let x0 = rect.left() + name_w + (vis_start - min_day) as f32 * *day_px;
            let x1 = rect.left() + name_w + (vis_end + 1 - min_day) as f32 * *day_px;
            if m_start >= min_day {
                p.line_segment(
                    [egui::pos2(x0, rect.top()), egui::pos2(x0, rect.bottom())],
                    egui::Stroke::new(1.0, month_c),
                );
            }
            let cn = ["一", "二", "三", "四", "五", "六", "七", "八", "九", "十", "十一", "十二"]
                [(mm - 1) as usize];
            p.text(
                egui::pos2((x0 + x1) / 2.0, rect.top() + 1.0),
                egui::Align2::CENTER_TOP,
                format!("{cn}月 {yy}"),
                egui::FontId::proportional(11.0),
                text_color,
            );
            // 日号：间距够就逐日标，挤了就按步长跳着标，再挤就干脆不标
            if *day_px >= 5.0 {
                let step = ((8.0 / *day_px).ceil() as i64).max(1);
                for d in vis_start..=vis_end {
                    if (d - min_day) % step != 0 {
                        continue;
                    }
                    let (_, _, dd) = civil_from_days(d);
                    let dx = rect.left() + name_w + (d - min_day) as f32 * *day_px + *day_px / 2.0;
                    p.text(
                        egui::pos2(dx, rect.top() + head_month_h),
                        egui::Align2::CENTER_TOP,
                        format!("{dd}"),
                        egui::FontId::proportional(9.0),
                        weak,
                    );
                }
            }
            if vis_end >= max_day {
                break;
            }
            yy = ny;
            mm = nm;
        }

        // 本帧各条的屏幕矩形，供依赖线与拉线命中使用：(id, bar, preds)
        let mut bars: Vec<(String, egui::Rect, Vec<(String, String)>)> = Vec::new();

        for (i, r) in rows.iter().enumerate() {
            let y = rect.top() + head + i as f32 * row_h;
            p.line_segment(
                [egui::pos2(rect.left(), y + row_h), egui::pos2(rect.left() + width, y + row_h)],
                egui::Stroke::new(0.8, row_c),
            );
            let label = format!("{}{}", "  ".repeat(r.depth.min(8)), r.text);
            p.text(
                egui::pos2(rect.left() + 8.0, y + 4.0),
                egui::Align2::LEFT_TOP,
                truncate(&label, 17),
                egui::FontId::proportional(12.0),
                text_color,
            );
            // 开始列：XMind 8 只显示年月
            let (sy, sm, _) = civil_from_days(r.start);
            p.text(
                egui::pos2(rect.left() + name_w - 10.0, y + 4.0),
                egui::Align2::RIGHT_TOP,
                format!("{sy}-{sm}"),
                egui::FontId::proportional(11.0),
                weak,
            );
            let x0 = rect.left() + name_w + (r.start - min_day) as f32 * *day_px;
            let w = (r.days as f32 * *day_px).max(2.0);
            let bar = egui::Rect::from_min_size(
                egui::pos2(x0, y + (row_h - bar_h) / 2.0),
                egui::vec2(w, bar_h),
            );
            let base = if r.done {
                egui::Color32::from_rgb(0x8F, 0xB3, 0xA0)
            } else {
                match r.prog {
                    Some(pg) if pg > 0.0 => egui::Color32::from_rgb(0x6F, 0xA8, 0xE6),
                    Some(_) => egui::Color32::from_rgb(0xC4, 0xC4, 0xC4),
                    None => egui::Color32::from_rgb(0xBB, 0xBB, 0xBB),
                }
            };
            p.rect_filled(bar, 1.0, base);
            // —— 改期手势，对齐 XMind 8 ——
            // 条中间：整体平移，工期不变；左端 7px：开始日期与工期一起变（右端不动）；右端 7px：只改工期；
            // 两端外侧的小圆圈：拖到别的任务端点建立关联（FS / SS / FF / SF）。
            let bar_resp = ui.interact(
                bar.expand2(egui::vec2(0.0, 3.0)),
                egui::Id::new(("gantt-bar", r.id.as_str())),
                egui::Sense::click_and_drag(),
            );
            let l_edge = egui::Rect::from_min_size(bar.min, egui::vec2(7.0, bar.height()));
            let r_edge = egui::Rect::from_min_size(
                egui::pos2(bar.right() - 7.0, bar.top()),
                egui::vec2(7.0, bar.height()),
            );
            let l_resp = ui.interact(l_edge, egui::Id::new(("gantt-l", r.id.as_str())), egui::Sense::drag());
            let r_resp = ui.interact(r_edge, egui::Id::new(("gantt-r", r.id.as_str())), egui::Sense::drag());
            let dot_l = egui::pos2(bar.left() - 6.0, bar.center().y);
            let dot_r = egui::pos2(bar.right() + 6.0, bar.center().y);
            let dl = ui.interact(
                egui::Rect::from_center_size(dot_l, egui::vec2(12.0, 12.0)),
                egui::Id::new(("gantt-dl", r.id.as_str())),
                egui::Sense::drag(),
            );
            let dr = ui.interact(
                egui::Rect::from_center_size(dot_r, egui::vec2(12.0, 12.0)),
                egui::Id::new(("gantt-dr", r.id.as_str())),
                egui::Sense::drag(),
            );
            // 端点小圆圈平时不画，鼠标压到条上才露出来（对齐 XMind 8 的干净底图）
            if bar_resp.hovered() || dl.hovered() || dr.hovered() || dl.dragged() || dr.dragged() {
                for c in [dot_l, dot_r] {
                    p.circle_stroke(c, 3.6, egui::Stroke::new(1.2, ui.visuals().weak_text_color()));
                }
            }
            if l_resp.hovered() || r_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            } else if dl.hovered() || dr.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            } else if bar_resp.hovered() || bar_resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }

            let press_x = ui.ctx().input(|i| i.pointer.press_origin()).map(|pp| pp.x);
            let mut started: Option<(GanttDragKind, f32)> = None;
            if dl.drag_started() {
                started = Some((GanttDragKind::Link { from_start: true }, dot_l.x));
            } else if dr.drag_started() {
                started = Some((GanttDragKind::Link { from_start: false }, dot_r.x));
            } else if l_resp.drag_started() {
                started = Some((GanttDragKind::Left, press_x.unwrap_or(l_edge.center().x)));
            } else if r_resp.drag_started() {
                started = Some((GanttDragKind::Right, press_x.unwrap_or(r_edge.center().x)));
            } else if bar_resp.drag_started() {
                started = Some((GanttDragKind::Move, press_x.unwrap_or(bar.center().x)));
            }
            if let Some((kind, grab_x)) = started {
                ed.gantt_drag = Some(GanttDrag {
                    id: r.id.clone(),
                    kind,
                    press_x: grab_x,
                    orig_start: r.start,
                    orig_days: r.days,
                    sub_shifted: 0,
                    committed: false,
                });
            }

            // 悬停显示任务详情（XMind 8 的条形提示）
            let prog_txt = match r.prog {
                Some(pg) => format!("进度 {}%", pg.round()),
                None => "无进度标记".to_string(),
            };
            let mut tip = format!(
                "{}\n{} → {} · {} 天\n{}",
                truncate(&r.text, 26),
                fmt_day(r.start),
                fmt_day(r.start + r.days - 1),
                r.days,
                prog_txt
            );
            if r.has_kids {
                tip.push_str("\n拖右端（或整条平移）会带着下级任务一起顺延");
            }
            let bar_resp = bar_resp.on_hover_text(tip);

            // 右键：断开这条任务的全部前置关联
            let mut clear = false;
            bar_resp.context_menu(|ui| {
                ui.label(egui::RichText::new(truncate(&r.text, 22)).size(12.0));
                if ui.button("清除全部前置关联").clicked() {
                    clear = true;
                    ui.close_menu();
                }
            });            if clear {
                ed.gantt_clear_links(&r.id);
            }

            bars.push((r.id.clone(), bar, r.preds.clone()));
            if let Some(pg) = r.prog {
                let pw = (w * pg / 100.0).clamp(0.0, w);
                if pw > 0.5 {
                    p.rect_filled(
                        egui::Rect::from_min_size(bar.min, egui::vec2(pw, bar.height())),
                        1.0,
                        egui::Color32::from_rgb(0x2C, 0x68, 0xC8),
                    );
                }
            }
        }

        // —— 拖动结算 ——
        let down = ui.ctx().input(|i| i.pointer.primary_down());
        let cur = ui.ctx().input(|i| i.pointer.latest_pos());
        if let Some(mut d) = ed.gantt_drag.clone() {
            match d.kind {
                GanttDragKind::Move | GanttDragKind::Left | GanttDragKind::Right => {
                    if let Some(c) = cur {
                        // 按固定起点整体算偏移：指针慢慢挪时取整不会正负抵消
                        let dd = ((c.x - d.press_x) / *day_px).round() as i64;
                        let (mut ns, mut nd) = match d.kind {
                            GanttDragKind::Move => (d.orig_start + dd, d.orig_days),
                            GanttDragKind::Left => (d.orig_start + dd, (d.orig_days - dd).max(1)),
                            _ => (d.orig_start, (d.orig_days + dd).max(1)),
                        };
                        // 后置任务的开始不能早于前置的结束（FS）/ 前置的开始（SS）：
                        // 拖到更早的位置就夹在约束上，约束不会被拖破（拖左端时右端仍钉住）
                        if matches!(d.kind, GanttDragKind::Move | GanttDragKind::Left) {
                            if let Some(earliest) = ed.gantt_earliest_start(&d.id) {
                                if ns < earliest {
                                    ns = earliest;
                                    if matches!(d.kind, GanttDragKind::Left) {
                                        nd = (d.orig_start + d.orig_days - ns).max(1);
                                    }
                                }
                            }
                        }
                        // 结束日期移动了多少天，下级任务就整体挪多少天：
                        // 拖条中间整条平移 → 子任务跟着走；拖左端（结束日不动）→ 子任务不动；
                        // 拖右端往后延 → 子任务顺延。子任务按增量挪，避免逐帧叠成雪球。
                        let end_delta = (ns + nd) - (d.orig_start + d.orig_days);
                        let sub_delta = end_delta - d.sub_shifted;
                        if dd != 0 || d.committed {
                            let first = !d.committed;
                            ed.gantt_set_range(&d.id, ns, nd, sub_delta, first);
                            // 前置往后推了，后继任务按依赖约束跟着顺延（多级传播、防环）
                            ed.gantt_reflow(&[d.id.clone()]);
                            d.sub_shifted = end_delta;
                            d.committed = true;
                            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                        }
                    }
                    if !down {
                        ed.gantt_drag = None;
                    } else {
                        // 状态必须写回：sub_shifted / committed 一旦丢失，每帧都会从零重算，
                        // 后代的增量就变成"整段位移"反复叠加（日期会飞到几年后），撤销快照也会每帧压一条。
                        ed.gantt_drag = Some(d.clone());
                    }
                }
                GanttDragKind::Link { from_start } => {
                    if let Some((_, sbar, _)) = bars.iter().find(|b| b.0 == d.id) {
                        let sx = if from_start { sbar.left() } else { sbar.right() };
                        let sy = sbar.center().y;
                        let c = cur.unwrap_or(egui::pos2(sx, sy));
                        // 落点：指针压在另一条任务的行上（左右各放宽 40px，方便拖到条外侧的端点）
                        let hit = bars.iter().find(|b| {
                            b.0 != d.id
                                && c.y >= b.1.top() - 6.0
                                && c.y <= b.1.bottom() + 6.0
                                && c.x >= b.1.left() - 40.0
                                && c.x <= b.1.right() + 40.0
                        });
                        let mut to_start = true;
                        let mut tx = c.x;
                        if let Some((_, tbar, _)) = hit {
                            to_start = c.x < tbar.center().x;
                            tx = if to_start { tbar.left() } else { tbar.right() };
                            p.rect_stroke(tbar.expand(2.0), 3.0, egui::Stroke::new(1.6, egui::Color32::from_rgb(34, 197, 94)));
                        }
                        p.line_segment(
                            [egui::pos2(sx, sy), egui::pos2(tx, c.y)],
                            egui::Stroke::new(1.4, egui::Color32::from_rgb(29, 122, 243)),
                        );
                        p.circle_filled(egui::pos2(sx, sy), 3.6, egui::Color32::from_rgb(29, 122, 243));
                        if hit.is_some() {
                            p.circle_filled(egui::pos2(tx, c.y), 4.0, egui::Color32::from_rgb(34, 197, 94));
                        }
                        if !down {
                            if let Some((tid, _, _)) = hit {
                                    let k = match (from_start, to_start) {
                                        (false, true) => "FS",
                                        (true, true) => "SS",
                                        (false, false) => "FF",
                                        (true, false) => "SF",
                                    };
                                if ed.gantt_link(&d.id, tid.as_str(), k) {
                                    ed.toast = Some((format!("已建立关联 {k}"), 2.5));
                                }
                            }
                            ed.gantt_drag = None;
                        }
                    } else if !down {
                        ed.gantt_drag = None;
                    }
                }
            }
        }

        // 已有依赖线：前置任务的接出端 → 本任务的接入端（FS / SS / FF / SF 决定接哪一端）
        for (_, tbar, preds) in &bars {
            for (pid, kind) in preds {
                if let Some((_, sbar, _)) = bars.iter().find(|b| b.0 == *pid) {
                    let k = if kind.len() >= 2 { kind.as_str() } else { "FS" };
                    let from_start = k.starts_with('S');
                    let to_start = k.ends_with('S');
                    let sx = if from_start { sbar.left() } else { sbar.right() };
                    let tx = if to_start { tbar.left() } else { tbar.right() };
                    let sy = sbar.center().y;
                    let ty = tbar.center().y;
                    let mx = (sx + tx) / 2.0;
                    let st = egui::Stroke::new(1.0, ui.visuals().weak_text_color());
                    p.line_segment([egui::pos2(sx, sy), egui::pos2(mx, sy)], st);
                    p.line_segment([egui::pos2(mx, sy), egui::pos2(mx, ty)], st);
                    p.line_segment([egui::pos2(mx, ty), egui::pos2(tx, ty)], st);
                    let dir = if tx >= mx { 1.0 } else { -1.0 };
                    p.add(egui::Shape::convex_polygon(
                        vec![
                            egui::pos2(tx, ty),
                            egui::pos2(tx - dir * 5.0, ty - 3.0),
                            egui::pos2(tx - dir * 5.0, ty + 3.0),
                        ],
                        egui::Color32::from_gray(150),
                        egui::Stroke::NONE,
                    ));
                }
            }
        }

        let today = (std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() / 86400)
            .unwrap_or(0)) as i64;
        if today >= min_day && today <= max_day {
            let x = rect.left() + name_w + (today - min_day) as f32 * *day_px;
            p.line_segment(
                [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
                egui::Stroke::new(1.5, egui::Color32::from_rgb(225, 85, 85)),
            );
        }
    });
    act
}

pub type AppResult = XRResult<()>;
