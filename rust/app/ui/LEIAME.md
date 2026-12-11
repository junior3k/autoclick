# Interface do Autoclick (Tauri) — HTML, CSS e JS puros

Sem frameworks, sem bibliotecas, sem npm, sem CDN. Só arquivos escritos à mão e a fonte Inter (assets/fontes, licença junto).

- `index.html` — estrutura geral (menu, topo, página, console).
- `css/tema.css` — cores e fontes em variáveis; escuro (padrão) e claro (`?tema=claro`).
- `css/app.css`, `css/gravar.css` — componentes e página.
- `js/main.js` — navegação, topo, estado, console. `js/estado.js` — estado compartilhado.
- `js/paginas/gravar.js` — página Gravar (uma página = um módulo).
- `js/api.js` — ponte com o Rust. Dentro do Tauri usa `window.__TAURI__`; no navegador usa `js/mock.js`.

## Ver no navegador
`python3 -m http.server 8765` nesta pasta e abrir `http://localhost:8765/index.html`
(módulos ES não carregam por `file://`).

## Contrato com o Rust (comandos Tauri)
| Comando | Argumentos | Retorno |
| --- | --- | --- |
| `scripts_listar` | — | `[{nome, eventos, segundos}]` |
| `jogo_atual` | — | `{nome}` |
| `atalhos` | — | `{pausar, parar, gravar, reproduzir}` (ex.: "F8") |
| `gravar_iniciar` / `gravar_parar` | `nome` / — | — |
| `reproduzir` | `nome, modo ("uma"\|"n"\|"loop"), voltas` | — |
| `pausar` / `parar` | — | — |
| `script_criar` / `script_duplicar` | `nome` | nome final |
| `script_renomear` | `de, para` | — |
| `script_apagar` | `nome` (guarda `.bak`) | — |
| `script_importar` | — (o Rust abre o seletor) | nome ou null |

Evento `motor` (Rust → JS): `{tipo:"estado", estado:"parado|gravando|reproduzindo|pausado"}` ou `{tipo:"log", hora:"HH:MM:SS", texto}`.

## Página Rotinas (parte 3)

Comandos novos (uma rotina por jogo, `rotina.json`):

- `rotina_obter` → objeto da rotina (`itens`, `intervalos`, `voltas`, `pausa_entre_scripts`, `pausa_volta`, campos desconhecidos preservados)
- `rotina_salvar(rot)` → grava com `rotina::salvar` e devolve a lista de problemas de `rotina::validar` (vazia = ok)
- `rotina_simular(rot)` → `rotina::simular(...)` como `[[segundos, texto], ...]` (duração dos scripts vem das gravações)
- `rotina_iniciar` → `rotina_exec::executar_arquivo` numa thread; o progresso chega pelo evento `motor`

## Estado do casco Tauri (parte 5)

`app/src/comandos.rs` implementa todos os comandos acima, inclusive gravar, reproduzir, pausar, parar e iniciar rotina.
F8 (pausa) e F9 (parar) valem em qualquer janela. A **visão não está nesta versão**: marcadores e esperas de botão
são ignorados com um aviso, e os cliques são gravados sem nome de botão. Entra numa versão futura.
O casco só compila no Windows (CI: `.github/workflows/rust.yml`); no Linux use `cargo test` (core e win).

## Configurações e coordenadas do mouse (parte 6)

- `config_obter` → conteúdo de `autoclick_gui.json` (campos desconhecidos preservados)
- `config_definir(chave, valor)` → grava e devolve o arquivo; só aceita `tema` (`escuro`|`claro`) e `coordenadas` (`topo`|`rodape`|`oculto`)
- evento `motor` `{tipo:"mouse", x, y}` ~15×/s, só quando a posição muda e `coordenadas` ≠ `oculto`
- O Python ignora a chave `coordenadas` e a apaga ao salvar o arquivo dele (convivência durante a migração).

