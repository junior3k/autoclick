// Sem janela de console no Windows em modo release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod atualizador;
mod pag_auto;
mod bandeja;
mod comandos;
mod pag_botoes;
mod pag_edit;
mod pag_ferr;
mod pag_janela;
mod pag_jogos;
mod pag_visao;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(comandos::Estado::novo())
        .invoke_handler(tauri::generate_handler![
            comandos::scripts_listar,
            comandos::jogo_atual,
            comandos::versao,
            comandos::atalhos,
            comandos::script_criar,
            comandos::script_duplicar,
            comandos::script_renomear,
            comandos::script_apagar,
            comandos::script_importar,
            comandos::rotina_obter,
            comandos::rotina_salvar,
            comandos::rotina_simular,
            comandos::gravar_iniciar,
            comandos::gravar_parar,
            comandos::som_ouvir,
            comandos::selecao_definir,
            atualizador::atualizacao_info,
            atualizador::atualizacao_verificar,
            atualizador::atualizacao_instalar,
            atualizador::atualizacao_reverter,
            atualizador::atualizacao_diagnostico,
            atualizador::app_pronto,
            atualizador::novidades_obter,
            pag_botoes::botoes_listar,
            pag_botoes::botoes_obter,
            pag_botoes::botoes_salvar,
            pag_botoes::botoes_remover,
            pag_botoes::botoes_desfazer,
            pag_botoes::botoes_validar,
            pag_botoes::botoes_fluxo_salvar,
            pag_botoes::botoes_abrir_pasta,
            pag_auto::auto_iniciar,
            pag_auto::auto_previsualizar,
            pag_auto::auto_testar_aviso,
            pag_janela::janelas_listar,
            pag_edit::edit_carregar,
            pag_edit::edit_operar,
            pag_edit::edit_salvar,
            pag_edit::edit_passo, pag_edit::edit_voltar,
            pag_edit::edit_passo_soltar,
            pag_edit::edit_nome_da_tecla,
            pag_ferr::ferr_info,
            pag_ferr::ferr_capturar,
            pag_ferr::ferr_recortar,
            pag_ferr::ferr_destino,
            pag_ferr::ferr_medir,
            pag_ferr::ferr_queda,
            pag_ferr::ferr_mapa,
            pag_ferr::ferr_diagnostico,
            pag_jogos::jogos_listar,
            pag_jogos::jogos_usar,
            pag_jogos::jogos_novo,
            pag_jogos::jogos_apagar,
            pag_jogos::jogos_opcoes_salvar,
            pag_jogos::jogos_ids_salvar,
            pag_jogos::jogos_detectar_logs,
            pag_jogos::jogos_detectar_tela,
            pag_jogos::jogos_nome_sugerido,
            pag_jogos::jogos_pistas,
            pag_jogos::jogos_estatisticas,
            pag_jogos::jogos_exportar,
            pag_visao::visao_testar,
            pag_visao::visao_texto,
            comandos::historico_obter,
            comandos::historico_exportar,
            comandos::historico_limpar,
            comandos::atalho_capturar,
            comandos::som_escolher_arquivo,
            comandos::reproduzir,
            comandos::pausar,
            comandos::parar,
            comandos::rotina_iniciar,
            comandos::config_obter,
            comandos::config_definir,
        ])
        .setup(|app| {
            use tauri::Manager;
            let e = app.state::<comandos::Estado>();
            e.atualizar_coord();
            e.atualizar_atalhos();
            comandos::vigiar_atalhos(app.handle().clone(), e.ctl.clone());
            comandos::vigiar_mouse(app.handle().clone(), e.coord.clone());
            pag_jogos::vigiar(app.handle().clone());
            bandeja::criar(app.handle())?;
            Ok(())
        })
        // Com o ícone na bandeja ligado, fechar (X) só esconde a janela; "Sair" do menu encerra de verdade.
        .on_window_event(|janela, ev| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = ev {
                use tauri::Manager;
                let e = janela.app_handle().state::<comandos::Estado>();
                if bandeja::ligada(&autoclick_core::config_gui::ler(&e.config_json())) {
                    api.prevent_close();
                    let _ = janela.hide();
                    // Avisa que o programa continua rodando (senão parece que fechou): balão do Windows, em outra thread.
                    std::thread::spawn(|| {
                        let _ = autoclick_win::aviso::notificar("Enviado para a bandeja", "Para abrir de novo, clique no ícone perto do relógio.");
                    });
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o Autoclick");
}
