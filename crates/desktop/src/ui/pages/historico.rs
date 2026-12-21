//! History page (`HistoricoPage`) with 5 KPI tiles, 7-day bar chart, sessions table, and CSV export.

use crate::dialogs::{ensure_utf8_bom, save_csv_dialog_sync};
use crate::state::GlobalAppModel;
use crate::theme::AppPalette;
use crate::ui::widgets::{BtnSize, BtnVariant, btn, is_kpi_compact};
use autoclick_application::history_service::{clear_all, export_csv, get_history};
use autoclick_domain::history::HistoryAggregate;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, FontFeatures, IntoElement, ParentElement as _, Render, Styled as _, Window, div, px,
};
use serde_json::{Map, Value};
use std::sync::{Arc, LazyLock};

fn tabular_nums() -> FontFeatures {
    static TNUM: LazyLock<Arc<Vec<(String, u32)>>> =
        LazyLock::new(|| Arc::new(vec![("tnum".to_string(), 1)]));
    FontFeatures(TNUM.clone())
}

#[must_use]
pub fn fmt_pt_br(n: i64) -> String {
    let neg = n < 0;
    let s = n.abs().to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    let rev: String = out.chars().rev().collect();
    if neg { format!("-{rev}") } else { rev }
}

#[must_use]
pub fn fmt_duracao(seg: f64) -> String {
    let s = seg.max(0.0).round() as u64;
    let hh = s / 3600;
    let mm = (s % 3600) / 60;
    let ss = s % 60;
    if hh > 0 {
        format!("{hh} h {mm:02} min")
    } else if mm > 0 {
        format!("{mm} min {ss:02} s")
    } else {
        format!("{ss} s")
    }
}

#[must_use]
pub fn fmt_day_dd_mm(d: &str) -> String {
    if d.len() >= 10 && d.as_bytes()[4] == b'-' {
        format!("{}/{}", &d[8..10], &d[5..7])
    } else if d.len() >= 5 {
        format!("{}/{}", &d[3..5], &d[0..2])
    } else {
        d.to_string()
    }
}

fn fmt_quando(iso: Option<&str>) -> String {
    let t = iso.unwrap_or("");
    if t.len() >= 16 {
        format!("{}/{} {}", &t[8..10], &t[5..7], &t[11..16])
    } else {
        "–".into()
    }
}

fn fmt_modo(m: &str) -> &str {
    match m {
        "gravar" => "Gravar",
        "reproduzir" => "Reproduzir",
        "rotina" => "Rotina",
        "imagem" => "Imagem",
        "texto" => "Texto",
        "auto" | "automatico" => "Automático",
        "" => "–",
        other => other,
    }
}

fn fmt_motivo(m: &str) -> String {
    match m {
        "concluído" | "concluido" => "Concluída".into(),
        "parado" => "Parada por você".into(),
        "encerrado" => "Encerrada".into(),
        "" => String::new(),
        other if other.starts_with("erro") => format!("Erro{}", &other[4..]),
        other => other.to_string(),
    }
}

pub struct HistoricoPage {
    agregado: HistoryAggregate,
    sessoes: Vec<Map<String, Value>>,
    confirming_clear: bool,
    aviso: String,
    last_tab_seq: u64,
    last_finished_seq: u64,
}

