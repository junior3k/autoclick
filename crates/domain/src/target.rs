//! Target window matching: either a partial window title or an executable name (`exe:chrome.exe`).

pub const PROGRAM_PREFIX: &str = "exe:";

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum WindowTarget<'a> {
    Title(&'a str),
    Program(&'a str),
}

impl<'a> WindowTarget<'a> {
    #[must_use]
    pub fn parse(text: &'a str) -> Self {
        let t = text.trim();
        match t.get(..PROGRAM_PREFIX.len()) {
            Some(p)
                if p.eq_ignore_ascii_case(PROGRAM_PREFIX)
                    && !t[PROGRAM_PREFIX.len()..].trim().is_empty() =>
            {
                Self::Program(t[PROGRAM_PREFIX.len()..].trim())
            }
            _ => Self::Title(t),
        }
    }
}

#[must_use]
pub fn format_program_target(exe_path: &str) -> String {
    format!("{PROGRAM_PREFIX}{}", program_filename(exe_path))
}

#[must_use]
pub fn program_filename(path: &str) -> String {
    path.trim()
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_lowercase()
}

#[must_use]
pub fn window_label(text: &str) -> String {
    match WindowTarget::parse(text) {
        WindowTarget::Program(p) => format!("programa {p}"),
        WindowTarget::Title(t) => format!("'{t}'"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_program_and_title() {
        assert_eq!(
            WindowTarget::parse("exe:Chrome.exe"),
            WindowTarget::Program("Chrome.exe")
        );
        assert_eq!(
            WindowTarget::parse("  EXE: notepad.exe "),
            WindowTarget::Program("notepad.exe")
        );
        assert_eq!(WindowTarget::parse("Roblox"), WindowTarget::Title("Roblox"));
        assert_eq!(WindowTarget::parse("exe:"), WindowTarget::Title("exe:"));
        assert_eq!(WindowTarget::parse("éxe:x"), WindowTarget::Title("éxe:x"));
    }

    #[test]
    fn extracts_program_name_and_label() {
        assert_eq!(
            program_filename("C:\\Arquivos\\Chrome\\chrome.EXE"),
            "chrome.exe"
        );
        assert_eq!(format_program_target("/usr/bin/Code.exe"), "exe:code.exe");
        assert_eq!(window_label("exe:chrome.exe"), "programa chrome.exe");
        assert_eq!(window_label("Roblox"), "'Roblox'");
    }
}
