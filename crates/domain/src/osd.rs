//! On-Screen Display (OSD) settings schema, defaults, and display helpers.

use crate::config::{get_bool, get_number, get_text};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OsdFormat {
    #[default]
    HudAvisos,
    Hud,
    Avisos,
    HudDeteccao,
    Completo,
}

impl OsdFormat {
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "hud" => Self::Hud,
            "avisos" => Self::Avisos,
            "hud_deteccao" => Self::HudDeteccao,
            "completo" => Self::Completo,
            _ => Self::HudAvisos,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HudAvisos => "hud_avisos",
            Self::Hud => "hud",
            Self::Avisos => "avisos",
            Self::HudDeteccao => "hud_deteccao",
            Self::Completo => "completo",
        }
    }

    #[must_use]
    pub const fn has_hud(self) -> bool {
        !matches!(self, Self::Avisos)
    }

    #[must_use]
    pub const fn has_toasts(self) -> bool {
        matches!(self, Self::HudAvisos | Self::Avisos | Self::Completo)
    }

    #[must_use]
    pub const fn has_detection(self) -> bool {
        matches!(self, Self::HudDeteccao | Self::Completo)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OsdDensity {
    #[default]
    Pilula,
    Cartao,
}

impl OsdDensity {
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "cartao" => Self::Cartao,
            _ => Self::Pilula,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pilula => "pilula",
            Self::Cartao => "cartao",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OsdTheme {
    #[default]
    App,
    Escuro,
    Claro,
}

impl OsdTheme {
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "escuro" => Self::Escuro,
            "claro" => Self::Claro,
            _ => Self::App,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::Escuro => "escuro",
            Self::Claro => "claro",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OsdVisibility {
    #[default]
    Sempre,
    Executando,
    SegundoPlano,
}

impl OsdVisibility {
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "executando" => Self::Executando,
            "segundo_plano" => Self::SegundoPlano,
            _ => Self::Sempre,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sempre => "sempre",
            Self::Executando => "executando",
            Self::SegundoPlano => "segundo_plano",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OsdSettings {
    pub ativo: bool,
    pub modo: OsdFormat,
    pub visibilidade: OsdVisibility,
    pub mostrar_estado: bool,
    pub mostrar_metricas: bool,
    pub mostrar_atalhos: bool,
    pub mostrar_jogo: bool,
    pub mostrar_coordenadas: bool,
    pub densidade: OsdDensity,
    pub tema: OsdTheme,
    pub opacidade: u8,
    pub destravado: bool,
    pub x: i64,
    pub y: i64,
}

impl Default for OsdSettings {
    fn default() -> Self {
        Self {
            ativo: true,
            modo: OsdFormat::HudAvisos,
            visibilidade: OsdVisibility::Sempre,
            mostrar_estado: true,
            mostrar_metricas: true,
            mostrar_atalhos: true,
            mostrar_jogo: true,
            mostrar_coordenadas: false,
            densidade: OsdDensity::Pilula,
            tema: OsdTheme::App,
            opacidade: 88,
            destravado: false,
            x: 16,
            y: 16,
        }
    }
}

impl OsdSettings {
    #[must_use]
    pub fn from_config(cfg: &Map<String, Value>) -> Self {
        let opacidade = get_number(cfg, "osd_opacidade", 88.0)
            .round()
            .clamp(45.0, 100.0) as u8;
        let x = get_number(cfg, "osd_x", 16.0).round() as i64;
        let y = get_number(cfg, "osd_y", 16.0).round() as i64;
        Self {
            ativo: get_bool(cfg, "osd_ativo", true),
            modo: OsdFormat::parse(get_text(cfg, "osd_modo", "hud_avisos")),
            visibilidade: OsdVisibility::parse(get_text(cfg, "osd_visibilidade", "sempre")),
            mostrar_estado: get_bool(cfg, "osd_estado", true),
            mostrar_metricas: get_bool(cfg, "osd_metricas", true),
            mostrar_atalhos: get_bool(cfg, "osd_atalhos", true),
            mostrar_jogo: get_bool(cfg, "osd_jogo", true),
            mostrar_coordenadas: get_bool(cfg, "osd_coordenadas", false),
            densidade: OsdDensity::parse(get_text(cfg, "osd_densidade", "pilula")),
            tema: OsdTheme::parse(get_text(cfg, "osd_tema", "app")),
            opacidade,
            destravado: get_bool(cfg, "osd_destravado", false),
            x,
            y,
        }
    }

    #[must_use]
    pub const fn needs_mouse_coords(&self) -> bool {
        self.ativo && self.mostrar_coordenadas && self.modo.has_hud()
    }

    #[must_use]
    pub const fn wants_detection_overlay(&self) -> bool {
        self.ativo && self.modo.has_detection()
    }

    #[must_use]
    pub fn resolved_dark(&self, app_tema: &str) -> bool {
        match self.tema {
            OsdTheme::Escuro => true,
            OsdTheme::Claro => false,
            OsdTheme::App => app_tema != "claro",
        }
    }

    #[must_use]
    pub fn format_elapsed(seconds: f64) -> String {
        let total = if seconds.is_finite() && seconds > 0.0 {
            seconds.floor() as u64
        } else {
            0
        };
        let hh = total / 3600;
        let mm = (total % 3600) / 60;
        let ss = total % 60;
        if hh > 0 {
            format!("{hh:02}:{mm:02}:{ss:02}")
        } else {
            format!("{mm:02}:{ss:02}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defaults_enable_osd_always_with_hud_and_toasts() {
        let d = OsdSettings::default();
        assert!(d.ativo);
        assert_eq!(d.modo, OsdFormat::HudAvisos);
        assert_eq!(d.visibilidade, OsdVisibility::Sempre);
        assert_eq!(d.densidade, OsdDensity::Pilula);
        assert_eq!(d.tema, OsdTheme::App);
        assert_eq!(d.opacidade, 88);
        assert!(!d.destravado);
        assert!(d.mostrar_estado);
        assert!(d.mostrar_metricas);
        assert!(d.mostrar_atalhos);
        assert!(d.mostrar_jogo);
        assert!(!d.mostrar_coordenadas);
        assert_eq!((d.x, d.y), (16, 16));
    }

    #[test]
    fn format_parsing_and_capabilities() {
        let cases = [
            ("hud_avisos", OsdFormat::HudAvisos, true, true, false),
            ("hud", OsdFormat::Hud, true, false, false),
            ("avisos", OsdFormat::Avisos, false, true, false),
            ("hud_deteccao", OsdFormat::HudDeteccao, true, false, true),
            ("completo", OsdFormat::Completo, true, true, true),
            ("desconhecido", OsdFormat::HudAvisos, true, true, false),
        ];
        for (raw, expected, hud, toast, det) in cases {
            let parsed = OsdFormat::parse(raw);
            assert_eq!(parsed, expected);
            assert_eq!(parsed.has_hud(), hud);
            assert_eq!(parsed.has_toasts(), toast);
            assert_eq!(parsed.has_detection(), det);
        }
    }

    #[test]
    fn coords_detection_and_theme_resolution() {
        let mut s = OsdSettings::default();
        assert!(!s.needs_mouse_coords());
        assert!(!s.wants_detection_overlay());

        s.mostrar_coordenadas = true;
        assert!(s.needs_mouse_coords());

        s.modo = OsdFormat::Avisos;
        assert!(!s.needs_mouse_coords());
        assert!(!s.wants_detection_overlay());

        s.modo = OsdFormat::Completo;
        assert!(s.needs_mouse_coords());
        assert!(s.wants_detection_overlay());

        s.ativo = false;
        assert!(!s.needs_mouse_coords());
        assert!(!s.wants_detection_overlay());

        s.tema = OsdTheme::App;
        assert!(s.resolved_dark("escuro"));
        assert!(!s.resolved_dark("claro"));
        s.tema = OsdTheme::Escuro;
        assert!(s.resolved_dark("claro"));
        s.tema = OsdTheme::Claro;
        assert!(!s.resolved_dark("escuro"));
    }

    #[test]
    fn from_config_respects_validation_and_elapsed_format() {
        let mut cfg = Map::new();
        cfg.insert("osd_ativo".into(), json!(false));
        cfg.insert("osd_modo".into(), json!("completo"));
        cfg.insert("osd_visibilidade".into(), json!("segundo_plano"));
        cfg.insert("osd_densidade".into(), json!("cartao"));
        cfg.insert("osd_tema".into(), json!("claro"));
        cfg.insert("osd_opacidade".into(), json!(72));
        cfg.insert("osd_coordenadas".into(), json!(true));
        cfg.insert("osd_destravado".into(), json!(true));
        cfg.insert("osd_x".into(), json!(240));
        cfg.insert("osd_y".into(), json!(120));

        let s = OsdSettings::from_config(&cfg);
        assert!(!s.ativo);
        assert_eq!(s.modo, OsdFormat::Completo);
        assert_eq!(s.visibilidade, OsdVisibility::SegundoPlano);
        assert_eq!(s.densidade, OsdDensity::Cartao);
        assert_eq!(s.tema, OsdTheme::Claro);
        assert_eq!(s.opacidade, 72);
        assert!(s.mostrar_coordenadas);
        assert!(s.destravado);
        assert_eq!((s.x, s.y), (240, 120));

        assert_eq!(OsdSettings::format_elapsed(0.0), "00:00");
        assert_eq!(OsdSettings::format_elapsed(65.9), "01:05");
        assert_eq!(OsdSettings::format_elapsed(3661.0), "01:01:01");
    }
}
