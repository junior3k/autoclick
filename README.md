# Autoclick inteligente

Automação para jogos e programas Windows com gravação passiva de mouse/teclado, rotinas multi-script, visão computacional segura para FPS e OCR nativo do Windows.

## Arquitetura

- `crates/domain` — Regras de negócio puras (`#![forbid(unsafe_code)]`): gravação, reprodução, rotinas, botões, scanner, jogos, histórico e criptografia Ed25519.
- `crates/vision` — Template matching NCC multi-escala com cache de imagens integrais (`Arc<OnceLock>`) e pool Rayon limitado por perfil de CPU (`Leve`, `Normal`, `Rápido`).
- `crates/storage` — Persistência atômica JSON/JSONL, perfis por jogo e histórico de undo isolado por jogo.
- `crates/application` — Casos de uso e traits hexagonais (`ports`) testáveis sem Windows.
- `crates/platform-win` — Adaptadores Win32/WinRT: captura `Windows.Graphics.Capture` + GDI fallback, `RegisterHotKey` com detecção de conflitos, `WH_MOUSE_LL` lock-free, `SendInput`, OCR nativo, WinHTTP e `RtlGetVersion`.
- `crates/desktop` — App nativo em **GPUI** (`gpui-kit`) com DirectX 11, prévia ao vivo sem PNG e bandeja do sistema (`tray-icon`).
- `crates/release-tools` — Empacotamento, assinatura Ed25519 e geração de manifesto/site.

## Desenvolvimento e testes

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build -p autoclick-desktop --release
```