## Parte 7: atalhos, sons e pastas
- `atalhos` → `{pausar, parar, gravar, reproduzir}` com o nome da tecla ("F8", "Q", "Espaço"…).
- `atalho_capturar` → espera uma tecla (10 s) e devolve o nome, ou `null` (Esc/tempo). Pausa os atalhos globais enquanto espera.
- `selecao_definir {nome, modo, voltas}`: a página Gravar diz o que está marcado; F10/F11 agem nisso.
- `som_ouvir {evento}` e `som_escolher_arquivo`: botões "Ouvir" e "Escolher…" dos sons.
- Pastas ao lado do executável: `config/autoclick_gui.json` e `jogos/geral/{rotina.json,gravacoes/}` (o core move os arquivos soltos antigos: `pastas::migrar`).

## Parte 8: histórico
- `historico_obter` → `{totais:{sessoes,acoes,partidas,falhas,segundos}, por_dia:[["MM/DD",n]×7], sessoes:[…200 mais novas primeiro]}`.
- `historico_exportar` abre "Salvar como" e grava o CSV (`;`, com BOM); devolve o caminho ou `null`.
- `historico_limpar` apaga `historico/sessoes.jsonl`.
- Quem registra é o `em_segundo_plano` (comandos.rs): modo gravar/reproduzir/rotina, motivo `concluído` | `parado` | `erro: …`, ações = cliques contados pelo `Controle` (na gravação, os eventos que não são teclas).

## Parte 9: atualizador (parte A, só lógica)
- `core::cripto`: SHA-256, SHA-512 e verificação Ed25519 em Rust puro (conferidos contra o Python em `rust/core/tests/golden/cripto.json`, gerado por `legacy/tools/golden_cripto.py`).
- `core::atualizacao`: lê o `manifesto.json` do site (artefato `rust-exe`), compara versões, confere assinatura, links permitidos e o pacote baixado (tamanho + SHA-256). Mesmo formato assinado do Python (`autoclick-v1|versão|artefato|sha256|tamanho`).
- Falta (parte B): baixar pelo WinHTTP, trocar o `.exe` com volta atrás, chave/URL embutidas no build e a tela em Configurações > Manutenção.

## Parte 10: atualizador (parte B)
Comandos: `atualizacao_info` (versão, se há chave/site, se dá para reverter, oferta guardada), `atualizacao_verificar` (consulta `<site>/manifesto.json`, devolve a oferta), `atualizacao_instalar` e `atualizacao_reverter` (trocam o .exe; a versão nova confirma chamando `app_pronto`, senão há retorno automático), `novidades_obter` (notas da versão recém-instalada, lidas uma vez). Evento do motor `{tipo:"atualizacao", feito, total}` durante o download. A nova instância é aberta com `--confirmar ARQUIVO`.
Plano B: `atualizacao_verificar` tenta `<site>/manifesto.json` e, se falhar, a Release mais nova do GitHub que tenha `manifesto-rust.json` (repositório embutido via `AC_GITHUB_REPO`, definido pelo workflow publicar-rust). A assinatura é conferida do mesmo jeito.

## Parte 11: combinações de atalho e Ajuda
Atalho é texto canônico ("Ctrl+Shift+G", "F9"; `core/atalho.rs`) e vira número no Windows (`teclas::empacotar_texto`: tecla nos 16 bits de baixo + bits de Ctrl/Alt/Shift). `atalho_capturar` emite `{tipo:"atalho", texto}` com as teclas já seguradas e devolve o atalho pronto. A página Ajuda é `js/paginas/ajuda.js` (textos dentro do arquivo).

## Parte 12: bandeja
`app/src/bandeja.rs`: ícone desenhado em código (bolinha por estado), menu, clique esquerdo mostra a janela. `comandos::emitir_estado` atualiza cor e dica; `config_definir` chama `bandeja::sincronizar`. O X da janela esconde quando `icone_bandeja` está ligado (main.rs, `on_window_event`). O submenu "Jogo" da prévia ficou para quando a página de jogos existir.

