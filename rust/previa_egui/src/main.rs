use eframe::egui::{self, Color32, CornerRadius, FontId, Margin, RichText, Sense, Stroke, Vec2};

const BG: Color32 = Color32::from_rgb(0x0f, 0x13, 0x1a);
const SIDE: Color32 = Color32::from_rgb(0x0a, 0x0d, 0x12);
const CARD: Color32 = Color32::from_rgb(0x17, 0x1c, 0x26);
const BORDER: Color32 = Color32::from_rgb(0x2a, 0x32, 0x42);
const TEXT: Color32 = Color32::from_rgb(0xe8, 0xec, 0xf4);
const MUTED: Color32 = Color32::from_rgb(0x8b, 0x95, 0xa9);
const ACCENT: Color32 = Color32::from_rgb(0x5b, 0x8c, 0xff);
const DANGER: Color32 = Color32::from_rgb(0xf8, 0x71, 0x71);
const SEL: Color32 = Color32::from_rgb(0x26, 0x34, 0x4f);
const HOVER: Color32 = Color32::from_rgb(0x1d, 0x24, 0x31);
const LOG: Color32 = Color32::from_rgb(0x0b, 0x0e, 0x14);

struct App {
    pagina: usize,
    repetir: usize,
    script: usize,
}

fn tema(ctx: &egui::Context) {
    let mut fontes = egui::FontDefinitions::default();
    fontes.font_data.insert(
        "simbolos".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!("../fontes/simbolos.ttf"))),
    );
    for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fontes.families.entry(fam).or_default().push("simbolos".into());
    }
    ctx.set_fonts(fontes);
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.extreme_bg_color = LOG;
    v.override_text_color = Some(TEXT);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    for w in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(6);
    }
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0x1d, 0x24, 0x31);
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x26, 0x2e, 0x3f);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    v.selection.bg_fill = SEL;
    ctx.set_visuals(v);
    let mut s = (*ctx.style()).clone();
    s.spacing.item_spacing = Vec2::new(8.0, 8.0);
    s.spacing.button_padding = Vec2::new(14.0, 7.0);
    ctx.set_style(s);
}

fn botao_grande(ui: &mut egui::Ui, texto: &str, cor: Color32, fundo_texto: Color32) -> egui::Response {
    let b = egui::Button::new(RichText::new(texto).strong().size(15.0).color(fundo_texto))
        .fill(cor)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(8))
        .min_size(Vec2::new(0.0, 40.0));
    ui.add(b)
}

fn botao(ui: &mut egui::Ui, texto: &str) -> egui::Response {
    ui.add(egui::Button::new(texto))
}

