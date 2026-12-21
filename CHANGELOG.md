# Histórico de versões

(O texto de cada seção `## x.y.z` vira as "notas" mostradas ao amigo quando você publica essa versão.)

## 0.44.0
- **OSD na tela (Direct2D/DirectWrite):** novo overlay nativo configurável (ativo por padrão), invisível para capturas de tela (`WDA_EXCLUDEFROMCAPTURE`), click-through, posicionável segurando `Alt` ou no modo destravado, suporte a múltiplos modos (HUD, avisos, detecção visual e completo), densidade (pílula/cartão), tema, opacidade, nova aba **OSD** em Configurações (com botões de teste), atalhos rápidos na bandeja e correção de reentrância ao arrastar com `Alt`.
- **Interface:** novo ícone vetorial da marca na barra lateral (`brand.svg`, cursor + ondas de clique sem fundo).
- **Limpeza e qualidade:** removidos os últimos resíduos legados em Python (`legacy/`, arquivos `.pyc` rastreados e `.venv`), atualizados `.gitignore` e `atualizar.ps1`, removidas dependências não utilizadas e corrigidos todos os avisos de `cargo fmt` e `cargo clippy -- -D warnings`.

## 0.43.9
- **Performance (visão computacional):** novo cache de templates preparados (cinza, pirâmides 1/2 e 1/4 e BGR centralizado), kernels `correlate_gray_row_avx2` vetorizado em 8 colunas `x` simultâneas e `correlate_bgr_row_avx2` com checagem antecipada de variância e `dot_product_avx2` inlined, `correlate_gray_max` / `correlate_bgr_best_pos` sem alocação de `CorrelationMap`, `select_nth_unstable_by(400)`, fast path box 2×/4× em `resize_plane`, aquecimento seletivo da pirâmide, deduplicação de escalas e eliminação de paralelismo Rayon aninhado. `crop_analysis` agora reutiliza `VisionPool` em passada única 1:1.
- **Performance (captura, OCR e hooks Windows):** correção do bug WGC em multi-monitor (`CaptureMode::Auto`), timeout de ociosidade de 10 s na sessão WGC, `CopySubresourceRegion` com `staging_box` e `Duration::ZERO` em tela estática, cache de `is_wgc_supported()` e superfície GDI `CreateDIBSection` reutilizável; OCR migrado para `Gray8` com upscale 2× fundido e 2ª passada sob demanda; cache de `HWND`/`EXE` em `window.rs` e polling de foco de 10 ms; hook `WH_KEYBOARD_LL` lock-free eliminando ~50.800 chamadas/s de `GetAsyncKeyState`; `opt-level = 3` ativado para `autoclick-platform-win` no perfil release.
- **Performance (aplicação e armazenamento):** cache de configuração/jogo ativo/modo de captura (`RwLock` com TTL e invalidação imediata), watcher de `auto_detect` em thread dedicada na reprodução (sem bloquear o loop de 5 ms), cache de áudio WAV, `BufWriter` no CSV, `sleep` interrompível em 50 ms, `write_atomic_bytes` com sequência atômica e sem `sync_all()` bloqueante na UI, leitura apenas dos 24 bytes de cabeçalho PNG, cache em `read_script_stats`, streaming + cache em `sessoes.jsonl`, cache de log do Roblox e `round_n` aritmético.
- **Performance (interface GPUI e memória):** `MouseCoordView` isolado (elimina re-render global a 15 Hz), coalescência de eventos no bridge principal, deduplicação de estado/ícones na bandeja, `dirty()` O(1) e `HashSet` de seleção no editor de script, `tabular_nums` com `FontFeatures` em cache, `Console` e menu de jogos preguiçosos em `AppShell`, liberação de buffers de imagem ao fechar modais, lupa 4× desenhada direto via `paint_quad` (sem uploads de atlas GPU) e remoção do `request_animation_frame()` incondicional na caixa de recorte.
- **Interface e recursos:** nova caixa de recorte estilo editor de imagem (`crop_box.rs`) com linha tracejada 1 px animada, 8 guias curtas de redimensionamento, mover por dentro, `Shift`/`Alt`, setas, `Enter`/`Esc`/duplo clique, campos `X, Y, L, A`, lupa 4× e aviso `< 8 px`; restauração da seção **Desempenho e captura** em Configurações; ícones SVG em **Voltar/Próximo/Executar** no editor de script.
- **Limpeza:** removidos arquivos temporários e binários antigos da raiz do projeto (`scratch/`, `rust/`, `logs/`, `Autoclick.exe`, `Autoclick.exe.antigo`, `autoclick-desktop.exe`, `pistas_roblox.txt`, `autoclick_gui.json`).

## 0.43.0
- **Arquitetura Hexagonal / Clean Architecture em Rust (Edition 2024):** o código foi modularizado nos crates `crates/domain` (regras puras, `#![forbid(unsafe_code)]`), `crates/vision` (OpenCV-free com `Arc<OnceLock>` e pool Rayon configurável), `crates/storage` (escrita atômica e undo isolado por jogo), `crates/application` (casos de uso e portas hexagonais), `crates/platform-win` (adaptadores Win32/WinRT), `crates/release-tools` e `crates/desktop` (Tauri 2 + `tauri-specta`).
- **Visão computacional segura para jogos:** `VisionPool` persistente com perfis de CPU (`Leve`, `Normal`, `Rápido`) para preservar o FPS do jogo em segundo plano, cache de pirâmides e imagens integrais com `Arc<OnceLock>`, e visão ativa integrada à reprodução (`aguardar_marcador` e `auto_detect`) e às rotinas (`esperar_botao`). Gravação continua 100% passiva.
- **Plataforma Windows modernizada:** captura via `Windows.Graphics.Capture` (sem borda) com fallback automático para GDI `BitBlt`, atalhos globais nativos via `RegisterHotKey` (0% CPU em repouso e detecção de conflitos), hook de mouse lock-free (`WH_MOUSE_LL`), WinHTTP com limpeza de memória (`GlobalFree`) e diagnóstico nativo (`RtlGetVersion` + Registro sem subprocessos).
- **Nova interface Svelte 5 + TypeScript:** migração completa para Svelte 5 (Runes), Vite, `tauri-specta` (`bindings.ts`), protocolo `preview://` seguro, diálogos `<dialog>` nativos (sem `alert`/`confirm`), seleção de perfil de CPU e modo de captura nas Configurações, além de suítes Vitest e Playwright E2E.
- **Limpeza do repositório:** removido o código legado em Python (`legacy/`, `perfis/`) e os workflows antigos, unificados em `.github/workflows/ci.yml` e `.github/workflows/publicar.yml`.

