//! Nomes e listas de teclas (mesmos do Python, em `windows.py`).

pub const VK_F8: i64 = 0x77;
pub const VK_F9: i64 = 0x78;
pub const VK_F10: i64 = 0x79;
pub const VK_REPRODUZIR: i64 = 0x7A;
pub const VK_ESQUERDO: i64 = 0x01;
pub const VK_DIREITO: i64 = 0x02;

/// Teclas vigiadas ao gravar: letras, números, setas, F1–F24 (menos os atalhos), modificadores etc.
pub fn vks_teclado() -> Vec<i64> {
    let mut v: Vec<i64> = vec![0x08, 0x09, 0x0D, 0x13, 0x14, 0x1B];
    v.extend(0x20..0x29);
    v.extend([0x2C, 0x2D, 0x2E]);
    v.extend(0x30..0x3A);
    v.extend(0x41..0x5B);
    v.extend([0x5B, 0x5C]);
    v.extend(0x60..0x88);
    v.extend([0x90, 0x91]);
    v.extend(0xA0..0xA6);
    v.extend(0xBA..0xC1);
    v.extend(0xDB..0xE0);
    v.push(0xE2);
    v.retain(|x| ![VK_F9, VK_F8, VK_F10, VK_REPRODUZIR].contains(x));
    v
}

/// Teclas que não servem de atalho: mouse, modificadoras (esquerda/direita se confundem) e Esc (cancela a captura).
pub fn proibida_como_atalho(vk: i64) -> bool {
    matches!(vk, 0x01..=0x06 | 0x10..=0x12 | 0x1B | 0x5B | 0x5C | 0xA0..=0xA5)
}

/// Tecla pelo nome ("F8", "A", "Espaço", "Num3"): o inverso de `nome_tecla`. `None` se não existe
/// ou não pode ser atalho.
pub fn vk_de_nome(nome: &str) -> Option<i64> {
    let n = nome.trim();
    (0x08..=0xFEi64).find(|&vk| !proibida_como_atalho(vk) && !nome_tecla(vk).starts_with("VK_") && nome_tecla(vk) == n)
}

/// Tecla pelo nome para o EDITOR de gravações: aceita também as modificadoras (Shift, Ctrl, Alt, Win),
/// que não servem de atalho mas existem nos scripts, e "VK_41". `None` se não existe.
pub fn vk_de_nome_gravado(nome: &str) -> Option<i64> {
    let n = nome.trim();
    if let Some(h) = n.strip_prefix("VK_") {
        return i64::from_str_radix(h, 16).ok().filter(|v| (1..=254).contains(v));
    }
    (0x08..=0xFEi64).find(|&vk| !matches!(vk, 0x10..=0x12) && !nome_tecla(vk).starts_with("VK_") && nome_tecla(vk).eq_ignore_ascii_case(n))
}

pub const MOD_CTRL: i64 = 1 << 16;
pub const MOD_ALT: i64 = 1 << 17;
pub const MOD_SHIFT: i64 = 1 << 18;

/// Atalho empacotado num número: tecla nos 16 bits de baixo, modificadores acima.
pub fn vk_de(atalho: i64) -> i64 {
    atalho & 0xFFFF
}

/// Atalho em texto ("Ctrl+Shift+G", "F9") para o número empacotado. `None` se a tecla final não existe.
pub fn empacotar_texto(texto: &str) -> Option<i64> {
    let c = autoclick_core::atalho::ler(texto)?;
    let vk = vk_de_nome(&c.tecla)?;
    Some(vk | if c.ctrl { MOD_CTRL } else { 0 } | if c.alt { MOD_ALT } else { 0 } | if c.shift { MOD_SHIFT } else { 0 })
}

/// Texto do atalho a partir das teclas apertadas agora: `mods` são (ctrl, alt, shift); `vk` pode ser 0 (ainda falta a final).
pub fn texto_do_atalho(ctrl: bool, alt: bool, shift: bool, vk: i64) -> String {
    let mut partes: Vec<String> = Vec::new();
    for (liga, nome) in [(ctrl, "Ctrl"), (alt, "Alt"), (shift, "Shift")] {
        if liga {
            partes.push(nome.into());
        }
    }
    if vk != 0 {
        partes.push(nome_tecla(vk));
    }
    partes.join("+")
}