fn menu_item(ui: &mut egui::Ui, texto: &str, ativo: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::click());
    let p = ui.painter();
    if ativo {
        p.rect_filled(rect, 0.0, SEL);
        p.rect_filled(
            egui::Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())),
            0.0,
            ACCENT,
        );
    } else if resp.hovered() {
        p.rect_filled(rect, 0.0, HOVER);
    }
    p.text(
        rect.left_center() + Vec2::new(20.0, 0.0),
        egui::Align2::LEFT_CENTER,
        texto,
        FontId::proportional(13.5),
        if ativo { TEXT } else { MUTED },
    );
    resp
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        egui::SidePanel::left("menu")
            .exact_width(204.0)
            .resizable(false)
            .frame(egui::Frame::NONE.fill(SIDE))
            .show(ctx, |ui| {
                ui.add_space(20.0);
                ui.horizontal(|ui| {
                    ui.add_space(20.0);
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
                    ui.painter().rect_filled(r, 8.0, Color32::from_rgb(0x1f, 0x7a, 0x8c));
                    ui.painter().circle_stroke(r.center(), 11.0, Stroke::new(2.0, Color32::WHITE));
                    ui.painter().circle_filled(r.center(), 3.0, Color32::WHITE);
                    ui.label(RichText::new("Autoclick").size(13.0));
                });
                ui.add_space(22.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, n) in ["Gravar", "Rotinas", "Automático", "Botões", "Histórico", "Configurações", "Ajuda"]
                    .iter()
                    .enumerate()
                {
                    if menu_item(ui, n, self.pagina == i).clicked() {
                        self.pagina = i;
                    }
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        ui.label(RichText::new("versão 1.0.0").size(11.0).color(MUTED));
                    });
                    ui.add_space(6.0);
                    for l in ["F11  reproduzir / parar", "F10  gravar / parar", "F9  parar", "F8  pausar / continuar"] {
                        ui.horizontal(|ui| {
                            ui.add_space(20.0);
                            ui.label(RichText::new(l).size(11.0).color(MUTED));
                        });
                    }
                });
            });

        egui::TopBottomPanel::bottom("console")
            .exact_height(190.0)
            .frame(egui::Frame::NONE.fill(BG).inner_margin(Margin::symmetric(24, 10)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Mensagens").size(12.5).color(MUTED));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        botao(ui, "Limpar");
                        botao(ui, "Copiar");
                        ui.add_enabled(false, egui::Button::new("Enviar Enter"));
                        botao(ui, "Som por volta: desligado");
                    });
                });
                egui::Frame::NONE
                    .fill(LOG)
                    .stroke(Stroke::new(1.0, BORDER))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        ui.label(RichText::new("Pronto.").monospace().size(12.0).color(MUTED));
                    });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG).inner_margin(Margin::symmetric(24, 14)))
            .show(ctx, |ui| {
                // cabeçalho
                ui.horizontal(|ui| {
                    botao(ui, "Jogo: Meu jogo  ▾");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        for t in ["Parar", "Pausar", "Parado"] {
                            ui.add_enabled(false, egui::Button::new(t).min_size(Vec2::new(100.0, 0.0)));
                        }
                    });
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Gravar").size(13.0).color(MUTED));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        botao_grande(ui, "▶  Reproduzir", ACCENT, Color32::WHITE);
                        let nomes = ["Uma vez", "Repetir N vezes", "Em loop"];
                        egui::ComboBox::from_id_salt("rep")
                            .width(120.0)
                            .selected_text(nomes[self.repetir])
                            .show_ui(ui, |ui| {
                                for (i, n) in nomes.iter().enumerate() {
                                    ui.selectable_value(&mut self.repetir, i, *n);
                                }
                            });
                    });
                });

                // cartão de gravação
                egui::Frame::NONE
                    .fill(CARD)
                    .stroke(Stroke::new(1.0, BORDER))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(16))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            botao_grande(ui, "●  Gravar", DANGER, Color32::from_rgb(0x2a, 0x08, 0x08));
                            ui.add_space(8.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 3.0;
                                ui.label(RichText::new("Gravando em: principal").strong().size(13.0));
                                ui.label(
                                    RichText::new("Aperte F9 para terminar. Já tem gravação neste nome?\nPedimos confirmação antes de substituir.")
                                        .size(11.5)
                                        .color(MUTED),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let nomes = ["principal", "+ Novo script…"];
                                egui::ComboBox::from_id_salt("scr")
                                    .width(130.0)
                                    .selected_text(nomes[self.script])
                                    .show_ui(ui, |ui| {
                                        for (i, n) in nomes.iter().enumerate() {
                                            ui.selectable_value(&mut self.script, i, *n);
                                        }
                                    });
                            });
                        });
                    });

                ui.add_space(6.0);
                ui.label(RichText::new("Seus scripts").size(12.0).color(MUTED));
                egui::Frame::NONE
                    .fill(CARD)
                    .stroke(Stroke::new(1.0, BORDER))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(14, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("principal").strong().size(13.0));
                            ui.label(RichText::new("3 eventos · 6 s").size(12.0).color(MUTED));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.menu_button("⋯", |ui| {
                                    for t in ["Usar para gravar", "Duplicar", "Renomear", "Apagar"] {
                                        let _ = ui.button(t);
                                    }
                                });
                                botao(ui, "Editar");
                            });
                        });
                    });

                // caixa tracejada
                let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::click());
                let cor = if resp.hovered() { ACCENT } else { BORDER };
                let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
                for w in pts.windows(2) {
                    ui.painter().extend(egui::Shape::dashed_line(&[w[0], w[1]], Stroke::new(1.0, cor), 4.0, 3.0));
                }
                ui.painter().text(
                    r.left_center() + Vec2::new(14.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    "+  Importar arquivo .json",
                    FontId::proportional(12.5),
                    MUTED,
                );
            });
    }
}

fn main() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1220.0, 820.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Autoclick",
        opts,
        Box::new(|cc| {
            tema(&cc.egui_ctx);
            Ok(Box::new(App { pagina: 0, repetir: 0, script: 0 }))
        }),
    )
}
