//! Global hotkey parsing, canonical TitleCase formatting, reservation checks, and VK mapping.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Combo {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub tecla: String,
}

#[must_use]
pub fn parse_combo(texto: &str) -> Option<Combo> {
    let mut resto = texto.trim();
    let mut c = Combo {
        ctrl: false,
        alt: false,
        shift: false,
        tecla: String::new(),
    };
    loop {
        let baixo = resto.to_lowercase();
        let (campo, n) = if baixo.starts_with("ctrl+") {
            (&mut c.ctrl, 5)
        } else if baixo.starts_with("alt+") {
            (&mut c.alt, 4)
        } else if baixo.starts_with("shift+") {
            (&mut c.shift, 6)
        } else {
            break;
        };
        *campo = true;
        resto = resto[n..].trim_start();
    }
    if resto.is_empty() || matches!(resto.to_lowercase().as_str(), "ctrl" | "alt" | "shift") {
        return None;
    }
    if resto.contains(' ') || (resto.contains('+') && !resto.eq_ignore_ascii_case("num+")) {
        return None;
    }
    c.tecla = if resto.chars().count() == 1 {
        resto.to_uppercase()
    } else {
        resto.to_string()
    };
    Some(c)
}

#[must_use]
pub fn format_combo(c: &Combo) -> String {
    let mut s = String::new();
    for (on, name) in [(c.ctrl, "Ctrl+"), (c.alt, "Alt+"), (c.shift, "Shift+")] {
        if on {
            s.push_str(name);
        }
    }
    s + &c.tecla
}

#[must_use]
pub fn canonical_hotkey(texto: &str) -> Option<String> {
    parse_combo(texto).map(|c| format_combo(&c))
}

#[must_use]
pub fn is_reserved(c: &Combo) -> bool {
    let t = c.tecla.to_lowercase();
    match (c.ctrl, c.alt, c.shift) {
        (true, false, false) => matches!(t.as_str(), "c" | "v" | "x" | "z" | "y" | "a" | "esc"),
        (false, true, false) => matches!(t.as_str(), "f4" | "tab" | "esc"),
        (true, true, false) => t == "delete",
        _ => false,
    }
}

#[must_use]
pub fn validate_hotkey(texto: &str) -> Option<String> {
    let Some(c) = parse_combo(texto) else {
        return Some("Aperte uma tecla (sozinha ou com Ctrl, Alt ou Shift).".into());
    };
    is_reserved(&c).then(|| {
        format!(
            "{} é reservado pelo Windows. Escolha outra combinação.",
            format_combo(&c)
        )
    })
}

#[must_use]
pub fn parse_vk(token: &str) -> Option<u32> {
    let t = token.trim().to_ascii_lowercase();
    if let Some(rest) = t.strip_prefix('f')
        && let Ok(n) = rest.parse::<u32>()
        && (1..=24).contains(&n)
    {
        return Some(0x70 + (n - 1));
    }
    if t.len() == 1 {
        let b = t.as_bytes()[0];
        if b.is_ascii_lowercase() {
            return Some(u32::from(b.to_ascii_uppercase()));
        }
        if b.is_ascii_digit() {
            return Some(u32::from(b));
        }
    }
    let code = match t.as_str() {
        "esc" | "escape" => 0x1B,
        "enter" | "return" => 0x0D,
        "space" | "espaco" | "espaço" => 0x20,
        "tab" => 0x09,
        "backspace" => 0x08,
        "delete" | "del" => 0x2E,
        "insert" | "ins" => 0x2D,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" | "pgup" => 0x21,
        "pagedown" | "pgdn" => 0x22,
        "pause" => 0x13,
        "up" | "cima" => 0x26,
        "down" | "baixo" => 0x28,
        "left" | "esquerda" => 0x25,
        "right" | "direita" => 0x27,
        "num+" => 0x6B,
        "num-" => 0x6D,
        "num*" => 0x6A,
        "num/" => 0x6F,
        _ => return None,
    };
    Some(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_combos() {
        assert_eq!(canonical_hotkey("shift + ctrl+g"), None);
        assert_eq!(
            canonical_hotkey("shift+ctrl+g").as_deref(),
            Some("Ctrl+Shift+G")
        );
        assert_eq!(canonical_hotkey("F9").as_deref(), Some("F9"));
        assert_eq!(canonical_hotkey("Ctrl+Num+").as_deref(), Some("Ctrl+Num+"));
        assert_eq!(parse_combo("Ctrl"), None);
        assert_eq!(parse_combo("Ctrl+"), None);
        assert!(is_reserved(&parse_combo("Ctrl+C").unwrap()));
        assert!(!is_reserved(&parse_combo("Ctrl+Shift+C").unwrap()));
        assert!(validate_hotkey("alt+f4").is_some());
        assert!(validate_hotkey("Alt+F5").is_none());
    }
}