## 0.42.3
- Corrigido o deploy do site (GitHub Pages): o pacote do site era montado no runner Windows e o passo "deploy-pages" não o encontrava (“No artifacts named github-pages”). Agora o site é montado no Windows, enviado como artefato comum e publicado por um job separado no Linux. Nada muda no programa.

## 0.42.2
- Corrigido: a janela escolhida pelo título não era achada quando o texto tinha espaço sobrando no começo ou no fim (ex.: `Roblox `).

## 0.42.1
- Novo roteiro de testes das telas (`rust/app/ui/testes/telas.js`): abre todas as páginas, confere que Reproduzir habilita depois de gravar, o editor de eventos, o passo a passo com Voltar, o “Escolher janela…” e a página Jogos. Nada muda no programa.

## 0.42.0
- Funciona com qualquer programa ou jogo, sem o Roblox como padrão: Configurações › “Janela do programa ou jogo” ganhou o botão **Escolher janela…**, que lista as janelas abertas. Dá para reconhecer a janela **pelo programa** (ex.: `chrome.exe`, guardado como `exe:chrome.exe`), que continua achando a janela quando o título muda (navegador, documento), ou **pelo título**, como antes. Pelo programa vale a janela da frente e, se nenhuma estiver, a maior.
- O jogo padrão agora se chama **Geral** (antes “Roblox (geral)”). As pastas não mudam.
- A troca automática de jogo pelos logs do Roblox vem **desligada** por padrão e tudo do Roblox (ids, logs, pistas) ficou no cartão “Roblox (opcional)” da página Jogos. Quem já ligou a opção continua com ela.
- Textos e ajuda sem exemplos do Roblox; mensagens mostram “programa chrome.exe” quando a janela é reconhecida pelo programa.

## 0.41.0
- O site de download e o manifesto de atualização agora são gerados pelo Rust (`xtask montar-site`) no `publicar-rust.yml`, no mesmo fluxo da tag: depois da Release, o workflow publica `ac.cabro.me` (página principal, download, `manifesto.json`, `robots.txt`). O manifesto mantém a entrada antiga do Python e acrescenta a do Rust; o site nunca regride para uma versão mais velha.
- `publicar-rust.yml` ganhou “Run workflow” para refazer só o site a partir de uma Release existente (aviso/versão mínima em `site/config.json`).
- Removido o workflow antigo `publicar.yml` (Python): ele reescreveria o manifesto sem a entrada do Rust.
- Captura de tela do site trocada pela interface atual.

## 0.40.1
- `rust/app/publicacao.json` já vem com o endereço do site (`https://ac.cabro.me`): o atualizador do programa fica ativo sem depender de nenhum arquivo do Python.

## 0.40.0
- Rust sem depender do Python na compilação: a chave pública e o endereço do site de atualização agora ficam em `rust/app/publicacao.json` (lido pelo `build.rs`) em vez de `chave_publica.py`/`servidor_padrao.py`. O `xtask gerar-chave --escrever` grava nesse arquivo.
- `atualizar.ps1`: se o `servidor_url` do `publicacao.json` está vazio, preenche uma vez a partir do `servidor_padrao.py` que você já tinha; depois disso não sobrescreve o seu endereço.
- `PUBLICAR.md` reescrito só para o Rust. Site/manifesto no ar e remoção de `legacy/` e `perfis/` continuam pendentes (dependem da sua autorização).

## 0.39.3
- Corrigido: depois de gravar um script novo, às vezes o “Reproduzir” continuava desativado, como se o app não soubesse que a gravação existia. A lista de scripts só era recarregada ao clicar em botões; se a gravação terminava pelo atalho (F9/F10) ou o clique em “Gravar” chegava antes do arquivo ser salvo, a tela ficava com o número de eventos antigo (0).
- Agora todas as páginas se atualizam sozinhas quando uma gravação ou reprodução termina: Gravar (lista de scripts e botão Reproduzir), Rotinas (lista de scripts), Histórico (nova sessão aparece sem apertar “Atualizar”) e Jogos (estatísticas).
- A lista de scripts ignora respostas atrasadas, para duas atualizações seguidas não se atropelarem.

## 0.39.2
- Editor, passo a passo: painel refeito para ficar igual à prévia aprovada: Voltar e Próximo em destaque (mesmo estilo), liga/desliga de esconder a janela em formato de chave, registro com as últimas ações, tabela alinhada à esquerda e a linha “◀ marcador: próximo evento daqui”.

## 0.39.1
- Passo a passo: o botão “Voltar” agora desfaz de verdade no jogo o último evento executado. Tecla de movimento: segura a tecla oposta pelo mesmo tempo (W→S, A→D, Cima→Baixo, Esquerda→Direita); roda do mouse: gira para o outro lado. Cliques não têm desfazer confiável: o registro avisa. Cada clique em Voltar desfaz um evento, de trás para frente.
- Dois liga/desliga no editor: esconder a janela do Autoclick ao executar (“Próximo”) e ao voltar. A contagem editável vale para os dois.
- Configurações › Atalhos: nova linha “Teclas opostas” para editar os pares usados pelo Voltar.
- Corrigido o erro do clippy no comando do passo a passo (CI).

## 0.39.0
- Editor de scripts: agora dá para editar um evento já gravado (botão “Editar evento…”, Enter ou duplo clique): trocar a tecla (digitando o nome ou com “Capturar”), apertar/soltar, o tempo, e no mouse a posição, o botão, a duração e a roda. Editar altera o próprio evento, sem criar outro.
- Editor: “Inserir…” cria tecla (apertar e soltar, só apertar ou só soltar), clique ou roda do mouse no ponto desejado.
- Editor: nova coluna “Espera (s)” (tempo desde o evento anterior), editável por duplo clique, com a opção de mover os eventos seguintes junto. Esperas acima de 5 s ficam em laranja e há o contador no rodapé.
- Editor: “Encurtar esperas…” reduz de uma vez todas as esperas longas (ex.: acima de 5 s passam a 1 s). Tudo com desfazer/refazer.
- Passo a passo de verdade no jogo: “Executar este evento”, “Próximo” (executa), “Voltar” e “Avançar” (só andam pela linha do tempo, sem executar), “Tocar até aqui” e “Tocar daqui em diante”, com contagem editável (padrão 3 s; o Autoclick some da tela durante o teste). Ao terminar mostra o ponto esperado, onde o cursor parou e se a janela do jogo estava ativa.
- Novo atalho global “Próximo passo” (padrão F6, em Configurações › Atalhos): executa o próximo evento com o jogo na frente, sem contagem. F9 para; teclas seguradas são soltas ao parar ou fechar o editor.