impl HistoricoPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let model = cx.global::<GlobalAppModel>().0.clone();
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            agregado: HistoryAggregate {
                sessoes: 0,
                acoes: 0,
                partidas: 0,
                falhas: 0,
                segundos: 0.0,
                por_dia: Vec::new(),
            },
            sessoes: Vec::new(),
            confirming_clear: false,
            aviso: String::new(),
            last_tab_seq: u64::MAX,
            last_finished_seq: u64::MAX,
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.confirming_clear = false;
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        let ov = get_history(&ctx, 7);
        self.agregado = ov.agregado;
        self.sessoes = ov.sessoes;
    }

    fn export_csv_action(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this_weak, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { save_csv_dialog_sync("historico.csv") })
                .await;
            let Some(path) = picked else {
                return;
            };
            let _ = this_weak.update(cx, |this, cx| {
                let model = cx.global::<GlobalAppModel>().0.clone();
                let ctx = model.read(cx).ctx.clone();
                match export_csv(&ctx, &path) {
                    Ok(_) => {
                        ensure_utf8_bom(&path);
                        this.aviso = format!("Exportado para {}", path.display());
                        cx.notify();
                    }
                    Err(e) => {
                        model.update(cx, |m, cx| {
                            m.add_log(&e);
                            cx.notify();
                        });
                    }
                }
            });
        })
        .detach();
    }
}