/// O atalho está sendo apertado? A tecla final apertada e os modificadores exatamente os pedidos
/// (F9 sozinho não dispara com Ctrl segurado). `estado(vk)` diz se uma tecla está apertada.
pub fn atalho_apertado(atalho: i64, estado: &dyn Fn(i64) -> bool) -> bool {
    estado(vk_de(atalho))
        && estado(0x11) == (atalho & MOD_CTRL != 0)
        && estado(0x12) == (atalho & MOD_ALT != 0)
        && estado(0x10) == (atalho & MOD_SHIFT != 0)
}

/// Teclas Ctrl/Alt/Shift (esquerda e direita) que os atalhos escolhidos usam: não são ação do jogo ao gravar.
pub fn modificadores_dos_atalhos(atalhos: &[i64]) -> std::collections::BTreeSet<i64> {
    let mut m = std::collections::BTreeSet::new();
    for &a in atalhos {
        if a & MOD_CTRL != 0 {
            m.extend([0xA2, 0xA3]);
        }
        if a & MOD_ALT != 0 {
            m.extend([0xA4, 0xA5]);
        }
        if a & MOD_SHIFT != 0 {
            m.extend([0xA0, 0xA1]);
        }
    }
    m
}

/// Teclas que a captura de atalho vigia (as que têm nome e podem ser atalho).
pub fn vks_capturaveis() -> Vec<i64> {
    (0x08..=0xFEi64).filter(|&vk| !proibida_como_atalho(vk) && !nome_tecla(vk).starts_with("VK_")).collect()
}

/// Como `vks_teclado`, sem também as teclas dos atalhos escolhidos (para não gravá-las).
pub fn vks_teclado_sem(extras: &[i64]) -> Vec<i64> {
    let mut v = vks_teclado();
    v.retain(|x| !extras.contains(x));
    v
}

/// Teclas que precisam do bit "estendida" no SendInput.
pub fn estendida(vk: i64) -> bool {
    matches!(vk, 0x21..=0x28 | 0x2C | 0x2D | 0x2E | 0x5B | 0x5C | 0x6F | 0x90 | 0xA3 | 0xA5)
}

