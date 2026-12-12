# Como publicar o Autoclick (GitHub Actions + GitHub Pages)

O Autoclick usa um workspace Rust em `crates/` e uma interface Svelte 5 + TypeScript em `ui/`.
Tudo abaixo usa o workflow `.github/workflows/publicar.yml`.

## Onde ficam a chave e o endereço

`crates/desktop/publicacao.json` guarda a **chave pública** e o **endereço do site de atualização**. Nenhum dos dois
é segredo; o arquivo vai no commit. O `crates/desktop/build.rs` lê esse arquivo (ou as variáveis `AC_CHAVE_PUBLICA` e
`AC_SERVIDOR_URL`, que têm prioridade).

```json
{
  "chave_publica": "64 letras e números",
  "servidor_url": "https://ac.cabro.me"
}
```

A **chave privada** nunca entra no repositório: ela é o segredo `AC_CHAVE_PRIVADA` do GitHub
(Settings > Secrets and variables > Actions).

## Gerar chaves (uma vez só)

```powershell
cargo run -q -p autoclick-release-tools -- gerar-chave --escrever --url https://ac.cabro.me
```

Isso grava a chave pública em `crates/desktop/publicacao.json` e imprime a chave privada uma única vez.

## Publicar uma versão

1. Ajuste o código e o `CHANGELOG.md` (a seção `## 0.43.0` vira as notas da Release e do site). A versão do workspace
   fica em `Cargo.toml`, `crates/desktop/tauri.conf.json` e `ui/package.json`.
2. Crie e envie a tag correspondente:
   ```powershell
   git tag v0.43.0
   git push origin v0.43.0
   ```
3. O workflow `publicar.yml` compila `ui/dist`, roda os testes, constrói `autoclick-desktop.exe`, assina o pacote com
   Ed25519, cria a Release (`Autoclick-*-windows.zip`, `.exe`, `manifesto-rust.json`, `SHA256SUMS.txt`) e publica o
   site estático no GitHub Pages (`https://ac.cabro.me/`).

## Testar a montagem localmente

```powershell
Set-Location ui; npm ci; npm run build; Set-Location ..
cargo build --release -p autoclick-desktop
$env:AC_CHAVE_PRIVADA = "<chave privada>"
cargo run -q -p autoclick-release-tools -- montar-release --tag v0.43.0 --exe target/release/autoclick-desktop.exe --saida _release_rust
```
