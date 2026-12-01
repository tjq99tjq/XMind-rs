//! Application shell: toolbar, outline, properties, sheets bar, dialogs,
//! global shortcuts, autosave and preferences.

use crate::canvas;
use crate::editor::{swatches, Editor};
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
    pub outline_visible: bool,
    pub props_visible: bool,
    pub ui_dark: bool,
    pub show_new: bool,
    pub show_help: bool,
    pub show_about: bool,
    pub show_gantt: bool,
    pub gantt_day_px: f32,
    pub rename_sheet: Option<(usize, String)>,
    pub recent: Vec<PathBuf>,
    pub note_buf: Option<(String, String)>,
    pub link_buf: Option<(String, String)>,
    pub bnd_buf: Option<(String, String)>,
    pub rel_buf: Option<(String, String)>,
    pub label_input: String,
    pub selftest_frames: Option<u32>,
    pub last_autosave: Instant,
    pub recovery: Vec<PathBuf>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, open_path: Option<PathBuf>, selftest: bool) -> App {
        let prefs = Prefs::load();
        // 应用界面样式（深色/浅色），默认深色
        cc.egui_ctx
            .set_visuals(if prefs.ui_dark { egui::Visuals::dark() } else { egui::Visuals::light() });
        let mut app = App {
            ed: Editor::new(),
            lang: prefs.lang,
            outline_visible: prefs.outline,
            props_visible: true,
            ui_dark: prefs.ui_dark,
            show_new: false,
            show_help: false,
            show_about: false,
            show_gantt: std::env::var("XMIND_RS_GANTT").is_ok(),
            gantt_day_px: 6.0,
            rename_sheet: None,
            recent: prefs.recent.clone(),
            note_buf: None,
            link_buf: None,
            bnd_buf: None,
            rel_buf: None,
            label_input: String::new(),
            selftest_frames: selftest.then_some(40),
            last_autosave: Instant::now(),
            recovery: Vec::new(),
        };
        // fonts
        if let Some(fam) = crate::fonts::install(&cc.egui_ctx) {
            eprintln!("[xmind-rs] CJK font: {fam}");
        }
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
        app
    }

    fn push_recent(&mut self, p: PathBuf) {
        self.recent.retain(|x| x != &p);
        self.recent.insert(0, p);
        self.recent.truncate(10);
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
        let Some(p) = rfd::FileDialog::new()
            .add_filter("XMind 及可导入格式", &["xmind", "md", "txt", "opml", "mm"])
            .pick_file()
        else {
            return;
        };
        if self.ed.dirty && !self.ed.path.as_ref().is_some_and(|q| *q == p) {
            // best-effort: autosave before replacing
            self.autosave();
        }
        match self.ed.load(p.clone()) {
            Ok(()) => self.push_recent(p),
            Err(e) => self.toast(format!("打开失败: {e}")),
        }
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
        self.ed.load_doc(xmind_core::templates::make(id));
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

    // ---------- frame ----------

    pub fn frame_update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        // 每帧强制应用界面样式：系统主题/eframe 默认会覆盖一次设置，这里兜底
        ctx.set_visuals(if self.ui_dark { egui::Visuals::dark() } else { egui::Visuals::light() });
        if let Some(n) = &mut self.selftest_frames {
            *n = n.saturating_sub(1);
            if *n == 0 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
        }
        self.global_keys(ctx);
        self.dropped_files(ctx);
        self.autosave_tick();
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
    }

    // ---------- toolbar ----------

    fn save_prefs(&self) {
        let prefs = Prefs {
            lang: self.lang,
            outline: self.outline_visible,
            recent: self.recent.clone(),
            ui_dark: self.ui_dark,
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
            let dark = self.ui_dark;
            if ui.selectable_label(dark, "深色").clicked() {
                self.ui_dark = true;
                ui.ctx().set_visuals(egui::Visuals::dark());
                self.save_prefs();
                ui.close_menu();
            }
            if ui.selectable_label(!dark, "浅色").clicked() {
                self.ui_dark = false;
                ui.ctx().set_visuals(egui::Visuals::light());
                self.save_prefs();
                ui.close_menu();
            }
            ui.separator();
            ui.label("画布主题");
            for th in THEMES {
                ui.horizontal(|ui| {
                    if ui.button(th.name).clicked() {
                        self.ed.commit();
                        let cur = self.ed.doc.current;
                        self.ed.doc.sheets[cur].theme = Some(th.id.to_string());
                        self.ed.scene_ver += 1;
                        ui.close_menu();
                    }
                    for c in th.palette.iter().take(5) {
                        ui.add_sized([10.0, 10.0], egui::Button::new(" ").fill(Color32::from_rgb(c.0, c.1, c.2)));
                    }
                });
            }
        });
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
        if !self.recent.is_empty() {
            ui.menu_button(tr(self.lang, "recent"), |ui| {
                for p in self.recent.clone() {
                    if ui.button(p.display().to_string()).clicked() {
                        if self.ed.load(p.clone()).is_ok() {
                            self.push_recent(p);
                        } else {
                            self.toast("打开失败");
                        }
                        ui.close_menu();
                    }
                }
            });
        }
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

        // marker quick rows
        ui.label(RichText::new(tr(self.lang, "marker")).size(13.0).strong());
        ui.horizontal_wrapped(|ui| {
            for (name, ms) in crate::editor::marker_groups() {
                ui.menu_button(name, |ui| {
                    for m in &ms {
                        let on = topic.markers.contains(m);
                        if ui.selectable_label(on, format!("{} {}", if on { "✓" } else { " " }, marker_name(m))).clicked() {
                            let m2 = *m;
                            self.ed.toggle_marker(&id, m2);
                            ui.close_menu();
                        }
                    }
                });
            }
            if ui.small_button(tr(self.lang, "remove_marker")).clicked() {
                self.ed.clear_markers(&id);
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

        // link
        ui.add_space(4.0);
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
            egui::Window::new("甘特图")
                .open(&mut open)
                .default_size([980.0, 640.0])
                .show(ctx, |ui| gantt_ui(&self.ed, &mut self.gantt_day_px, ui));
            self.show_gantt = open;
        }
        if self.show_help {
            let mut open = true;
            egui::Window::new(tr(self.lang, "shortcuts"))
                .open(&mut open)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.monospace(HELP_TEXT);
                });
            self.show_help = open;
        }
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
                            ui.hyperlink_to("wooluo", "https://github.com/wooluo");
                            ui.end_row();
                            ui.label("GitHub 仓库");
                            ui.hyperlink_to("github.com/wooluo/XMind-rs", "https://github.com/wooluo/XMind-rs");
                            ui.end_row();
                            ui.label("发布下载");
                            ui.hyperlink_to("Releases", "https://github.com/wooluo/XMind-rs/releases/latest");
                            ui.end_row();
                            ui.label("问题反馈");
                            ui.hyperlink_to("Issues", "https://github.com/wooluo/XMind-rs/issues");
                            ui.end_row();
                            ui.label("开源协议");
                            ui.label("MIT License");
                            ui.end_row();
                        });
                    ui.separator();
                    ui.label(
                        egui::RichText::new(
                            "开源思维导图 · 完全本地运行 · 无账号 · 无订阅 · 无遥测\n与 .xmind 文件格式互通（XMind Zen / 2020+，可读 XMind 8）\n与 XMind Ltd. 无关联 · Rust + egui",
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
        if !self.recovery.is_empty() {
            let mut open = true;
            let files = self.recovery.clone();
            egui::Window::new(tr(self.lang, "autosaved_found"))
                .open(&mut open)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("检测到自动保存的文件，是否恢复？");
                    ui.add_space(6.0);
                    for p in &files {
                        ui.horizontal(|ui| {
                            ui.monospace(p.display().to_string());
                            if ui.button(tr(self.lang, "restore")).clicked() {
                                if self.ed.load(p.clone()).is_ok() {
                                    self.ed.path = None;
                                    self.ed.dirty = true;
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
                self.recovery.clear();
            }
        }
    }

    // ---------- global shortcuts / misc ----------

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
        } else if pressed(egui::Key::C) {
            self.ed.copy_selection();
        } else if pressed(egui::Key::X) {
            self.ed.cut_selection();
        } else if pressed(egui::Key::V) {
            self.ed.paste();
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

    fn autosave_tick(&mut self) {
        if self.ed.dirty && self.last_autosave.elapsed().as_secs() >= 25 {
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

fn marker_name(m: &Marker) -> String {
    match m {
        Marker::Priority(p) => format!("P{p}"),
        Marker::Task(t) => format!("进度{}%", *t as i32),
        Marker::Flag(c) => format!("{c:?}旗"),
        Marker::Star(c) => format!("{c:?}星"),
        Marker::People(c) => format!("{c:?}人"),
        Marker::Heart(_) => "心".into(),
        Marker::Face(f) => format!("{f:?}"),
        Marker::Symbol(s) => format!("{s:?}"),
    }
}

const HELP_TEXT: &str = "\
快捷键（macOS 用 ⌘，Windows/Linux 用 Ctrl）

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
  滚轮 / 触控板 平移画布；⌘+滚轮 / 双指缩放 = 缩放
  ⌘ +/-/0      放大 / 缩小 / 100%
  ⌘F 查找      Enter 下一个 · 支持替换
  ⌘Z / ⌘⇧Z     撤销 / 重做
  ⌘C / X / V   复制 / 剪切 / 粘贴子树
  ⌘A           全选主题
  ⌘S / ⌘O / ⌘N 保存 / 打开 / 新建
  ⌘P           演示模式（← → 翻页，Esc 退出）
  Esc          取消编辑 / 退出下钻 / 清除选择
  拖入 .xmind/.md/.opml/.mm 文件直接打开";

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        self.frame_update(ctx, frame);
    }

    fn save(&mut self, _storage: &mut dyn eframe::Storage) {
        let prefs = Prefs {
            lang: self.lang,
            outline: self.outline_visible,
            recent: self.recent.clone(),
            ui_dark: self.ui_dark,
        };
        prefs.save();
    }
}

// ---------- gantt ----------

struct TaskRow {
    text: String,
    start: i64,
    days: i64,
    prog: Option<f32>,
    depth: usize,
    done: bool,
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
                text: t.text.clone(),
                start: s,
                days,
                prog,
                depth,
                done: prog.map(|p| p >= 99.5).unwrap_or(false),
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

fn gantt_ui(ed: &crate::editor::Editor, day_px: &mut f32, ui: &mut egui::Ui) {
    let mut rows = Vec::new();
    collect_tasks(&ed.doc.sheet().root, &mut rows, 0);
    if rows.is_empty() {
        ui.label("这个画布没有排期数据。甘特图读的是 XMind 8 甘特视图里的「开始日期 + 工期」，没有的话先在 XMind 8 里排一下期。");
        return;
    }
    rows.sort_by_key(|r| (r.start, r.depth));
    let min_day = rows.iter().map(|r| r.start).min().unwrap_or(0);
    let max_day = rows.iter().map(|r| r.start + r.days).max().unwrap_or(1);
    let span = (max_day - min_day).max(1) as f32;

    ui.horizontal(|ui| {
        ui.label(format!("{} 个任务 · {} → {}", rows.len(), fmt_day(min_day), fmt_day(max_day)));
        ui.add(egui::Slider::new(day_px, 1.0..=20.0).text("每天像素"));
        ui.label(egui::RichText::new("绿=已完成 蓝=进行中 灰=未开始 红竖线=今天").size(11.0).weak());
    });
    ui.separator();

    let name_w = 240.0_f32;
    let row_h = 21.0_f32;
    let head = 24.0_f32;
    let text_color = ui.visuals().text_color();
    let faint = ui.visuals().faint_bg_color;

    egui::ScrollArea::both().show(ui, |ui| {
        let width = (name_w + span * *day_px + 30.0).max(420.0);
        let height = head + rows.len() as f32 * row_h + 6.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
        let p = ui.painter();

        // 月刻度
        let (mut yy, mut mm, _) = civil_from_days(min_day);
        let mut cur = days_from_civil(yy, mm, 1);
        if cur < min_day {
            mm += 1;
            if mm > 12 {
                mm = 1;
                yy += 1;
            }
            cur = days_from_civil(yy, mm, 1);
        }
        while cur <= max_day {
            let x = rect.left() + name_w + (cur - min_day) as f32 * *day_px;
            p.line_segment(
                [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
                egui::Stroke::new(1.0, ui.visuals().weak_text_color()),
            );
            let (y2, m2, _) = civil_from_days(cur);
            p.text(
                egui::pos2(x + 3.0, rect.top() + 2.0),
                egui::Align2::LEFT_TOP,
                format!("{y2}-{m2:02}"),
                egui::FontId::proportional(11.0),
                text_color,
            );
            mm += 1;
            if mm > 12 {
                mm = 1;
                yy += 1;
            }
            cur = days_from_civil(yy, mm, 1);
        }

        for (i, r) in rows.iter().enumerate() {
            let y = rect.top() + head + i as f32 * row_h;
            if i % 2 == 0 {
                p.rect_filled(
                    egui::Rect::from_min_size(egui::pos2(rect.left(), y), egui::vec2(width, row_h)),
                    0.0,
                    faint,
                );
            }
            let label = format!("{}{}", "  ".repeat(r.depth.min(8)), r.text);
            p.text(
                egui::pos2(rect.left() + 6.0, y + 4.0),
                egui::Align2::LEFT_TOP,
                truncate(&label, 30),
                egui::FontId::proportional(11.5),
                text_color,
            );
            let x0 = rect.left() + name_w + (r.start - min_day) as f32 * *day_px;
            let w = (r.days as f32 * *day_px).max(2.0);
            let bar = egui::Rect::from_min_size(egui::pos2(x0, y + 3.0), egui::vec2(w, row_h - 7.0));
            let base = if r.done {
                egui::Color32::from_rgb(110, 150, 130)
            } else {
                match r.prog {
                    Some(pg) if pg > 0.0 => egui::Color32::from_rgb(96, 148, 220),
                    Some(_) => egui::Color32::from_rgb(160, 168, 180),
                    None => egui::Color32::from_rgb(120, 160, 220),
                }
            };
            p.rect_filled(bar, 3.0, base);
            if let Some(pg) = r.prog {
                let pw = (w * pg / 100.0).clamp(0.0, w);
                if pw > 0.5 {
                    p.rect_filled(
                        egui::Rect::from_min_size(bar.min, egui::vec2(pw, bar.height())),
                        3.0,
                        egui::Color32::from_rgb(44, 104, 200),
                    );
                }
            }
            p.text(
                egui::pos2(x0 + 4.0, y + 4.0),
                egui::Align2::LEFT_TOP,
                format!("{}d", r.days),
                egui::FontId::proportional(10.0),
                egui::Color32::WHITE,
            );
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
}

pub type AppResult = XRResult<()>;
