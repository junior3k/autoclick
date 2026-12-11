//! Núcleo do Autoclick em Rust.
//!
//! Tudo aqui é lógica pura: lê e grava os mesmos arquivos do Autoclick em Python
//! (`rotina.json`, `botoes.json`, `jogo.json`...) e se comporta do mesmo jeito.
//! Nada toca no mouse, na tela ou na janela: isso fica nos outros crates.

pub mod alvo;
pub mod atalho;
pub mod botoes;
pub mod condicoes;
pub mod historico;
pub mod png;
pub mod texto;
pub mod visao;
pub mod jogos;
pub mod lancamento;
pub mod site;
pub mod atualizacao;
pub mod config_gui;
pub mod cripto;
pub mod edicao;
pub mod gravacao;
pub mod py;
pub mod ferramentas;
pub mod regras;
pub mod robustez;
pub mod reproducao;
pub mod rotina_exec;
pub mod pastas;
pub mod scripts;
pub mod som;
pub mod varredura;
pub mod rotina;