## 0.38.2
- Precisão do mouse: a conversão de pixel para a coordenada absoluta do `SendInput` errava 1 pixel em alguns pontos da tela (dezenas deles em 4K ou com dois monitores). Agora usa a conta que o Windows desfaz exatamente (testada para todos os pixels de 1280 a 7680 de largura).
- Precisão do mouse: no fim de cada movimento o programa confere onde o cursor realmente parou e corrige a diferença antes de clicar (até 3 tentativas; desiste sozinho se outro programa prende o cursor).
- Gravação: a posição do clique agora vem do próprio Windows no instante em que o botão é apertado ou solto (gancho do mouse), em vez de lida a cada 5 ms. Quem mexia o mouse rápido ao clicar gravava o ponto alguns pixels adiante. Se o gancho não ligar, volta à leitura anterior.

## 0.38.1
- Todo o código em Python foi para a pasta `legacy/` (autoclick, tests, tools, launcher, `pyproject.toml`, `.spec` e `.bat`). A raiz fica só com `rust/`, `site/`, `perfis/`, `.github/` e a documentação.
- `build.rs` e `gerar-chave` do Rust agora leem/gravam a chave e o endereço em `legacy/autoclick/`; as ferramentas de golden em `legacy/tools` continuam escrevendo em `rust/core/tests/golden`.
- Os workflows do Python (`ci.yml`, `publicar.yml`) viraram manuais (Run workflow) e rodam dentro de `legacy/`; só `rust.yml` e `publicar-rust.yml` seguem automáticos.
- `atualizar.ps1`: na primeira vez move sozinho o Python para `legacy/` (com suas chaves e dados) e passa a reconhecer o projeto por `rust\app\Cargo.toml`.

## 0.38.0
- Gravação: agora grava também a roda do mouse (scroll). Giros seguidos para o mesmo lado viram um evento só (`roda`, com a quantidade de passos e a posição na janela); a reprodução refaz o scroll passo a passo, no mesmo ritmo.
- Configurações › Gravação: novo interruptor "Gravar a roda do mouse" (ligado por padrão). Desligado, o scroll é ignorado ao gravar; roteiros que já têm roda continuam reproduzindo.
- Editor: o evento aparece como "Roda ↑ para cima ×3 em (x, y)" e pode ser movido, duplicado e apagado como os outros.
- A escuta da roda só existe durante a gravação e não bloqueia o scroll do jogo.
- Limpeza: removido o arquivo sem uso `pag_ferramentas.rs`.

## 0.37.1
- Atualizador: agora registra e traduz os códigos reais de erro do WinHTTP (DNS, timeout, bloqueio, TLS, certificado, proxy 407 e limite do GitHub), força TLS 1.2/1.3 e tenta proxy automático, proxy manual do Windows e conexão direta.
- Atualizador: se a API do GitHub falhar, usa a lista pública de Releases (`releases.atom`) como alternativa; quando alguma fonte falha, a tela mostra o aviso de erro em destaque em vez de dizer "Você já está na versão mais recente.".
- Atualizador: gravação e troca do `.exe` agora fazem novas tentativas por até ~5 s (antivírus/OneDrive) e explicam erros de permissão/uso/disco.
- Configurações › Manutenção: novo botão "Copiar diagnóstico" (e gravação automática de `atualizacao.log`) com versão, Windows, WebView2, permissão da pasta, proxy e registro de rede.

## 0.37.0
- Gravação: corrigidos os sons da contagem regressiva (`tique`), início (`gravar_inicio`) e fim (`gravar_fim`), que não estavam tocando porque a implementação de `Entrada` no Windows omitia o método `som`.
- Áudio reproduzido diretamente da memória (`SND_MEMORY`) com buffer protegido, evitando arquivos temporários em `%TEMP%` e falhas de sobrescrita.
- Cancelar durante a contagem regressiva da gravação agora interrompe antes de iniciar ou tocar os avisos de início/fim, e arquivos `.wav` personalizados validam também o cabeçalho `WAVE`.

## 0.36.0
- Avisos do Windows (bandeja, Automático, "Testar aviso") agora são notificações nativas do Windows, sem abrir o PowerShell: saem com o nome "Autoclick inteligente" e o ícone do programa, e não mais como "Windows PowerShell 5.1". Na primeira vez o programa registra o nome e o ícone na chave do usuário (HKCU\Software\Classes\AppUserModelId\Autoclick.Inteligente) e grava o ícone em %LOCALAPPDATA%\Autoclick; não precisa de administrador.
- Aviso de "enviado para a bandeja": texto encurtado ("Enviado para a bandeja" / "Para abrir de novo, clique no ícone perto do relógio.").
- Não há mais plano B pelo PowerShell: se a notificação nativa falhar, o motivo aparece no console.

## 0.35.13
- As Ferramentas (recortar botão, destino de arrasto, mapa das regras, calibrar, diagnóstico) saíram da página Jogos e foram para Configurações › Jogos, que estava vazia. A página Jogos ficou só com a lista de jogos e as estatísticas.
- Corrigido um "false" solto que aparecia acima das ferramentas.

## 0.35.12
- Configurações: os ícones de "Layout em abas" e "Layout em lista" agora preenchem o botão (botão 40×36 px, ícone 22 px, sem a folga que deixava o ícone pequeno).

## 0.35.11
- Rotinas: as colunas "O quê" e "Quando" agora se chamam "Ação" e "Repetição / duração".

## 0.35.10
- Detecção do jogo pelos logs corrigida: antes ela olhava TODOS os jogos por onde o Roblox passou (teleportes) e reconhecia um jogo cadastrado onde você já tinha estado, mesmo com outro aberto agora (ex.: dizia "Caramel" com outro jogo na tela). Agora só vale o jogo atual: o lugar da última entrada nos logs e o universo dessa mesma entrada.
- O aprendizado de ids também foi corrigido: um jogo reconhecido só ganha os ids do jogo atual (lugar + universo), e não mais os de qualquer jogo que apareceu nos logs. Se o seu Caramel já juntou ids errados, apague-os em Jogos › Reconhecer o jogo › Ids e salve.

## 0.35.9
- Jogos: "Trocar de jogo sozinho pelos logs do Roblox" agora vem LIGADO por padrão, como na versão Python (na versão Rust vinha desligado, por isso nada era detectado sozinho). Quem já salvou a opção desligada continua com ela desligada.
- Logs do Roblox: além de `%LOCALAPPDATA%\Roblox\logs`, procura também a pasta da versão da Microsoft Store e usa a que tem o log mais recente.
- "Detectar pelos logs" e "Cadastrar o jogo detectado": quando não acham nada, a mensagem agora diz o porquê (pasta não encontrada, nenhum log das últimas 6 horas ou log ainda sem id de jogo).