## Parte 13: Botões
`core/botoes.rs`: formulário ↔ regra (`regra_para_campos`, `campos_para_regra`, etapas), arquivos (`ler`, `gravar`, `listar_pngs`), `resumo`, `problemas` e `Desfazer`; golden em `tools/golden_botoes.py` (o Rust gera a mesma regra, os mesmos campos e os mesmos erros que `regras_form.py`). Comandos em `app/src/pag_botoes.rs` (`botoes_listar/obter/salvar/remover/desfazer/validar/fluxo_salvar/abrir_pasta`); a pasta é a do jogo escolhido (`jogos/<jogo>/botoes` e `botoes.json`). Interface em `js/paginas/botoes.js` com dois layouts (`bot_layout` no localStorage: simples, padrão, ou completo).

## 14. Testar visão (0.26.0)
Botões › Mais › "Testar visão…" chama `visao_testar`: captura a janela do jogo (config `janela`) ou a tela inteira, acha as imagens da pasta `botoes/` com `core::visao::detectar_imagens` (multi-escala) e devolve a foto reduzida (data URL PNG) com caixas verdes, a lista de achados (confiança, centro em coordenadas de tela, escala) e os não achados. Imagens que não são PNG válidas vão em `ignorados`.

## 15. Testar texto (0.27.0)
Botões › Mais › "Testar texto (OCR)…" chama `visao_texto(textos)`: captura a janela, lê com `autoclick_win::ocr::ler_linhas` (Windows.Media.Ocr, duas passadas: normal e invertida, ampliando 2×) e procura com `core::texto::procurar`. Devolve a foto com caixas verdes, os achados, os não achados e as palavras lidas.

## 16. Automático (0.28.0)
- `auto_iniciar` → liga o laço do modo Automático numa thread (mesma fase "reproduzindo": Pausar/Parar/F8/F9 valem). Lê do `autoclick_gui.json`: `modo_auto` (`imagem`|`texto`|`auto`), `confianca`, `intervalo`, `cooldown`, `variacao`, `escala`, `palavras`, `max_cliques`, `duracao_auto`, `janela_max`, `inatividade`, `ao_travar`, `log`, `janela`; regras e `_fluxo` do `botoes.json` do jogo (somadas às do geral).
- `auto_previsualizar` → uma foto, sem clicar: `{origem, modo, largura, altura, ms, escala, achados:[{nome, confianca, x, y, acao, escala}], imagem}`.
- Eventos do `motor` (ouvidos por `estado.js` › `aoAuto`, sem mexer no console): `auto_status` (~1/s: `segundos, partida, acoes, ultimo, etapa, escala, avisos`), `auto_previa` (~1/s, foto de 640 px com os achados em verde) e `auto_fim` (`motivo, acoes, partidas, cliques, arrastos, falhas, avisos`).
- A página `paginas/automatico.js` guarda o layout (`simples`|`completo`) em `localStorage`; cada controle grava na hora com `config_definir`.
- Núcleo: `core/condicoes.rs`, `core/varredura.rs` (trait `Cenario`, testado com um cenário falso em `core/tests/varredura.rs`) e `win/auto.rs` (captura GDI, OCR, mouse real).

## 17. Segurança do Automático (0.29.0)
- Novas chaves do `autoclick_gui.json`: `tela_parada` (segundos, 0 = desligado; segue `ao_travar`), `relatorio` (caminho; `.json` = dados, outro = texto), `notificar_windows` (bool, padrão ligado), `webhook` (URL http(s) ou `telegram:TOKEN@CHAT_ID`).
- `auto_testar_aviso` → manda um teste pelos canais ligados e devolve `{windows, webhook}`, cada um `{usado, ok, mensagem}`.
- Motivo de fim novo: `tela parada`. O relatório é gravado ao fim de qualquer sessão.

## 18. Jogos (0.30.0)
- `jogos_listar` → `{atual, nome_atual, jogos:[{slug,nome,ids,assinatura,botoes,geral,opcoes}], detectar_jogo}`. `jogos_usar(slug)`, `jogos_novo(nome, ids?)` (cria e usa), `jogos_apagar(slug)` (move para `jogos/_apagados`) devolvem a lista nova; só funcionam com o programa parado.
- `jogos_ids_salvar(slug, ids, assinatura)` (textos separados por vírgula), `jogos_opcoes_salvar`, `jogos_detectar_logs` / `jogos_detectar_tela` → `{mensagem, lista}`, `jogos_nome_sugerido` → `{ids, nome?}`, `jogos_pistas`, `jogos_estatisticas` → `{linhas, top}`, `jogos_exportar` (diálogo de salvar).
- Evento `{tipo:"jogo", nome}` quando o jogo em uso muda (inclusive pela detecção automática): o topo e a página Jogos se atualizam.
- Chaves novas do `autoclick_gui.json`: `jogo` ("" = Roblox geral) e `detectar_jogo` (bool).

