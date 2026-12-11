//! O que o usuário escolheu como "janela do programa ou jogo": um pedaço do título ou um programa (.exe).
//! Fica num único texto (o mesmo campo `janela` da configuração e do script): `chrome.exe` não é título,
//! por isso o programa vai com o prefixo `exe:` (ex.: `exe:chrome.exe`).

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Alvo<'a> {
    /// Parte do título, sem diferenciar maiúsculas.
    Titulo(&'a str),
    /// Nome do programa (sem pasta, sem diferenciar maiúsculas), ex.: `chrome.exe`.
    Programa(&'a str),
}

pub const PREFIXO_PROGRAMA: &str = "exe:";

impl<'a> Alvo<'a> {
    pub fn de(texto: &'a str) -> Alvo<'a> {
        let t = texto.trim();
        match t.get(..PREFIXO_PROGRAMA.len()) {
            Some(p) if p.eq_ignore_ascii_case(PREFIXO_PROGRAMA) && !t[PREFIXO_PROGRAMA.len()..].trim().is_empty() => Alvo::Programa(t[PREFIXO_PROGRAMA.len()..].trim()),
            _ => Alvo::Titulo(t),
        }
    }
}

/// Texto para guardar no campo `janela` ao escolher um programa.
pub fn texto_do_programa(exe: &str) -> String {
    format!("{PREFIXO_PROGRAMA}{}", nome_do_programa(exe))
}

/// Só o nome do arquivo, em minúsculas: `C:\\Arquivos\\Chrome\\chrome.EXE` -> `chrome.exe`.
pub fn nome_do_programa(caminho: &str) -> String {
    caminho.trim().rsplit(['\\', '/']).next().unwrap_or("").to_lowercase()
}

/// Como mostrar o alvo para a pessoa (mensagens e campo).
pub fn rotulo(texto: &str) -> String {
    match Alvo::de(texto) {
        Alvo::Programa(p) => format!("programa {p}"),
        Alvo::Titulo(t) => format!("'{t}'"),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn reconhece_programa_e_titulo() {
        assert_eq!(Alvo::de("exe:Chrome.exe"), Alvo::Programa("Chrome.exe"));
        assert_eq!(Alvo::de("  EXE: notepad.exe "), Alvo::Programa("notepad.exe"));
        assert_eq!(Alvo::de("Roblox"), Alvo::Titulo("Roblox"));
        assert_eq!(Alvo::de("exe:"), Alvo::Titulo("exe:"));
        assert_eq!(Alvo::de("exemplo de jogo"), Alvo::Titulo("exemplo de jogo"));
        assert_eq!(Alvo::de("éxe:x"), Alvo::Titulo("éxe:x"));
    }

    #[test]
    fn nome_do_programa_sem_pasta() {
        assert_eq!(nome_do_programa("C:\\Arquivos\\Chrome\\chrome.EXE"), "chrome.exe");
        assert_eq!(texto_do_programa("/usr/bin/Code.exe"), "exe:code.exe");
        assert_eq!(rotulo("exe:chrome.exe"), "programa chrome.exe");
        assert_eq!(rotulo("Roblox"), "'Roblox'");
    }
}