## 0.35.8
- Trocar o jogo (pelo seletor do topo, pela detecção automática ou na página Jogos) agora atualiza na hora a página em que você está: Gravar, Rotinas, Botões, Automático, Configurações e as demais passam a mostrar os arquivos do jogo novo, sem precisar sair e voltar pelo menu. Você continua na mesma página, e o script marcado em Gravar é mantido se existir no jogo novo.
- Gravar: o botão "Novo script" virou "Criar" e "Importar arquivo .json" virou "Importar".
- Removido o aviso "Ignorei um clique perdido no menu" (a causa do salto de página já tinha sido corrigida na 0.35.7).

## 0.35.7
- Corrigida a causa do salto de página ao trocar o jogo: as páginas Gravar e Rotinas continuavam "ouvindo" o motor depois de você sair delas e se redesenhavam por cima da página aberta (quase sempre Rotinas). Agora cada página se desliga ao sair, e o menu descarta uma página que ainda estava carregando quando você já foi para outra.
- Botões, Configurações, Automático e Jogos: uma resposta atrasada (salvar, listar, abrir o editor) não redesenha mais por cima da página nova.
- Botões: ao salvar ou remover uma regra, a miniatura certa é renovada.

## 0.35.6
- Menu lateral: corrigido na 0.35.5 o bloqueio de cliques de verdade logo depois de trocar o jogo. Agora um clique do mouse dentro do botão sempre vale; só é ignorado o clique que chega colado (menos de 0,4 s) na troca do jogo ou fora do botão.

## 0.35.5
- Menu lateral: um clique solto no menu (sem o botão do mouse ter sido apertado nele) é ignorado e vira a linha "ℹ Ignorei um clique perdido no menu (...)" no console. Serve para a página não pular sozinha ao trocar o jogo no seletor do topo.

## 0.35.4
- Botões: o "Layout completo" foi removido. O layout simples (uma linha por botão, com Editar) é o único e o padrão; o seletor de layout sumiu do topo da página.
- Trocar o jogo no seletor do topo (ou qualquer atualização de dados) não muda mais a página aberta. A página só muda quando você clica no menu lateral, e ao recarregar o app volta para a última página aberta.

## 0.35.3
- Interface: retirado o símbolo "+" dos botões e textos (Novo script, Importar arquivo .json, Script, Espera, Etapa, Recortar novo botão e a ajuda). Os atalhos de teclado continuam com "+" (Ctrl+Z, Ctrl + Shift + G). No editor de gravação, "+ espera final" virou ", mais espera final".

## 0.35.2
- Botões: o topo da página foi arrumado. "Mapa" e "Recortar novo botão" ficam lado a lado (antes empilhavam), todos os controles têm a mesma altura e, em janela estreita, os botões descem inteiros para baixo do título.

## 0.35.1
- Fechar (X) com o ícone na bandeja ligado: aparece uma notificação do Windows avisando que o aplicativo foi enviado para a bandeja do sistema.
- Gravar: trocar de página no menu lateral e voltar não muda mais o script marcado (antes voltava para o primeiro da lista). O modo (uma vez/loop/N voltas) e o número de voltas também ficam como estavam.
- Rodapé: durante a espera de uma rotina, em vez de "esperando 300 s" aparece "Esperando" com uma contagem regressiva ao vivo, só com as unidades necessárias: `01:12:45`, `08:32` ou `45`. Ao terminar a espera ou parar, volta a mostrar a última mensagem.

## 0.35.0
- Gravar: o botão **Editar** de cada script agora abre o editor de gravação (antes só avisava no log), numa janela por cima da página:
  - tabela de eventos (tempo, tipo e detalhes; marcadores em destaque, teclas em cinza), com seleção de vários (Shift/Ctrl);
  - **Apagar, Duplicar, Inserir espera, Ajustar tempo, Inserir marcador** (botão, esperar aparecer/sumir, tempo máximo e o que fazer se estourar), **Cortar antes/depois** e **Espera final**;
  - **Desfazer/Refazer** (Ctrl+Z / Ctrl+Y), **Salvar** (Ctrl+S) e Delete para apagar; ao fechar com alterações pergunta se quer salvar;
  - rodapé com a contagem de eventos, a duração e avisos (tecla apertada e nunca solta, marcador sem botão).
- A lógica é a mesma do editor do Python (`edicao.py`), com testes que conferem os resultados contra ele; o arquivo salvo continua no mesmo formato (ganha `"editado": true`).
- Ao salvar, o original fica em `NOME.bak.json` (como nas outras gravações do Rust; o Python usava `NOME.json.bak`).

## 0.34.0
- Página Botões ganhou as ferramentas que faltavam: **+ Recortar novo botão** e **Mapa** no topo; **Definir destino clicando na tela** e **Calibrar cinza** dentro de "Arrastar e soltar" (a regra é salva antes, como no Python, e o editor recarrega ao terminar).
- Sem nenhum botão, a página explica como criar o primeiro. Removido o aviso amarelo de que o programa não reconhecia botões na tela.
- Jogos › Ferramentas continua igual (as duas páginas usam o mesmo código).

## 0.33.1
- Rotinas: o "durante:" de cada espera virou um botão único ("loja, plantar ▾", "nenhum" ou "3 scripts") que abre uma lista com caixas de marcar; a lista continua aberta enquanto você marca e fecha com Esc ou clicando fora. O formato salvo não mudou.

## 0.33.0
- Publicação sem Python: novo programa de bastidores `xtask` (em `rust/xtask`, não vai dentro do Autoclick) que gera a chave, confere a tag e monta a Release (zip, .exe, assinaturas, SHA256SUMS, `manifesto-rust.json` e notas). O fluxo `publicar-rust` passou a usá-lo e não instala mais o Python.
- A assinatura Ed25519 agora também existe no núcleo em Rust (testada com os vetores oficiais do RFC 8032). A saída é idêntica à dos scripts Python (assinaturas, manifesto e notas) e o verificador em Python aceita a assinatura do Rust.
- Os scripts Python de release continuam no repositório (o Python ainda existe); só o fluxo do Rust deixou de depender deles.
- Uso (só quem publica): `cargo run -p xtask -- gerar-chave [--escrever --url https://ac.cabro.me]`, `conferir-tag --tag vX.Y.Z`, `montar-release --tag vX.Y.Z --exe ... --saida ...`.
- O zip da Release agora é montado sem compressão (o .exe puro continua sendo o que o atualizador baixa).