pub fn nome_tecla(vk: i64) -> String {
    let fixo = match vk {
        0x08 => "Backspace",
        0x09 => "Tab",
        0x0D => "Enter",
        0x13 => "Pause",
        0x14 => "CapsLock",
        0x1B => "Esc",
        0x20 => "Espaço",
        0x21 => "PageUp",
        0x22 => "PageDown",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "Esquerda",
        0x26 => "Cima",
        0x27 => "Direita",
        0x28 => "Baixo",
        0x2C => "PrintScreen",
        0x2D => "Insert",
        0x2E => "Delete",
        0x5B | 0x5C => "Win",
        0x6A => "Num*",
        0x6B => "Num+",
        0x6D => "Num-",
        0x6E => "Num.",
        0x6F => "Num/",
        0x90 => "NumLock",
        0x91 => "ScrollLock",
        0xA0 | 0xA1 => "Shift",
        0xA2 | 0xA3 => "Ctrl",
        0xA4 | 0xA5 => "Alt",
        _ => "",
    };
    if !fixo.is_empty() {
        return fixo.to_string();
    }
    match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(vk as u32).unwrap_or('?').to_string(),
        0x60..=0x69 => format!("Num{}", vk - 0x60),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        _ => format!("VK_{vk:02X}"),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nomes_iguais_ao_python() {
        assert_eq!(nome_tecla(0x41), "A");
        assert_eq!(nome_tecla(0x35), "5");
        assert_eq!(nome_tecla(0x20), "Espaço");
        assert_eq!(nome_tecla(0xA2), "Ctrl");
        assert_eq!(nome_tecla(0x63), "Num3");
        assert_eq!(nome_tecla(0x70), "F1");
        assert_eq!(nome_tecla(0x87), "F24");
        assert_eq!(nome_tecla(0x11), "VK_11");
    }

    #[test]
    fn nome_para_tecla_do_editor() {
        assert_eq!(vk_de_nome_gravado("e"), Some(0x45));
        assert_eq!(vk_de_nome_gravado("Espaço"), Some(0x20));
        assert_eq!(vk_de_nome_gravado("Shift"), Some(0xA0));
        assert_eq!(vk_de_nome_gravado("Ctrl"), Some(0xA2));
        assert_eq!(vk_de_nome_gravado("F5"), Some(0x74));
        assert_eq!(vk_de_nome_gravado("VK_C0"), Some(0xC0));
        assert_eq!(vk_de_nome_gravado("Tecla que não existe"), None);
        assert_eq!(vk_de_nome_gravado(""), None);
    }

    #[test]
    fn lista_sem_atalhos() {
        let v = vks_teclado();
        assert!(!v.contains(&VK_F9) && !v.contains(&VK_F8) && !v.contains(&VK_F10) && !v.contains(&VK_REPRODUZIR));
        assert!(v.contains(&0x41) && v.contains(&0xA2) && v.contains(&0x71));
        assert_eq!(v.len(), 6 + 9 + 3 + 10 + 26 + 2 + 40 + 2 + 6 + 7 + 5 + 1 - 4);
    }

    #[test]
    fn estendidas() {
        assert!(estendida(0x25) && estendida(0x2E) && estendida(0xA3));
        assert!(!estendida(0x41) && !estendida(0xA2));
    }
}

#[cfg(test)]
mod testes_atalhos {
    use super::*;
    #[test]
    fn nome_para_vk() {
        assert_eq!(vk_de_nome("F8"), Some(VK_F8));
        assert_eq!(vk_de_nome("F12"), Some(0x7B));
        assert_eq!(vk_de_nome("A"), Some(0x41));
        assert_eq!(vk_de_nome("Espaço"), Some(0x20));
        assert_eq!(vk_de_nome("Num3"), Some(0x63));
        assert_eq!(vk_de_nome("Ctrl"), None, "modificadora");
        assert_eq!(vk_de_nome("Esc"), None);
        assert_eq!(vk_de_nome("VK_11"), None);
        assert_eq!(vk_de_nome("Bobagem"), None);
        for vk in vks_capturaveis() {
            assert_eq!(vk_de_nome(&nome_tecla(vk)).map(nome_tecla), Some(nome_tecla(vk)));
        }
        assert!(!vks_teclado_sem(&[0x74]).contains(&0x74) && vks_teclado().contains(&0x74));
    }

    #[test]
    fn combinacoes() {
        let a = empacotar_texto("Ctrl+Shift+G").unwrap();
        assert_eq!(vk_de(a), 0x47);
        assert_eq!(a & (MOD_CTRL | MOD_ALT | MOD_SHIFT), MOD_CTRL | MOD_SHIFT);
        assert_eq!(empacotar_texto("F9"), Some(0x78));
        assert_eq!(empacotar_texto("Ctrl+Bobagem"), None);
        assert_eq!(texto_do_atalho(true, false, true, 0x47), "Ctrl+Shift+G");
        assert_eq!(texto_do_atalho(true, true, false, 0), "Ctrl+Alt");
        let aperta = |v: &'static [i64]| move |vk: i64| v.contains(&vk);
        assert!(atalho_apertado(a, &aperta(&[0x47, 0x11, 0x10])));
        assert!(!atalho_apertado(a, &aperta(&[0x47, 0x11])), "falta Shift");
        assert!(!atalho_apertado(0x78, &aperta(&[0x78, 0x11])), "F9 puro não vale com Ctrl");
        assert!(atalho_apertado(0x78, &aperta(&[0x78])));
        assert_eq!(modificadores_dos_atalhos(&[a, 0x78]).len(), 4);
    }
}
