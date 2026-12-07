//! Sinais compartilhados entre a janela, as teclas globais e o motor (sem tocar no sistema).

use std::sync::atomic::{AtomicBool, AtomicI64, Ordering::SeqCst};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fase {
    Parado,
    Gravando,
    Reproduzindo,
    Pausado,
}

impl Fase {
    /// Texto que a interface espera no evento `estado`.
    pub fn como_texto(self) -> &'static str {
        match self {
            Fase::Parado => "parado",
            Fase::Gravando => "gravando",
            Fase::Reproduzindo => "reproduzindo",
            Fase::Pausado => "pausado",
        }
    }
}

#[derive(Default)]
pub struct Controle {
    parar: AtomicBool,
    pausa: AtomicBool,
    fase: Mutex<Option<Fase>>,
    vks: [AtomicI64; 5],
    /// Enquanto o usuário escolhe um atalho novo, as teclas globais não fazem nada.
    pub capturando: AtomicBool,
    /// Cliques feitos na função em andamento (para o histórico).
    acoes: AtomicI64,
}

impl Controle {
    /// Atalhos globais, na ordem: pausar, parar, gravar, reproduzir, próximo passo (F8, F9, F10, F11, F6 enquanto ninguém escolheu).
    /// Cada um é a tecla mais os modificadores empacotados (veja `teclas::empacotar_texto`).
    pub fn atalhos(&self) -> [i64; 5] {
        let padrao = [0x77, 0x78, 0x79, 0x7A, 0x75];
        std::array::from_fn(|i| match self.vks[i].load(SeqCst) {
            0 => padrao[i],
            v => v,
        })
    }
    pub fn definir_atalhos(&self, vks: [i64; 5]) {
        for (a, v) in self.vks.iter().zip(vks) {
            a.store(v, SeqCst);
        }
    }
    pub fn contar_acao(&self) {
        self.acoes.fetch_add(1, SeqCst);
    }
    pub fn acoes(&self) -> i64 {
        self.acoes.load(SeqCst)
    }
    pub fn pedir_parar(&self) {
        self.parar.store(true, SeqCst);
    }
    pub fn parar_pedido(&self) -> bool {
        self.parar.load(SeqCst)
    }
    /// Alterna a pausa (só vale durante a reprodução). Devolve o valor novo.
    pub fn alternar_pausa(&self) -> bool {
        !self.pausa.fetch_xor(true, SeqCst)
    }
    pub fn pausado(&self) -> bool {
        self.pausa.load(SeqCst)
    }
    pub fn fase(&self) -> Fase {
        self.fase.lock().ok().and_then(|f| *f).unwrap_or(Fase::Parado)
    }
    /// Tenta começar uma tarefa: só se estiver parado. Zera os sinais antigos.
    pub fn comecar(&self, nova: Fase) -> bool {
        let Ok(mut f) = self.fase.lock() else { return false };
        if f.unwrap_or(Fase::Parado) != Fase::Parado {
            return false;
        }
        self.parar.store(false, SeqCst);
        self.pausa.store(false, SeqCst);
        self.acoes.store(0, SeqCst);
        *f = Some(nova);
        true
    }
    pub fn terminar(&self) {
        if let Ok(mut f) = self.fase.lock() {
            *f = Some(Fase::Parado);
        }
        self.parar.store(false, SeqCst);
        self.pausa.store(false, SeqCst);
    }
    /// Fase mostrada na tela: pausado tem prioridade sobre reproduzindo.
    pub fn fase_visivel(&self) -> Fase {
        match self.fase() {
            Fase::Reproduzindo if self.pausado() => Fase::Pausado,
            f => f,
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ciclo() {
        let c = Controle::default();
        assert_eq!(c.fase(), Fase::Parado);
        assert!(c.comecar(Fase::Reproduzindo));
        assert!(!c.comecar(Fase::Gravando), "já ocupado");
        assert!(c.alternar_pausa());
        assert_eq!(c.fase_visivel(), Fase::Pausado);
        assert!(!c.alternar_pausa());
        c.pedir_parar();
        assert!(c.parar_pedido());
        c.terminar();
        assert!(!c.parar_pedido() && c.fase() == Fase::Parado);
        assert!(c.comecar(Fase::Gravando), "limpou os sinais");
        assert!(!c.parar_pedido());
    }
}