## 0.32.0
- Jogos e ferramentas › Ferramentas ganha **Mapa de regras** e **Diagnóstico**.
- Mapa de regras: tira a foto do jogo e mostra, numa janela, a caixa de cada botão reconhecido (cor pela ação: clicar, arrastar, início, âncora, marcador), com setas até o destino dos arrastos; destinos que não dá para calcular aparecem com o motivo.
- Diagnóstico: confere SendInput, escala/tamanho da tela, OCR do Windows, janela do jogo, velocidade da captura, imagens/detecções e o `botoes.json`, mostra ✔/⚠/✖ e salva `diagnostico.txt` ao lado do programa.
- Diferenças em relação ao Python: o mapa é desenhado pela própria página (não salva `mapa_regras.png`).

## 0.31.0
- Jogos e ferramentas › Ferramentas (a aba que faltava), todas com a janela do programa escondida durante a espera e a foto tirada da janela do jogo (ou da tela inteira, se não houver janela configurada):
- Recortar um botão: você arrasta um retângulo sobre a foto e o recorte vira `NOME.png` na pasta do jogo. Pergunta antes de substituir e confere o recorte (muito pequeno, muito grande, de uma cor só, ambíguo se aparece mais de uma vez, ou que nem casa com a própria tela).
- Definir o destino de um arrasto: você clica na foto e o destino entra no `botoes.json` como fração da janela, em relação a uma âncora ou como posição fixa; dá para desfazer na página Botões.
- Calibrar o cinza: mede a saturação do botão normal, cinza e (opcional) com o mouse em cima, recomenda o `queda_saturacao` e grava na regra.
- Diferenças em relação ao Python: a foto é escolhida numa janela do programa (não numa janela do Tk); a contagem de "aparece N vezes" usa o motor de visão do Rust (várias escalas).

## 0.30.0
- Nova página "Jogos e ferramentas" (aba Jogos; a aba Ferramentas chega na próxima versão). Layout simples por padrão e botão para o completo.
- Seus jogos: lista com os ids e o número de botões; Usar este jogo, Novo jogo… e Apagar. Trocar de jogo muda a pasta usada pelas páginas Gravar, Botões e Automático e aplica as opções guardadas no jogo. O jogo em uso fica lembrado ao reabrir (campo "jogo" do autoclick_gui.json, o mesmo do Python). Só troca com o programa parado.
- Apagar um jogo move a pasta para jogos/_apagados (não some de vez; o Python apagava na hora).
- O seletor "Jogo" do topo agora lista os jogos e também troca o jogo.
- Layout completo: Reconhecer o jogo — ids e assinatura visual (PNGs que só existem naquele jogo), "Detectar pelos logs" do Roblox, "Detectar pela tela", "Cadastrar o jogo detectado" (pergunta o nome ao Roblox pela internet; se não conseguir, você digita), "Coletar pistas dos logs" (salva pistas_roblox.txt só com as linhas úteis) e "Trocar de jogo sozinho pelos logs" (confere a cada 10 s, só com o programa parado). "Salvar minhas opções neste jogo" guarda intervalo, variação, rigor, som…
- Estatísticas por jogo (sessões, tempo ativo, voltas, voltas por hora, segundos por volta, cliques por botão) e Exportar CSV.
- Diferenças em relação ao Python: "Detectar pela tela" usa o motor de visão do Rust (a assinatura precisa de PNGs na pasta de botões do jogo); opções do jogo que a versão em Rust ainda não tem (repetição, voltas) ficam guardadas mas não são aplicadas.

## 0.29.1
- Atualização do programa: quando o site diz "nada novo" mas a consulta ao GitHub falha (sem rede, assinatura que não confere, Release sem o manifesto...), o programa agora mostra esse motivo em vez de só "Você já está na versão mais recente".

## 0.29.0
- Automático: quatro proteções novas, todas em "Segurança e registro" (layout completo).
- Tela parada: se a imagem do jogo não mudar pelo tempo escolhido (0 = desligado), o programa avisa; com "Ao travar: Parar", encerra. Compara quadros pequenos a cada 2 s e não conta o tempo em que você deixou em pausa.
- Relatório final: ao terminar grava o resumo da sessão (duração, partidas, ações por botão, falhas, avisos e por que terminou). Nome terminado em .json gera arquivo de dados; qualquer outro, texto legível.
- Aviso do Windows: balão quando o jogo trava, aparece tela de erro, a janela some ou o Automático termina (cada tipo de aviso se repete no máximo a cada alguns minutos, para não encher a tela). Pode ser desligado.
- Webhook: manda o mesmo aviso, só texto, para Discord/URL (POST JSON) ou `telegram:TOKEN@CHAT_ID`, em segundo plano e com tempo limite curto. O endereço nunca aparece no registro nem nas mensagens de erro. Botão "Testar aviso" mostra o que funcionou.
- Diferenças em relação ao Python: o aviso não leva a foto da tela do erro (só texto) e a tela parada é checada pelo próprio laço (junto de cada captura), não por uma thread separada.

## 0.28.1
- Correção da atualização do programa: quando o site respondia "você já está na versão mais recente" (certo para o site), o programa nem olhava a Release do GitHub e nunca achava versões novas publicadas só lá. Agora consulta o site e o GitHub e oferece a mais nova.
- Quem está na 0.27.0 ou 0.28.0 precisa instalar esta versão uma vez à mão (baixando o programa da Release do GitHub); daí em diante a atualização automática funciona.

## 0.28.0
- Página Automático: o programa olha a janela do jogo e clica sozinho nos botões. Três modos: Imagem (procura os PNG da página Botões), Texto (OCR) e Automático (OCR). Layout simples por padrão (modo, varredura, "Mais opções", Pré-visualizar, Iniciar, painel Partidas) e botão para o layout completo (acrescenta variação dos tempos, tamanho dos botões, limites de parada, segurança/registro e a visão ao vivo).
- Segue as regras da página Botões: vezes por partida, intervalo, requer / ignorar se, etapas do jogo, escolher um entre vários, arrastar com destino (fixo, fração da janela ou âncora) e confirmação de que o botão ficou cinza, marcador de início de partida, telas de erro (avisar, parar ou reconectar com limite de tentativas).
- Segurança: Parar (F9, botão ou mouse no canto) e Pausar valem a qualquer momento; desiste se a janela do jogo sumir por muito tempo, após erros seguidos, ou sem nenhum clique pelo tempo escolhido. Registro opcional de cada clique em CSV (o histórico também anota a sessão).
- "Pré-visualizar" tira uma foto e mostra o que seria clicado, sem clicar em nada.
- Correção: o modal de "Testar visão" / "Testar texto (OCR)" não cabia na janela no tamanho mínimo e escondia o resto do app; agora ele rola por dentro, o botão Fechar fica sempre à vista e Esc fecha. Também passou a respeitar o tema claro.
- Correção: a confiança mínima escolhida passou a valer no "Testar visão" (antes usava sempre 0,8).
- Diferenças em relação ao Python: no modo "Automático (OCR)" o programa procura as palavras dentro de cada linha lida pelo OCR (não usa o detector de contornos de botões do Python). Ainda não: "tela parada", relatório final em arquivo e avisos por webhook/notificação do Windows.

