// Ponte única entre a interface e o motor em Rust.
// No app (Tauri) usa os comandos reais; no navegador usa dados de exemplo (mock.js).
// Contrato dos comandos: veja ../LEIAME.md
const t = window.__TAURI__;

function viaTauri() {
  const chamar = (cmd, args) => t.core.invoke(cmd, args);
  return {
    mock: false,
    scripts: () => chamar("scripts_listar"),
    jogo: () => chamar("jogo_atual"),
    versao: () => chamar("versao"),
    atalhos: () => chamar("atalhos"),
    gravar: (nome) => chamar("gravar_iniciar", { nome }),
    gravarParar: () => chamar("gravar_parar"),
    reproduzir: (nome, modo, voltas) => chamar("reproduzir", { nome, modo, voltas }),
    selecao: (nome, modo, voltas) => chamar("selecao_definir", { nome, modo, voltas }),
    pausar: () => chamar("pausar"),
    parar: () => chamar("parar"),
    criar: (nome) => chamar("script_criar", { nome }),
    duplicar: (nome) => chamar("script_duplicar", { nome }),
    renomear: (de, para) => chamar("script_renomear", { de, para }),
    apagar: (nome) => chamar("script_apagar", { nome }),
    importar: () => chamar("script_importar"),
    rotina: () => chamar("rotina_obter"),
    rotinaSalvar: (rot) => chamar("rotina_salvar", { rot }),
    rotinaSimular: (rot) => chamar("rotina_simular", { rot }),
    rotinaIniciar: () => chamar("rotina_iniciar"),
    config: () => chamar("config_obter"),
    configDefinir: (chave, valor) => chamar("config_definir", { chave, valor }),
    atalhoCapturar: () => chamar("atalho_capturar"),
    historico: () => chamar("historico_obter"),
    historicoExportar: () => chamar("historico_exportar"),
    historicoLimpar: () => chamar("historico_limpar"),
    atualizacaoInfo: () => chamar("atualizacao_info"),
    atualizacaoVerificar: () => chamar("atualizacao_verificar"),
    atualizacaoInstalar: () => chamar("atualizacao_instalar"),
    atualizacaoReverter: () => chamar("atualizacao_reverter"),
    pronto: () => chamar("app_pronto"),
    novidades: () => chamar("novidades_obter"),
    botoesListar: () => chamar("botoes_listar"),
    botoesObter: (nome) => chamar("botoes_obter", { nome }),
    botoesSalvar: (nome, campos) => chamar("botoes_salvar", { nome, campos }),
    botoesRemover: (nome) => chamar("botoes_remover", { nome }),
    botoesDesfazer: (refazer) => chamar("botoes_desfazer", { refazer }),
    botoesValidar: () => chamar("botoes_validar"),
    botoesFluxoSalvar: (etapas) => chamar("botoes_fluxo_salvar", { etapas }),
    botoesAbrirPasta: () => chamar("botoes_abrir_pasta"),
    visaoTestar: () => chamar("visao_testar"),
    visaoTexto: (textos) => chamar("visao_texto", { textos }),
    autoIniciar: () => chamar("auto_iniciar"),
    autoPrevisualizar: () => chamar("auto_previsualizar"),
    autoTestarAviso: () => chamar("auto_testar_aviso"),
    somOuvir: (evento) => chamar("som_ouvir", { evento }),
    somArquivo: () => chamar("som_escolher_arquivo"),
    aoEvento: (cb) => t.event.listen("motor", (e) => cb(e.payload)),
  };
}

export const api = t ? viaTauri() : (await import("./mock.js")).criarMock();
