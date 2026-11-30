//! Ícone na bandeja do sistema (perto do relógio): cor conforme o estado, menu rápido e "fechar = esconder".

use crate::comandos::{alternar_gravar_ou_reproduzir, alternar_pausa, Estado};
use autoclick_core::config_gui;
use serde_json::{Map, Value};
use std::sync::Mutex;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

const ID: &str = "autoclick";

/// Itens do menu que precisam ser atualizados de fora.
struct Itens {
    som_volta: CheckMenuItem<Wry>,
}
static ITENS: Mutex<Option<Itens>> = Mutex::new(None);

/// Cor do ícone para cada estado (a mesma das bolinhas da prévia: cinza, verde, amarelo, vermelho).
fn cor(estado: &str) -> [u8; 3] {
    match estado {
        "reproduzindo" => [0x3e, 0xcf, 0x8e],
        "pausado" => [0xf2, 0xb4, 0x41],
        "gravando" => [0xff, 0x5a, 0x5f],
        _ => [0x8e, 0x98, 0xab],
    }
}

/// Bolinha 32×32 com borda escura e um brilho leve, desenhada na hora (sem arquivos de imagem).
fn icone(estado: &str) -> Image<'static> {
    const N: i32 = 32;
    let [r, g, b] = cor(estado);
    let mut px = vec![0u8; (N * N * 4) as usize];
    for y in 0..N {
        for x in 0..N {
            let (dx, dy) = (x as f32 + 0.5 - 16.0, y as f32 + 0.5 - 16.0);
            let d = (dx * dx + dy * dy).sqrt();
            let i = ((y * N + x) * 4) as usize;
            let cobertura = (15.0 - d).clamp(0.0, 1.0); // borda suave
            if cobertura <= 0.0 {
                continue;
            }
            let (cr, cg, cb) = if d > 12.5 { (0x10, 0x14, 0x1c) } else {
                // brilho: mais claro em cima à esquerda
                let k = ((-dx - dy) / 40.0).clamp(0.0, 0.25);
                let m = |c: u8| (c as f32 + (255.0 - c as f32) * k) as u8;
                (m(r), m(g), m(b))
            };
            px[i..i + 4].copy_from_slice(&[cr, cg, cb, (cobertura * 255.0) as u8]);
        }
    }
    Image::new_owned(px, N as u32, N as u32)
}

fn texto_estado(estado: &str) -> &'static str {
    match estado {
        "reproduzindo" => "Reproduzindo",
        "pausado" => "Pausado",
        "gravando" => "Gravando",
        _ => "Parado",
    }
}

fn mostrar_janela(app: &AppHandle) {
    if let Some(j) = app.get_webview_window("main") {
        let _ = j.show();
        let _ = j.unminimize();
        let _ = j.set_focus();
    }
}

/// O ícone está ligado na configuração? (padrão: sim)
pub fn ligada(cfg: &Map<String, Value>) -> bool {
    cfg.get("icone_bandeja").and_then(Value::as_bool).unwrap_or(true)
}

/// Cria o ícone e o menu (chamado uma vez ao abrir).
pub fn criar(app: &AppHandle) -> tauri::Result<()> {
    let e = app.state::<Estado>();
    let cfg = config_gui::ler(&e.config_json());
    let atalho = |q| config_gui::atalho(&cfg, q).to_string();
    let mostrar = MenuItem::with_id(app, "mostrar", "Mostrar Autoclick", true, None::<&str>)?;
    let pausar = MenuItem::with_id(app, "pausar", format!("Pausar / continuar\t{}", atalho("pausar")), true, None::<&str>)?;
    let reproduzir = MenuItem::with_id(app, "reproduzir", format!("Reproduzir\t{}", atalho("reproduzir")), true, None::<&str>)?;
    let gravar = MenuItem::with_id(app, "gravar", format!("Gravar\t{}", atalho("gravar")), true, None::<&str>)?;
    let parar = MenuItem::with_id(app, "parar", format!("Parar tudo\t{}", atalho("parar")), true, None::<&str>)?;
    let som = CheckMenuItem::with_id(app, "som_volta", "Som por volta", true, cfg.get("som_volta").and_then(Value::as_bool).unwrap_or(false), None::<&str>)?;
    let sair = MenuItem::with_id(app, "sair", "Sair", true, None::<&str>)?;
    let (s1, s2, s3) = (PredefinedMenuItem::separator(app)?, PredefinedMenuItem::separator(app)?, PredefinedMenuItem::separator(app)?);
    let menu = Menu::with_items(app, &[&mostrar, &s1, &pausar, &reproduzir, &gravar, &parar, &s2, &som, &s3, &sair])?;
    if let Ok(mut i) = ITENS.lock() {
        *i = Some(Itens { som_volta: som });
    }
    TrayIconBuilder::with_id(ID)
        .icon(icone("parado"))
        .tooltip("Autoclick · Parado")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| {
            let e = app.state::<Estado>();
            let ctl = e.ctl.clone();
            match ev.id().as_ref() {
                "mostrar" => mostrar_janela(app),
                "pausar" => alternar_pausa(app, &ctl),
                "reproduzir" => alternar_gravar_ou_reproduzir(app, &ctl, false),
                "gravar" => alternar_gravar_ou_reproduzir(app, &ctl, true),
                "parar" => ctl.pedir_parar(),
                "som_volta" => {
                    let ligado = config_gui::ler(&e.config_json()).get("som_volta").and_then(Value::as_bool).unwrap_or(false);
                    let _ = config_gui::definir(&e.config_json(), "som_volta", Value::Bool(!ligado));
                    e.atualizar_coord();
                    sincronizar(app, &config_gui::ler(&e.config_json()));
                }
                "sair" => {
                    ctl.pedir_parar();
                    app.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                mostrar_janela(tray.app_handle());
            }
        })
        .build(app)?;
    sincronizar(app, &cfg);
    Ok(())
}

/// Aplica a configuração: mostra/esconde o ícone e acerta o "Som por volta" do menu.
pub fn sincronizar(app: &AppHandle, cfg: &Map<String, Value>) {
    if let Some(t) = app.tray_by_id(ID) {
        let _ = t.set_visible(ligada(cfg));
    }
    if let Ok(i) = ITENS.lock() {
        if let Some(i) = i.as_ref() {
            let _ = i.som_volta.set_checked(cfg.get("som_volta").and_then(Value::as_bool).unwrap_or(false));
        }
    }
}

/// Muda a cor do ícone e a dica ao passar o mouse.
pub fn estado(app: &AppHandle, estado: &str) {
    if let Some(t) = app.tray_by_id(ID) {
        let _ = t.set_icon(Some(icone(estado)));
        let _ = t.set_tooltip(Some(format!("Autoclick · {}", texto_estado(estado))));
    }
}