## 0.27.0
- Visão, etapa 2: leitura de texto pelo OCR que já vem no Windows 10/11 (nada para instalar). Botões › Mais › "Testar texto (OCR)…": digite o texto de um botão e veja onde ele aparece na janela do jogo, com a lista do que o OCR leu.
- Ignora maiúsculas, acentos e pontuação, e tolera uma ou duas letras erradas em palavras longas (mesmas regras da versão em Python, testado contra ela).
- Para português, o Windows precisa ter o idioma Português (Brasil) com o recurso de reconhecimento de texto; se faltar, o programa explica o que fazer.
- Ainda não: usar a visão e o texto ao reproduzir / no modo automático.

## 0.26.1
- Correção da compilação no Windows (avisos do clippy novo no código da visão). Sem mudança de comportamento.

## 0.26.0
- Visão, etapa 1: o programa agora acha as imagens dos botões na tela (em qualquer tamanho de janela, como a versão em Python). Motor escrito sem bibliotecas externas e testado contra o OpenCV.
- Botões › Mais › "Testar visão…": tira uma foto da janela do jogo (ou da tela) e mostra onde cada botão foi achado, com a confiança e a escala.
- Lê imagens PNG (JPEG não: salve como PNG).
- Ainda não: reconhecer texto (OCR, próxima etapa) e usar a visão ao reproduzir/modo automático.

## 0.25.1
- Correção da compilação no Windows (constante do limite de download não usada) e limpeza de uma linha redundante no atualizador. O limite de 200 MB agora vale de fato para a atualização.

## 0.25.0
- Página Botões (editor de regras do `botoes.json` do jogo escolhido): lista com miniatura de cada imagem da pasta e o resumo da regra; "Editar" abre o formulário (ação, quando e quanto, condições, arrastar e soltar, tela de erro). Imagens sem regra aparecem em destaque.
- Dois layouts, com botão para alternar: simples (padrão, como no canvas) e completo (lista + formulário lado a lado).
- Menu "Mais": Validar (erros e avisos do arquivo e da pasta), Etapas do jogo (`_fluxo`), Abrir pasta das imagens, Desfazer e Refazer.
- Mesmo formato e mesmas mensagens do Python (testado contra o Python); chaves que o formulário não conhece são preservadas.
- Ainda não: reconhecer botões na tela, recortar da tela, "Testar", destino por clique e calibrar (dependem da visão).

## 0.24.0
- Ícone na bandeja do sistema: bolinha cinza (parado), verde (reproduzindo), amarela (pausado) ou vermelha (gravando); a dica mostra o estado.
- Menu do ícone: Mostrar Autoclick, Pausar / continuar, Reproduzir, Gravar, Parar tudo, Som por volta (liga/desliga) e Sair. Clique esquerdo no ícone mostra a janela.
- Com o ícone ligado, fechar a janela (X) só a esconde; Sair no menu encerra. Opção "Ícone na bandeja" em Configurações › Geral (ligada por padrão).

## 0.23.0
- Atalhos com combinações: além de uma tecla sozinha, agora vale Ctrl, Alt ou Shift + tecla (ex.: Ctrl+Shift+G). Em Configurações › Atalhos, "Mudar" mostra as teclas acesas enquanto você segura.
- F9 sozinho não dispara com Ctrl/Alt/Shift segurados; combinações reservadas do Windows (Ctrl+C, Alt+F4...) são recusadas, e combinações repetidas também.
- Ao gravar, os modificadores usados nos atalhos não entram como ação do jogo.
- Página Ajuda com 9 assuntos (primeiros passos, atalhos, sons, histórico, arquivos, problemas comuns, uso responsável...).

## 0.22.0
- Atualizador do programa em Rust: Configurações › Manutenção procura a versão nova no site, baixa com barra de progresso, confere assinatura do administrador, tamanho e SHA-256 e só então troca o programa.
- Segurança na troca: a versão nova precisa confirmar que abriu; se não abrir em 30 s, tudo volta como estava. Botão "Voltar à versão anterior".
- Janela "O que mudou" na primeira abertura depois de atualizar; opção "Procurar atualização ao abrir" (só avisa, nunca instala sozinho).
- Plano B: se o site estiver fora do ar ou sem a atualização, o programa lê a Release do GitHub (`manifesto-rust.json`), com a mesma conferência de assinatura. A Release agora também traz o `.exe` puro e seu manifesto.
- Chave e endereço do site vêm de `autoclick/chave_publica.py` e `servidor_padrao.py` na compilação.

## 0.21.0
- Página Histórico: totais (sessões, ações, partidas, tempo ativo, falhas), gráfico de ações dos últimos 7 dias e a lista das sessões, com Atualizar, Exportar CSV e Limpar histórico.
- Cada gravação, reprodução e rotina agora é registrada em `historico/sessoes.jsonl` (mesmo arquivo e campos do Python; o histórico antigo continua aparecendo). Partidas ficam em 0 até a visão voltar.

## 0.20.0
- Configurações no layout do canvas: abas Geral, Gravação, Atalhos, Avisos e sons, Jogos e Manutenção. Dois botões no canto alternam entre as abas (padrão) e a lista de uma coluna; o app lembra a escolha.
- Atalhos: botão "Mudar" (aperte qualquer tecla; Esc cancela) e "Padrão", como no Python. Enquanto escolhe, os atalhos globais ficam parados.
- Chaves de liga/desliga menores e arredondadas.
- A janela abre no tamanho mínimo (960x640) e as coordenadas do mouse ficam no rodapé por padrão.
- Arquivos organizados: `config/autoclick_gui.json` e `jogos/geral/` (rotina.json e gravacoes/). Os arquivos soltos de versões antigas são movidos sozinhos na primeira abertura, sem sobrescrever nada.

## 0.19.0
- Atalhos globais de Gravar (F10) e Reproduzir (F11): agem no script marcado na página Gravar, no modo escolhido lá; apertar de novo termina. Todas as quatro teclas (Gravar, Reproduzir, Pausar, Parar) são configuráveis e não podem repetir.
- Sons como no Python: avisos de gravação, reprodução/rotinas, fim de volta e contagem; estilos Sino, Gota, Marimba, Discreto ou seu próprio arquivo .wav; volume e botões "Ouvir" em Configurações.