impl Render for HistoricoPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vp_w = window.viewport_size().width;
        let kpi_compact = is_kpi_compact(vp_w);
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (pal, tab_seq, fin_seq) = {
            let m = model.read(cx);
            (
                AppPalette::for_tema(m.tema()),
                m.tab_visit_seq,
                m.last_finished_seq,
            )
        };

        if tab_seq != self.last_tab_seq {
            self.last_tab_seq = tab_seq;
            self.last_finished_seq = fin_seq;
            self.aviso.clear();
            self.confirming_clear = false;
            self.refresh(cx);
        } else if fin_seq != self.last_finished_seq && !self.confirming_clear {
            self.last_finished_seq = fin_seq;
            self.refresh(cx);
        }

        let kpis = [
            (fmt_pt_br(self.agregado.sessoes), "Sessões"),
            (fmt_pt_br(self.agregado.acoes), "Ações"),
            (fmt_pt_br(self.agregado.partidas), "Partidas"),
            (fmt_duracao(self.agregado.segundos), "Tempo ativo"),
            (fmt_pt_br(self.agregado.falhas), "Falhas"),
        ];
        let kpi_tile = |(val, label): (String, &'static str)| {
            div()
                .flex_1()
                .min_w_0()
                .bg(pal.cartao)
                .border_1()
                .border_color(pal.borda)
                .px(px(14.0))
                .py(px(12.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(20.0))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(pal.texto)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(val),
                )
                .child(div().text_size(px(12.0)).text_color(pal.mudo).child(label))
        };
        let kpi_block = if kpi_compact {
            let mut it = kpis.into_iter();
            let row1 = div()
                .w_full()
                .flex()
                .gap(px(10.0))
                .child(kpi_tile(it.next().unwrap()))
                .child(kpi_tile(it.next().unwrap()))
                .child(kpi_tile(it.next().unwrap()));
            let row2 = div()
                .w_full()
                .flex()
                .gap(px(10.0))
                .child(kpi_tile(it.next().unwrap()))
                .child(kpi_tile(it.next().unwrap()))
                .child(div().flex_1().min_w_0());
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(row1)
                .child(row2)
        } else {
            let mut row = div().w_full().flex().gap(px(10.0));
            for kpi in kpis {
                row = row.child(kpi_tile(kpi));
            }
            row
        };

        let mut page = div()
            .w_full()
            .min_w_0()
            .px(px(32.0))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .text_size(px(22.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(pal.texto)
                    .child("Histórico"),
            )
            .child(kpi_block);

        {
            let max_day = self
                .agregado
                .por_dia
                .iter()
                .map(|(_, q)| *q)
                .max()
                .unwrap_or(1)
                .max(1);
            let mut bars = div()
                .h(px(116.0))
                .pt(px(6.0))
                .flex()
                .items_end()
                .gap(px(14.0));
            for (dia, qtd) in &self.agregado.por_dia {
                let h = (((*qtd as f64 / max_day as f64) * 80.0).round() as f32).max(2.0);
                bars = bars.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_end()
                        .gap(px(4.0))
                        .child(
                            div()
                                .min_h(px(13.0))
                                .text_size(px(11.0))
                                .text_color(pal.texto)
                                .whitespace_nowrap()
                                .child(if *qtd > 0 {
                                    fmt_pt_br(*qtd)
                                } else {
                                    String::new()
                                }),
                        )
                        .child(div().w_full().h(px(h)).bg(pal.acento))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(pal.mudo)
                                .whitespace_nowrap()
                                .child(fmt_day_dd_mm(dia)),
                        ),
                );
            }
            page = page.child(
                div()
                    .w_full()
                    .min_w_0()
                    .bg(pal.cartao)
                    .border_1()
                    .border_color(pal.borda)
                    .px(px(20.0))
                    .py(px(18.0))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .mb(px(4.0))
                            .text_size(px(14.0))
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .text_color(pal.texto)
                            .child("Ações por dia"),
                    )
                    .child(
                        div()
                            .mb(px(6.0))
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child("Últimos 7 dias (cliques e arrastos)."),
                    )
                    .child(bars),
            );
        }

        if self.sessoes.is_empty() {
            page = page.child(
                div()
                    .w_full()
                    .min_w_0()
                    .bg(pal.cartao)
                    .border_1()
                    .border_color(pal.borda)
                    .p(px(28.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .my(px(12.0))
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .text_center()
                            .child(
                                "Ainda não há sessões. Grave ou reproduza algo e ela aparece aqui.",
                            ),
                    ),
            );
        } else {
            let mut tbl = div().min_w_full().flex().flex_col().child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(20.0))
                    .px(px(10.0))
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(pal.borda)
                    .text_size(px(12.0))
                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                    .text_color(pal.mudo)
                    .child(
                        div()
                            .w(px(95.0))
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .child("Terminou"),
                    )
                    .child(
                        div()
                            .w(px(88.0))
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .child("Função"),
                    )
                    .child(
                        div()
                            .w(px(84.0))
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .child("Duração"),
                    )
                    .child(
                        div()
                            .w(px(62.0))
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .text_right()
                            .font_features(tabular_nums())
                            .child("Ações"),
                    )
                    .child(
                        div()
                            .w(px(68.0))
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .text_right()
                            .font_features(tabular_nums())
                            .child("Partidas"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(120.0))
                            .whitespace_nowrap()
                            .child("Como terminou"),
                    ),
            );

            for (idx, s) in self.sessoes.iter().enumerate() {
                let quando = fmt_quando(
                    s.get("fim")
                        .and_then(Value::as_str)
                        .or_else(|| s.get("inicio").and_then(Value::as_str)),
                );
                let modo = fmt_modo(s.get("modo").and_then(Value::as_str).unwrap_or(""));
                let dur = fmt_duracao(s.get("duracao_seg").and_then(Value::as_f64).unwrap_or(0.0));
                let acoes = fmt_pt_br(s.get("total_acoes").and_then(Value::as_i64).unwrap_or(0));
                let part = fmt_pt_br(s.get("partidas").and_then(Value::as_i64).unwrap_or(0));
                let mot = fmt_motivo(s.get("motivo").and_then(Value::as_str).unwrap_or(""));
                tbl = tbl.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(20.0))
                        .px(px(10.0))
                        .py(px(9.0))
                        .when(idx > 0, |d| d.border_t_1().border_color(pal.linha))
                        .text_size(px(13.0))
                        .child(
                            div()
                                .w(px(95.0))
                                .flex_shrink_0()
                                .whitespace_nowrap()
                                .text_color(pal.texto)
                                .child(quando),
                        )
                        .child(
                            div()
                                .w(px(88.0))
                                .flex_shrink_0()
                                .whitespace_nowrap()
                                .text_color(pal.texto)
                                .child(modo.to_string()),
                        )
                        .child(
                            div()
                                .w(px(84.0))
                                .flex_shrink_0()
                                .whitespace_nowrap()
                                .text_color(pal.texto)
                                .child(dur),
                        )
                        .child(
                            div()
                                .w(px(62.0))
                                .flex_shrink_0()
                                .whitespace_nowrap()
                                .text_right()
                                .font_features(tabular_nums())
                                .text_color(pal.texto)
                                .child(acoes),
                        )
                        .child(
                            div()
                                .w(px(68.0))
                                .flex_shrink_0()
                                .whitespace_nowrap()
                                .text_right()
                                .font_features(tabular_nums())
                                .text_color(pal.texto)
                                .child(part),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(120.0))
                                .whitespace_nowrap()
                                .text_color(pal.texto)
                                .child(mot),
                        ),
                );
            }
            page = page.child(
                div()
                    .w_full()
                    .min_w_0()
                    .bg(pal.cartao)
                    .border_1()
                    .border_color(pal.borda)
                    .px(px(8.0))
                    .py(px(6.0))
                    .overflow_hidden()
                    .child(div().w_full().min_w_0().overflow_x_scrollbar().child(tbl)),
            );
        }

        let mut actions = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .child(
                btn(
                    "hist-refresh",
                    "Atualizar",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.aviso.clear();
                    this.confirming_clear = false;
                    this.refresh(cx);
                    cx.notify();
                })),
            )
            .child(
                btn(
                    "hist-export",
                    "Exportar CSV…",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.confirming_clear = false;
                    this.export_csv_action(cx);
                })),
            );

        if self.confirming_clear {
            actions = actions
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(pal.mudo)
                        .child("Apagar todas as sessões?"),
                )
                .child(
                    btn(
                        "hist-clear-yes",
                        "Apagar",
                        BtnVariant::Danger,
                        BtnSize::Normal,
                        false,
                        pal,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        let model = cx.global::<GlobalAppModel>().0.clone();
                        let ctx = model.read(cx).ctx.clone();
                        match clear_all(&ctx) {
                            Ok(()) => {
                                this.confirming_clear = false;
                                this.aviso = "Histórico apagado.".into();
                                this.refresh(cx);
                            }
                            Err(e) => model.update(cx, |m, cx| {
                                m.add_log(&e);
                                cx.notify();
                            }),
                        }
                        cx.notify();
                    })),
                )
                .child(
                    btn(
                        "hist-clear-no",
                        "Cancelar",
                        BtnVariant::Default,
                        BtnSize::Normal,
                        false,
                        pal,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.confirming_clear = false;
                        cx.notify();
                    })),
                );
        } else {
            actions = actions.child(
                btn(
                    "hist-clear",
                    "Limpar histórico",
                    BtnVariant::Subtle,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.confirming_clear = true;
                    cx.notify();
                })),
            );
        }
        if !self.aviso.is_empty() {
            actions = actions.child(
                div()
                    .min_w_0()
                    .text_size(px(12.0))
                    .text_color(pal.mudo)
                    .child(self.aviso.clone()),
            );
        }

        page.child(actions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn historico_formatters_work() {
        assert_eq!(fmt_pt_br(0), "0");
        assert_eq!(fmt_pt_br(1_234_567), "1.234.567");
        assert_eq!(fmt_pt_br(-1000), "-1.000");

        assert_eq!(fmt_duracao(45.0), "45 s");
        assert_eq!(fmt_duracao(125.0), "2 min 05 s");
        assert_eq!(fmt_duracao(3660.0), "1 h 01 min");

        assert_eq!(fmt_day_dd_mm("2026-12-17"), "17/12");
        assert_eq!(fmt_day_dd_mm("abc"), "abc");

        assert_eq!(fmt_motivo(""), "");
        assert_eq!(fmt_motivo("concluído"), "Concluída");
        assert_eq!(fmt_motivo("parado"), "Parada por você");
        assert_eq!(fmt_motivo("encerrado"), "Encerrada");
        assert_eq!(fmt_motivo("erro: teste"), "Erro: teste");
    }
}
