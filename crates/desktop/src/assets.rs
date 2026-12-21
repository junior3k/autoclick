//! Embedded SVG icons and asset source composing with `gpui-kit-assets`.

use gpui_kit::assets::Assets as KitAssets;
use gpui_kit::{AssetSource, Result, SharedString};
use std::borrow::Cow;

pub const INTER_FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/inter-latin.ttf"),
    include_bytes!("../assets/fonts/inter-latin-ext.ttf"),
];

const ICON_PATHS: &[(&str, &[u8])] = &[
    (
        "icons/gravar.svg",
        include_bytes!("../assets/icons/gravar.svg"),
    ),
    (
        "icons/rotinas.svg",
        include_bytes!("../assets/icons/rotinas.svg"),
    ),
    (
        "icons/automatico.svg",
        include_bytes!("../assets/icons/automatico.svg"),
    ),
    (
        "icons/botoes.svg",
        include_bytes!("../assets/icons/botoes.svg"),
    ),
    (
        "icons/jogos.svg",
        include_bytes!("../assets/icons/jogos.svg"),
    ),
    (
        "icons/historico.svg",
        include_bytes!("../assets/icons/historico.svg"),
    ),
    (
        "icons/config.svg",
        include_bytes!("../assets/icons/config.svg"),
    ),
    (
        "icons/ajuda.svg",
        include_bytes!("../assets/icons/ajuda.svg"),
    ),
    (
        "icons/record.svg",
        include_bytes!("../assets/icons/record.svg"),
    ),
    ("icons/stop.svg", include_bytes!("../assets/icons/stop.svg")),
    ("icons/play.svg", include_bytes!("../assets/icons/play.svg")),
    ("icons/more.svg", include_bytes!("../assets/icons/more.svg")),
    (
        "icons/layout-tabs.svg",
        include_bytes!("../assets/icons/layout-tabs.svg"),
    ),
    (
        "icons/skip-back.svg",
        include_bytes!("../assets/icons/skip-back.svg"),
    ),
    (
        "icons/layout-list.svg",
        include_bytes!("../assets/icons/layout-list.svg"),
    ),
    (
        "icons/brand.svg",
        include_bytes!("../assets/icons/brand.svg"),
    ),
];

#[derive(Clone, Copy, Debug, Default)]
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some((_, bytes)) = ICON_PATHS.iter().find(|(p, _)| *p == path) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        KitAssets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut out: Vec<SharedString> = ICON_PATHS
            .iter()
            .filter(|(p, _)| p.starts_with(path))
            .map(|(p, _)| SharedString::from(*p))
            .collect();
        if let Ok(kit_list) = KitAssets.list(path) {
            out.extend(kit_list);
        }
        Ok(out)
    }
}