## 0.18.0
- Atalhos configuráveis: escolha em Configurações a tecla (F1 a F12) de Parar e de Pausar/continuar. A barra de cima mostra a tecla escolhida e ela não é gravada nos scripts. Padrão continua F8 e F9.
- Executável menor (compilação otimizada por tamanho).

## 0.17.0
- Configurações de verdade: janela do jogo, conferir a janela antes de clicar, contagem antes de gravar, gravar o teclado, velocidade e pausa entre voltas. Cada opção salva na hora e é usada ao gravar, reproduzir e nas rotinas (mesmo arquivo autoclick_gui.json da versão Python).

## 0.16.0
- Primeira versão do Autoclick reescrita em Rust (janela em Tauri, um único .exe). Pré-lançamento: ainda sem a detecção de botões na tela (visão), sem bandeja e sem atualização automática.
- Gravar e reproduzir scripts, com F9 para parar e F8 para pausar/continuar em qualquer janela.
- Rotinas: monte a sequência de scripts e esperas, veja "O que vai acontecer" e inicie.
- Página Gravar simplificada: Gravar e Reproduzir em cartões, lista de scripts que também escolhe o script, parar/pausar só na barra de cima.
- Posição do mouse em tempo real, no topo ou no rodapé (ou oculta), em Configurações; tema escuro e claro.
- Ícones novos e a versão visível no canto da barra lateral.

## 0.7.0
- Atalho global F11 para reproduzir a gravação (e para parar), configurável em Configurações → Atalhos.
- Som suave ao concluir cada volta do loop; liga/desliga na barra de mensagens a qualquer momento, mesmo durante a execução.
- Novo ícone do aplicativo (janela, barra de tarefas e executável).
- Acentos corretos no terminal do Windows.

## 0.15.2
- Gravar passou a ficar igual à proposta: só o essencial na página (título, repetição + Reproduzir azul, cartão com o botão Gravar e o seletor de script, lista de scripts e “+ Importar arquivo .json”). As linhas mostram “N eventos · tempo”.
- As opções raras (âncora, contagem inicial, duração máxima, velocidade, pausa entre voltas, regras e auto_detect) foram para Configurações > Gravação. O painel “Ao vivo” continua abrindo sozinho quando algo começa.

## 0.15.1
- Gravar agora segue o desenho da proposta: título, menu de repetição (Uma vez / Repetir N vezes / Em loop) com o botão Reproduzir no topo, botão Gravar grande com “Gravando em: script” e a lista “Seus scripts” em cartões (Editar e “Mais ▾” em cada um; “+ Novo script” e “Importar arquivo .json…”).
- Corrigido: sem gravação ainda, o script aparecia como “gravacao.json” e com a frase antiga “Clique em Iniciar gravação”; agora aparece “principal — ainda sem gravação”.
- Botões pequenos vermelhos e verdes deixaram de sair grandes demais.

## 0.15.0
- Gravar redesenhada: os botões Gravar e Reproduzir ficam sempre à vista e a lista “Seus scripts” mostra cada gravação do jogo.
- Opções raras em “▸ Mais opções”; o painel “Ao vivo” abre sozinho quando algo começa.

## 0.14.1
- Site: nova página principal em ac.cabro.me (o que é, recursos e como começar) e o download passou para ac.cabro.me/download. As duas páginas aparecem em português ou em inglês conforme o idioma do navegador, com seletor PT/EN.
- A foto da interface na página principal é tirada automaticamente a cada versão publicada.
- As páginas seguem fora do Google (noindex e robots.txt) até você ligar INDEXAR em tools/montar_release.py.

## 0.14.0
- Interface mais simples: o menu lateral caiu para Gravar, Rotinas, Automático, Botões, Histórico, Configurações e Ajuda. Jogos virou uma aba de Configurações e a página Ferramentas foi desfeita (Mapa em Botões, Resumir CSV em Histórico, Diagnóstico e pastas em Configurações > Manutenção).
- O jogo atual fica no topo da janela, com o estado e Pausar/Parar sempre à vista; os subtítulos e textos de apoio repetidos foram removidos.
- Configurações em abas: Geral, Atalhos, Avisos e sons, Jogos e Manutenção.
- “Esconder esta janela ao gravar ou reproduzir” agora vem DESLIGADO e é o primeiro item de Configurações > Geral. Quem já tinha a opção ligada volta ao padrão desligado uma única vez.
- Gravar: se o arquivo já tem uma gravação, pede confirmação antes de substituir e guarda uma cópia em NOME.bak.json (pelo atalho de teclado só guarda a cópia, sem abrir janela).

## 0.13.7
- Rotinas: o item “esperar” pode rodar scripts DURANTE a espera (ex.: vender na loja enquanto as plantas nascem). O script termina por inteiro e a espera só acaba depois do tempo total; se o script for mais longo que a espera, a rotina segue logo depois dele.
- Rotinas: botão “Duplicar” para repetir um item rapidamente; a prévia “O que vai acontecer” e a validação entendem o novo campo.

## 0.13.6
- Rotinas: a barra Iniciar/Parar ficou fixa no topo (não rola nem fica cortada) e a barra de progresso só aparece enquanto a rotina roda.
- Rotinas: novo cartão “O que vai acontecer”, uma simulação (sem executar nada) das primeiras execuções com a duração real de cada gravação, os intervalos e as pausas — para ver a ordem e os tempos antes de iniciar.

## 0.13.5
- Rotinas: visual refeito, mais próximo da prévia — etiquetas coloridas em “Quando” (verde = na sequência, âmbar = a cada X s), títulos de grupo, linhas mais altas, destaque da linha selecionada com faixa azul e destaque ao passar o mouse; a lista de scripts usa o mesmo visual.

## 0.13.4
- Rotinas: página reorganizada em 3 partes — barra de execução no topo (iniciar, parar e progresso), uma lista única “Sua rotina” (na sequência + os que entram sozinhos a cada X s, no mesmo lugar) e a biblioteca de scripts, que pode ser recolhida.
- Rotinas: “+ Script” pergunta se roda na sequência ou a cada X segundos; novo “Testar script” direto na lista; duplo clique num intervalo liga/desliga.

## 0.13.3
- Rotinas: gravações que guardaram a janela do próprio Autoclick (em vez da do jogo) não confundem mais a rotina; ao gravar, a janela do Autoclick nunca é escolhida como janela do jogo.
- Rotinas: aviso quando o tempo entre scripts/voltas é muito grande (ex.: 899,5 s deixa a rotina parada 15 minutos).

