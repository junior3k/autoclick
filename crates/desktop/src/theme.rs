//! Dark and light color palettes matching `ui/src/css/tema.css` and syncing `gpui-component` Theme.

use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::{App, BoxShadow, Hsla, point, px, rgb, rgba};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemaId {
    Escuro,
    Claro,
}

impl TemaId {
    #[must_use]
    pub fn from_config(val: Option<&str>) -> Self {
        if val == Some("claro") {
            Self::Claro
        } else {
            Self::Escuro
        }
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Escuro => "escuro",
            Self::Claro => "claro",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AppPalette {
    pub bg: Hsla,
    pub lateral: Hsla,
    pub topo: Hsla,
    pub cartao: Hsla,
    pub campo: Hsla,
    pub borda: Hsla,
    pub linha: Hsla,
    pub botao: Hsla,
    pub texto: Hsla,
    pub suave: Hsla,
    pub mudo: Hsla,
    pub acento: Hsla,
    pub sobre_acento: Hsla,
    pub gravar: Hsla,
    pub sobre_gravar: Hsla,
    pub perigo_fundo: Hsla,
    pub perigo_texto: Hsla,
    pub ok: Hsla,
    pub aviso: Hsla,
    pub ponto: Hsla,
    pub shadow_color: Hsla,
}

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

impl AppPalette {
    #[must_use]
    pub fn for_tema(tema: TemaId) -> Self {
        match tema {
            TemaId::Escuro => Self {
                bg: c(0x0e1218),
                lateral: c(0x0a0d12),
                topo: c(0x0c1017),
                cartao: c(0x161c26),
                campo: c(0x161c26),
                borda: c(0x242c3a),
                linha: c(0x1d2432),
                botao: c(0x232b3a),
                texto: c(0xe8ebf2),
                suave: c(0xb9c1d1),
                mudo: c(0x8e98ab),
                acento: c(0x5b8cff),
                sobre_acento: c(0x07101f),
                gravar: c(0xff5a5f),
                sobre_gravar: c(0xffffff),
                perigo_fundo: c(0x3a2326),
                perigo_texto: c(0xff9a9a),
                ok: c(0x3ecf8e),
                aviso: c(0xf2b441),
                ponto: c(0x7c869a),
                shadow_color: rgba(0x0000_0073).into(),
            },
            TemaId::Claro => Self {
                bg: c(0xf1f4f9),
                lateral: c(0xffffff),
                topo: c(0xffffff),
                cartao: c(0xffffff),
                campo: c(0xffffff),
                borda: c(0xd6dce8),
                linha: c(0xe3e8f1),
                botao: c(0xe6ebf5),
                texto: c(0x1b2130),
                suave: c(0x3d465c),
                mudo: c(0x667089),
                acento: c(0x3b6cf6),
                sobre_acento: c(0xffffff),
                gravar: c(0xe5484d),
                sobre_gravar: c(0xffffff),
                perigo_fundo: c(0xfde8e9),
                perigo_texto: c(0xb3262b),
                ok: c(0x12a36b),
                aviso: c(0xb97d00),
                ponto: c(0x9aa5ba),
                shadow_color: rgba(0x141e_3c2e).into(),
            },
        }
    }

    #[must_use]
    pub fn menu_shadow(self) -> Vec<BoxShadow> {
        vec![BoxShadow {
            color: self.shadow_color,
            offset: point(px(0.0), px(10.0)),
            blur_radius: px(30.0),
            spread_radius: px(0.0),
            inset: false,
        }]
    }

    #[must_use]
    pub fn modal_shadow() -> Vec<BoxShadow> {
        vec![BoxShadow {
            color: rgba(0x0000_0066).into(),
            offset: point(px(0.0), px(12.0)),
            blur_radius: px(40.0),
            spread_radius: px(0.0),
            inset: false,
        }]
    }
}

pub fn apply_theme(cx: &mut App, tema: TemaId) {
    let mode = match tema {
        TemaId::Escuro => ThemeMode::Dark,
        TemaId::Claro => ThemeMode::Light,
    };
    Theme::change(mode, None, cx);
    let pal = AppPalette::for_tema(tema);
    Theme::update(cx, |theme| {
        theme.font_family = "Inter".into();
        theme.mono_font_family = "Consolas".into();
        theme.font_size = px(13.0);
        theme.mono_font_size = px(12.0);
        theme.radius = px(0.0);

        theme.colors.background = pal.bg;
        theme.colors.foreground = pal.texto;
        theme.colors.border = pal.borda;
        theme.colors.input = pal.borda;
        theme.colors.primary = pal.acento;
        theme.colors.primary_foreground = pal.sobre_acento;
        theme.colors.primary_hover = opaque_hover(pal.acento);
        theme.colors.primary_active = pal.acento;
        theme.colors.secondary = pal.botao;
        theme.colors.secondary_foreground = pal.texto;
        theme.colors.secondary_hover = opaque_hover(pal.botao);
        theme.colors.muted = pal.campo;
        theme.colors.muted_foreground = pal.mudo;
        theme.colors.accent = pal.cartao;
        theme.colors.accent_foreground = pal.texto;
        theme.colors.danger = pal.perigo_fundo;
        theme.colors.danger_foreground = pal.perigo_texto;
        theme.colors.popover = pal.cartao;
        theme.colors.popover_foreground = pal.texto;
        theme.colors.list = pal.cartao;
        theme.colors.list_hover = pal.botao;
        theme.colors.list_active = pal.cartao;
        theme.colors.list_active_border = pal.acento;
        theme.colors.caret = pal.acento;
        theme.colors.ring = pal.acento;
        theme.colors.selection = pal.acento.opacity(0.28);
        theme.colors.scrollbar = gpui_kit::transparent_black();
        theme.colors.scrollbar_thumb = pal.botao;
        theme.colors.scrollbar_thumb_hover = pal.mudo;
        theme.colors.switch = pal.borda;
        theme.colors.switch_thumb = pal.texto;
    });
}

#[must_use]
pub fn opaque_hover(color: Hsla) -> Hsla {
    let c = gpui_kit::Rgba::from(color);
    gpui_kit::Rgba {
        r: (c.r * 1.12).min(1.0),
        g: (c.g * 1.12).min(1.0),
        b: (c.b * 1.12).min(1.0),
        a: 1.0,
    }
    .into()
}

#[must_use]
pub fn opaque_blend(fg: Hsla, bg: Hsla, alpha: f32) -> Hsla {
    let a = alpha.clamp(0.0, 1.0);
    let f = gpui_kit::Rgba::from(fg);
    let b = gpui_kit::Rgba::from(bg);
    let mixed = gpui_kit::Rgba {
        r: f.r * a + b.r * (1.0 - a),
        g: f.g * a + b.g * (1.0 - a),
        b: f.b * a + b.b * (1.0 - a),
        a: 1.0,
    };
    mixed.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_and_light_palettes_differ() {
        let dark = AppPalette::for_tema(TemaId::Escuro);
        let light = AppPalette::for_tema(TemaId::Claro);
        assert_ne!(dark.bg, light.bg);
        assert_ne!(dark.texto, light.texto);
        assert!(dark.bg.l < 0.2);
        assert!(light.bg.l > 0.8);
    }

    #[test]
    fn opaque_helpers_always_return_full_alpha() {
        for tema in [TemaId::Escuro, TemaId::Claro] {
            let pal = AppPalette::for_tema(tema);
            let h = opaque_hover(pal.botao);
            assert!((h.a - 1.0).abs() < 1e-6);
            let b = opaque_blend(pal.acento, pal.cartao, 0.16);
            assert!((b.a - 1.0).abs() < 1e-6);
            let d = opaque_blend(pal.texto, pal.botao, 0.45);
            assert!((d.a - 1.0).abs() < 1e-6);
        }
    }
}
