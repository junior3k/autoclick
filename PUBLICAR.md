# Como publicar o Autoclick (GitHub, sem servidor no seu PC)

O Autoclick é o programa em Rust (Tauri). A linha antiga em Python vive só em `legacy/` e não é mais
construída nem publicada. Tudo abaixo usa somente arquivos da pasta `rust/` e o workflow `publicar-rust.yml`.

## Onde ficam a chave e o endereço

`rust/app/publicacao.json` guarda a **chave pública** e o **endereço do site de atualização**. Nenhum dos dois
é segredo; o arquivo vai no commit. A compilação lê esse arquivo (ou as variáveis `AC_CHAVE_PUBLICA` e
`AC_SERVIDOR_URL`, que têm prioridade). Sem eles o atualizador do programa fica desativado e avisa.

```json
{
  "chave_publica": "64 letras e números",
  "servidor_url": "https://ac.cabro.me"
}
```

A **chave privada** nunca entra no repositório: ela é o segredo `AC_CHAVE_PRIVADA` do GitHub
(Settings > Secrets and variables > Actions). Guarde uma cópia FORA do PC. Sem ela não dá para publicar
versões que quem já tem o programa aceite.

## Configurar uma vez só

1. **Git só nesta pasta** (nada global):
   ```powershell
   git config --local user.name  "SEU NOME"
   git config --local user.email "ID+USUARIO@users.noreply.github.com"
   git remote add origin git@github.com:USUARIO/REPO.git
   ```
2. **Chaves** (só se ainda não existirem; gerar de novo invalida as versões já instaladas):
   ```powershell
   cargo run -q --manifest-path rust/Cargo.toml -p xtask -- gerar-chave --escrever --url https://ac.cabro.me
   ```
   Isso grava a chave pública em `rust/app/publicacao.json` (faça o commit) e mostra a chave privada uma vez:
   cole-a no segredo `AC_CHAVE_PRIVADA`.
3. **Pages**: Settings > Pages > Source = **GitHub Actions**; em *Custom domain* coloque `ac.cabro.me` e marque
   *Enforce HTTPS*. **DNS**: registro `CNAME` `ac` → `USUARIO.github.io` (Cloudflare: “somente DNS”).

## Publicar uma versão

1. Ajuste o código e o `CHANGELOG.md` (a seção `## 0.42.3` vira as notas da Release e do site). A versão está em
   `rust/Cargo.toml`, `rust/app/Cargo.toml`, `rust/win/Cargo.toml`, `rust/app/tauri.conf.json` e `rust/Cargo.lock`.
2. Atualize o repositório (`.\atualizar.ps1 autoclick-X.zip`), espere o CI ficar verde e crie a tag **igual** à versão:
   ```powershell
   git tag v0.42.3 ; git push origin v0.42.3
   ```
3. O workflow `publicar-rust.yml` (aba Actions, uns 10 minutos) confere a tag, roda os testes, constrói o `.exe`,
   assina, cria a Release (`Autoclick-X-windows.zip`, `.exe`, assinaturas, `manifesto-rust.json`,
   `SHA256SUMS.txt`) e **publica o site** `https://ac.cabro.me/` com a página de download e o `manifesto.json`
   que o atualizador do programa lê. Quem já tem o programa recebe a atualização ao abrir ou em
   Configurações › Manutenção.
4. O site **nunca regride**: se o manifesto no ar já tem uma versão mais nova, o site não é trocado.

## Dia a dia

- **Aviso para todos / versão mínima obrigatória:** edite `site/config.json`
  (`{"mensagem": "texto", "minima": "0.40.0"}`), faça commit e push, e rode Actions > publicar-rust >
  *Run workflow* informando a tag atual (refaz só o site, sem recompilar).
- **Versão ruim:** apague a Release e a tag no GitHub e rode *Run workflow* com a tag da versão boa anterior:
  o site volta a oferecer aquela (isso só vale se o manifesto no ar for dela ou mais velho; para voltar de uma
  versão mais nova, apague antes o `manifesto.json` publicado ou publique uma versão corrigida com número maior).
- **Captura de tela do site:** `site/capturas/gravar.png` (e `capturas.json` com a versão). Troque quando a
  interface mudar muito.

## Testar a montagem sem publicar

```powershell
$env:AC_CHAVE_PRIVADA = "<chave privada>"
cargo run -q --manifest-path rust/Cargo.toml -p xtask -- montar-release --tag v0.40.1 --exe rust/target/release/autoclick-app.exe --saida _release_rust
```

## Limites desta forma de publicar

- Sem painel, canal beta, percentual de liberação, contagem de instalações nem envio de relatórios.
- O `.exe` não tem assinatura de código paga: na primeira abertura o Windows pode mostrar “protegeu seu
  computador” (Mais informações > Executar assim mesmo). A assinatura Ed25519 protege as atualizações,
  não evita esse aviso.

## Pendente

- **`legacy/` e `perfis/`**: ficam até você confirmar que uma versão publicada pelo Rust atualiza normalmente;
  depois podem ser apagadas.

## Se o site não subir
A Release é criada antes do site. Se o job `site` falhar, a Release continua valendo e o programa já se atualiza pelo GitHub; para refazer só o site: Actions > publicar-rust > Run workflow e informe a tag (ex.: `v0.42.3`).
