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
}
