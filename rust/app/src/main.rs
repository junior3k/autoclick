// Sem janela de console no Windows em modo release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod atualizador;
mod comandos;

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
            atualizador::app_pronto,
            atualizador::novidades_obter,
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
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o Autoclick");
}
