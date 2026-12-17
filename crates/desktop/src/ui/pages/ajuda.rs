//! Static 2-column Help page (`AjudaPage`) with all 10 topics.

use crate::state::GlobalAppModel;
use crate::theme::AppPalette;
use crate::ui::widgets::{left_accent_stripe, page_pad_x};
use gpui_kit::{
    Context, CursorStyle, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

const TOPICOS: [(&str, &str); 10] = [
    (
        "Primeiros passos",
        "1. Em Configurações, clique em “Escolher janela…” e aponte o programa ou jogo (ou escreva parte do título). Deixando vazio, o app usa a janela do seu primeiro clique ao gravar.\n2. Na página Gravar, escolha um script (ou crie um em “Criar”), clique em Gravar, vá ao jogo e jogue UMA partida normalmente.\n3. Aperte a tecla de parar (F9) para terminar.\n4. Clique em Reproduzir (de preferência em loop) e deixe o programa repetir.\n\nPausar/continuar: F8. Parar: F9, ou jogue o mouse no canto superior esquerdo da tela. Mexer o mouse NÃO pausa o programa.",
    ),
    (
        "Gravar e reproduzir",
        "A gravação guarda cliques, arrastos e teclas com o tempo certo. Ao reproduzir, o programa repete tudo na mesma cadência e confere se a janela do jogo está ativa.\n\n• Velocidade: 1× é igual ao que você fez; valores maiores aceleram (pode errar em jogos sensíveis).\n• Uma vez, Repetir N vezes ou Loop: no loop há uma pausa entre as voltas.\n• F10 inicia/para a gravação e F11 reproduz, de qualquer lugar, no script marcado na página Gravar. Apertar de novo termina.\n• Se a janela ou a resolução mudou desde a gravação, aparece um aviso antes de começar.",
    ),
    (
        "Rotinas (vários scripts juntos)",
        "Cada jogo pode ter vários scripts (coletar, loja, plantar…) e uma rotina que os junta. O mouse é um só, então os scripts se revezam: um só começa quando o anterior termina.\n\n• Sequência: lista em ordem que repete, cada script com suas repetições. Entre os itens use Esperar tempo.\n• Intervalos: scripts que entram sozinhos (“loja a cada 300 s”) entre dois scripts da sequência ou durante uma espera, nunca no meio de um.\n• Se algo falhar, tudo para e o aviso aparece.",
    ),
    (
        "Atalhos de teclado",
        "Funcionam mesmo com o jogo em primeiro plano: Pausar (F8), Parar (F9), Gravar (F10) e Reproduzir (F11). Para trocar, vá em Configurações > Atalhos, clique em Mudar e aperte a nova tecla (Esc cancela). Pode ser uma tecla sozinha ou uma combinação: segure Ctrl, Alt ou Shift e aperte a tecla final (ex.: Ctrl+Shift+G). Combinações reservadas pelo Windows (como Ctrl+C) são recusadas, e duas ações não podem usar o mesmo atalho.\n\nCuidado com letras e números sozinhos: apertá-los no jogo também dispara a ação. Com Ctrl, Alt ou Shift junto o risco é bem menor.",
    ),
    (
        "Desempenho e captura",
        "Em Configurações > Geral você pode escolher o Perfil de CPU (Leve, Normal ou Rápido) para limitar quantos núcleos a visão por imagem usa e evitar queda de FPS no jogo em segundo plano.\n\nO Modo de captura (Automático, WGC ou GDI) permite usar Windows Graphics Capture sem borda amarela quando disponível, com fallback automático para GDI.",
    ),
    (
        "Sons",
        "Em Configurações > Avisos e sons: escolha o estilo (sino, gota, marimba, discreto ou um .wav seu), o volume e use Ouvir. Os sons tocam ao iniciar e terminar a gravação e a reprodução, ao fim de cada volta e na contagem; cada grupo liga e desliga separado.",
    ),
    (
        "Histórico",
        "A página Histórico mostra cada gravação, reprodução e rotina: quando terminou, quanto durou, quantas ações e como terminou. Dá para exportar em CSV (abre no Excel) ou limpar.",
    ),
    (
        "Arquivos criados",
        "• config/autoclick_gui.json — suas configurações\n• jogos/NOME/ — scripts, rotina e gravações de cada jogo (jogos/geral/ é o padrão)\n• historico/sessoes.jsonl — histórico de execuções\n• botoes/ — imagens dos botões",
    ),
    (
        "Problemas comuns",
        "• “Nada acontece ao reproduzir”: confira a janela escolhida em Configurações e deixe-a em primeiro plano.\n• Clica no lugar errado: a resolução ou a janela mudou; regrave.\n• Um atalho não responde: veja se outro programa usa a mesma tecla e troque em Configurações > Atalhos.\n• Sem som: confira o volume e se o grupo está ligado em Avisos e sons.",
    ),
    (
        "Uso responsável",
        "Muitos jogos (inclusive o Roblox) restringem automação nos termos de uso. Use por sua conta e risco, de preferência em modos e servidores em que isso seja permitido.",
    ),
];

pub struct AjudaPage {
    active_idx: usize,
}

impl AjudaPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let model = cx.global::<GlobalAppModel>().0.clone();
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self { active_idx: 0 }
    }
}

impl Render for AjudaPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vp_w = window.viewport_size().width;
        let narrow = vp_w < px(840.0);
        let model = cx.global::<GlobalAppModel>().0.clone();
        let pal = AppPalette::for_tema(model.read(cx).tema());

        let (title, body) = TOPICOS.get(self.active_idx).copied().unwrap_or(TOPICOS[0]);

        let mut nav = if narrow {
            div().w_full()
        } else {
            div().w(px(230.0)).flex_shrink_0()
        }
        .flex()
        .flex_col()
        .bg(pal.cartao)
        .border_1()
        .border_color(pal.borda);

        for (i, (t, _)) in TOPICOS.iter().enumerate() {
            let active = i == self.active_idx;
            let mut item = div()
                .id(("ajuda-topic", i))
                .relative()
                .px(px(14.0))
                .py(px(9.0))
                .text_size(px(13.0))
                .cursor(CursorStyle::PointingHand)
                .hover(move |s| s.text_color(pal.texto))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.active_idx = i;
                    cx.notify();
                }))
                .child(*t);
            if active {
                item = item
                    .bg(pal.campo)
                    .text_color(pal.texto)
                    .child(left_accent_stripe(pal));
            } else {
                item = item.text_color(pal.mudo);
            }
            nav = nav.child(item);
        }

        let mut reader = if narrow {
            div().w_full().min_w_0()
        } else {
            div().flex_1().min_w_0()
        }
        .min_h(px(200.0))
        .bg(pal.cartao)
        .border_1()
        .border_color(pal.borda)
        .px(px(22.0))
        .py(px(18.0))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .text_size(px(15.0))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(pal.acento)
                .child(title),
        );

        for para in body.split("\n\n") {
            reader = reader.child(
                div()
                    .text_size(px(13.5))
                    .line_height(gpui_kit::relative(1.55))
                    .text_color(pal.texto)
                    .child(para.to_string()),
            );
        }

        let body_grid = if narrow {
            div().flex().flex_col().gap(px(14.0))
        } else {
            div().flex().items_start().gap(px(14.0))
        }
        .w_full()
        .min_w_0()
        .child(nav)
        .child(reader);

        div()
            .w_full()
            .min_w_0()
            .px(page_pad_x(vp_w))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .text_size(px(22.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(pal.texto)
                    .child("Ajuda"),
            )
            .child(body_grid)
    }
}
