//! Atalhos de teclado como texto: `F9`, `Ctrl+G`, `Ctrl+Shift+F10`. Lógica pura (sem tocar no teclado).
//! A tecla final usa os nomes de `nome_tecla` do crate win ("A", "F9", "Espaço", "Num+"...).

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Combo {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub tecla: String,
}

/// Lê "Ctrl+Shift+G" (maiúsculas/minúsculas à vontade, qualquer ordem). `None` se não há tecla final.
pub fn ler(texto: &str) -> Option<Combo> {
    let mut resto = texto.trim();
    let mut c = Combo { ctrl: false, alt: false, shift: false, tecla: String::new() };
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
    // Letras em maiúscula, como `nome_tecla`; o resto (F9, Espaço, Num3) fica como veio.
    c.tecla = if resto.chars().count() == 1 { resto.to_uppercase() } else { resto.to_string() };
    Some(c)
}

/// Texto canônico: Ctrl, Alt, Shift, tecla.
pub fn formatar(c: &Combo) -> String {
    let mut s = String::new();
    for (liga, nome) in [(c.ctrl, "Ctrl+"), (c.alt, "Alt+"), (c.shift, "Shift+")] {
        if liga {
            s.push_str(nome);
        }
    }
    s + &c.tecla
}

/// Forma canônica de um texto de atalho (`None` se inválido); serve para comparar "ctrl+g" com "Ctrl+G".
pub fn canonico(texto: &str) -> Option<String> {
    ler(texto).map(|c| formatar(&c))
}

/// Combinações que o Windows (ou quase todo programa) já usa; recusadas para não atrapalhar.
pub fn reservada(c: &Combo) -> bool {
    let t = c.tecla.to_lowercase();
    match (c.ctrl, c.alt, c.shift) {
        (true, false, false) => matches!(t.as_str(), "c" | "v" | "x" | "z" | "y" | "a" | "esc"),
        (false, true, false) => matches!(t.as_str(), "f4" | "tab" | "esc"),
        (true, true, false) => t == "delete",
        _ => false,
    }
}

/// Mensagem de recusa para um texto de atalho, se ele não serve.
pub fn problema(texto: &str) -> Option<String> {
    let Some(c) = ler(texto) else { return Some("Aperte uma tecla (sozinha ou com Ctrl, Alt ou Shift).".into()) };
    reservada(&c).then(|| format!("{} é reservado pelo Windows. Escolha outra combinação.", formatar(&c)))
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn le_e_formata() {
        assert_eq!(canonico("shift + ctrl+g"), None, "espaço em volta do + não vale");
        assert_eq!(canonico("shift+ctrl+g").as_deref(), Some("Ctrl+Shift+G"));
        assert_eq!(canonico("F9").as_deref(), Some("F9"));
        assert_eq!(canonico("Ctrl+Num+").as_deref(), Some("Ctrl+Num+"));
        assert_eq!(ler("Ctrl"), None);
        assert_eq!(ler("Ctrl+"), None);
        assert!(reservada(&ler("Ctrl+C").unwrap()) && !reservada(&ler("Ctrl+Shift+C").unwrap()));
        assert!(problema("alt+f4").is_some() && problema("Alt+F5").is_none());
    }
}