## 0.13.2
- Rotinas: a rotina agora descobre a janela do jogo de cada script (ou das Configurações) e a traz para a frente antes de começar; sem janela conhecida ela não roda mais às cegas e avisa.
- Rotinas: novo botão “Importar gravação…” para trazer gravações .json já feitas na página Gravar.
- Rotinas: corrigido o layout (campos desenhados em cima dos botões, listas de largura fixa e sem rolagem).

## 0.13.1
- Correção: a janela voltou a não carregar numpy/OpenCV (a leitura de atalhos foi movida para um módulo leve, `autoclick/atalhos.py`); o teste automático da janela falhava no Linux.

## 0.13.0
- Download e atualizações agora ficam 100% no GitHub, sem servidor ligado no PC: a página de download é servida pelo GitHub Pages e os arquivos vêm das Releases do repositório (24 horas por dia).
- Publicar uma versão é criar uma tag (`git tag v0.13.0 && git push --tags`): o GitHub testa, constrói o .exe, assina, cria a Release e atualiza o site sozinho. A assinatura Ed25519 das atualizações continua sendo conferida pelo programa.
- Removidos, por dependerem de um servidor ligado: painel, canal beta, percentual de liberação, contagem de instalações e envio de relatórios. “Enviar relatório” virou “Salvar relatório…” (um .zip que você manda a quem mantém o programa).
- `site/config.json` permite mostrar um aviso a todos e exigir uma versão mínima.
- Novas ferramentas: `tools/gerar_chave.py` (chaves, uma vez) e `tools/montar_release.py`.

## 0.12.0
- Sons por tipo de ação, cada um com o seu liga/desliga em Configurações → Segurança e avisos e um botão "Ouvir": início e fim da gravação (duas notas graves, subindo e descendo), início e fim da reprodução e das rotinas (três notas, subindo e descendo), fim de volta (o sino de sempre) e um tique opcional a cada segundo da contagem inicial.
- Todos seguem o estilo e o volume escolhidos (sino, gota, marimba, discreto ou seu .wav; o tique é sempre gerado pelo programa).
- Liga/desliga vale na hora, mesmo com algo rodando. O toque de início da gravação sai um instante antes do cronômetro começar.

## 0.11.0
- Atalhos: agora é só clicar em “Mudar” e apertar a tecla (ou a combinação) em vez de digitar o nome. Esc cancela e há o botão “Padrão”.
- Combinações com Ctrl, Alt e Shift (ex.: Ctrl+F11) e teclas extras: Insert, Delete, Home, End, PageUp, PageDown, setas e teclado numérico.
- Se o atalho já é usado por outra função, o programa oferece trocar os dois; letras e números sozinhos geram um aviso (costumam ser teclas do jogo).
- Os modificadores apertados para parar a gravação (ex.: Ctrl+F9) não entram no fim do arquivo gravado.
- Mouse como atalho: não incluído.

## 0.10.2
- Reprodução: agora mostra "volta 3 · 04:12 / 10:00" e uma barra de progresso. O total da volta inclui a espera final e já considera a velocidade; pausas e esperas por botão não contam no tempo decorrido.
- Rotinas: a mesma barra mostra a volta da rotina e o script em andamento ("volta 2 · coletar").
- Bandeja: a dica do ícone mostra o progresso da volta.

## 0.10.1
- Gravar: novo cronômetro na tela, que começa quando a gravação de fato começa (depois da contagem), com a lista ao vivo de teclas e cliques e o tempo de cada um.
- Ao terminar a gravação, o console mostra uma conferência: quantas vezes cada tecla foi apertada e em que tempos. É só para conferir; o arquivo gravado não muda.
- Corrigido: a tecla de reproduzir (F11) era gravada como se fosse uma ação do jogo.

## 0.10.0
- Rotinas: junte vários scripts gravados do jogo (coletar, loja, plantar…). Lista em sequência (com repetições por script) que repete, mais scripts em intervalos ("loja a cada 5 min") que entram entre os scripts, nunca no meio de um. Quantos você quiser.
- Esperas: tempo entre scripts customizável, esperas fixas na lista e "esperar botão/NPC aparecer" (como item e antes de qualquer script, com tempo máximo). Se algo falhar, a rotina para e avisa.
- Cada jogo tem várias gravações (jogos/NOME/gravacoes/) e a sua rotina; F11 pode iniciar a rotina.
- CORREÇÃO: o tempo entre a última ação e o fim da gravação agora faz parte da volta. Se você parou a gravação aos 10 min com a última ação aos 7, o loop recomeça aos 10. Gravações antigas ganham "Espera final…" no editor.

## 0.9.1
- Cadastrar o jogo detectado guarda o place id e o universe id juntos e sugere o nome (consulta a API pública do Roblox; se falhar, pergunta).
- Um jogo reconhecido por um dos ids aprende sozinho o outro.

## 0.9.0
- Jogos do Roblox: página "Jogos" com "Roblox (geral)" + um perfil por jogo (botões, regras, gravação e opções próprios; o jogo soma ao geral e vence se o nome for igual). Perfis antigos movidos automaticamente.
- Reconhecimento do jogo: pelos logs do Roblox (experimental), por PNGs de assinatura na tela ou à mão; troca rápida pelo menu "🎮 jogo" e pela bandeja; coletor de pistas que traz só as linhas úteis dos logs.
- Estatísticas por jogo (voltas/hora, tempo por volta, cliques por botão) com exportação CSV.
- Menu da bandeja: pausar/continuar o loop, reproduzir/gravar, som e troca de jogo.
- Sons: sino, gota, marimba, discreto ou seu .wav; volume ajustável, vale na hora mesmo durante a execução.
- Atualização baixada em segundo plano; instala quando você quiser, com o programa parado (ele pergunta) ou ao fechar. Janela "O que mudou" depois de atualizar.
- Mensagens de erro claras em português (sem internet, servidor fora do ar, muitas tentativas, pacote inválido, disco cheio).

## 0.8.0
- Atualizar não exige mais convite nem chave: o programa já vem com o endereço do servidor.
- Página pública de download (/download) com o programa pronto para usar.
- Opção "Receber também versões beta" em Configurações → Atualizações.

## 0.6.0
- Servidor de atualizações próprio: o programa verifica, baixa e instala versões novas, assinadas pelo administrador.
- Atualização segura: confere assinatura e SHA-256, faz backup, testa a versão nova e volta sozinha se ela não abrir.
- Convite por amigo (importar em Configurações), canais estável/beta e versão mínima obrigatória.
- Enviar relatório de problema (só com a sua confirmação).
- Aviso no menu quando há versão nova; verificação opcional ao abrir.

## 0.5.0
- Detecção de tela travada, reconexão automática, aviso de resolução/DPI.
- Editor de gravação, marcadores de verificação, atalhos configuráveis, bandeja, histórico, notificações.