## 19. Ferramentas (0.31.0)
- `ferr_info` → botões, quem arrasta, âncoras, janela, confiança e espera padrão. `ferr_capturar(atraso?)` esconde o programa, espera, fotografa e devolve `{largura, altura, origem, imagem}` (data URL reduzida a 1400 px; as coordenadas voltam em pixels da foto real).
- `ferr_recortar(nome, x, y, w, h, substituir)` → `{existe}` ou `{salvo, ocorrencias, certeza, avisos, ...}`. `ferr_destino(nome, x, y, ancora?)` grava o destino na regra. `ferr_medir(nome, passo)` (passos `normal`, `cinza`, `hover`) → `{saturacao}`; `ferr_queda(nome, normal, cinza, hover?, gravar)` → `{valor, avisos, gravado}`.


## 20. Mapa de regras e Diagnóstico (0.32.0)
- `ferr_mapa(atraso?)` → `{largura, altura, origem, vista_largura, vista_altura, imagem, achados:[{nome,x,y,w,h,certeza,acao,auto}], destinos:[{nome, visivel, de?, x?, y?, motivo?}]}`. Coordenadas em pixels da foto real; a página desenha caixas, setas e rótulos num canvas.
- `ferr_diagnostico()` → `{linhas:[{nivel:"ok"|"aviso"|"erro", texto}], arquivo}`; grava `diagnostico.txt` na pasta do programa.

## 21. Publicação em Rust (0.33.0)
- `rust/xtask` (não faz parte do programa): `gerar-chave [--escrever] [--url U]`, `conferir-tag --tag vX.Y.Z`, `montar-release --tag vX.Y.Z --exe CAMINHO [--saida PASTA] [--repo USUARIO/REPO]`. A chave privada vem de `AC_CHAVE_PRIVADA`. A lógica pura está em `core/src/lancamento.rs` e a assinatura Ed25519 em `core/src/cripto.rs` (`ed25519_chave_publica`, `ed25519_assinar`).
- `gerar-chave --escrever` grava `rust/app/publicacao.json` (`chave_publica`, `servidor_url`), que o `build.rs` do app lê (as variáveis `AC_CHAVE_PUBLICA` e `AC_SERVIDOR_URL` têm prioridade). Desde a 0.40.0 a compilação não depende de nenhum arquivo do Python.

## 22. Ferramentas na página Botões (0.34.0)
- `ui/js/paginas/ferramentas.js` exporta `recortarNovo`, `mostrarMapa`, `escolherDestino` e `calibrarCinza`, usadas pela página Botões e pela aba Ferramentas. Nenhum comando novo no Rust.

## 23. Editor de gravação (0.35.0)
- `core/src/edicao.rs` (porta de `interface/edicao.py`) e comandos `edit_carregar(nome)`, `edit_operar(op, eventos, indices, params)` e `edit_salvar(nome, eventos, cauda)` em `app/src/pag_edit.rs`. A tela (`ui/js/editor_gravacao.js`) guarda a lista e o desfazer/refazer; cada operação manda a lista ao Rust e recebe a nova com as linhas prontas.
- `op`: ver, apagar, duplicar, espera, ajustar, marcador, cortar_antes, cortar_depois. A espera final (`cauda`) é só um número guardado ao salvar.

## 24. Testes das telas (0.42.1)
- `ui/testes/telas.js` roda a interface no navegador com o `js/mock.js` (sem o app): `npm i playwright` uma vez e depois `node rust/app/ui/testes/telas.js`. Sobe o próprio servidor local, imprime OK/FALHOU por checagem e sai com código 1 se algo falhar. Rode antes de cada versão.
