//! Fala com o Windows: mouse e teclado reais (SendInput), janelas e estado das teclas.
//! As partes portáteis (nomes de tecla, trajetória do mouse) compilam em qualquer sistema e
//! têm teste; o resto (`sistema`) só existe no Windows e é validado pelo CI e no PC.

pub mod controle;
pub mod instalar;
pub mod teclas;
pub mod trajeto;

#[cfg(windows)]
pub mod auto;

#[cfg(windows)]
pub mod aviso;

#[cfg(windows)]
pub mod captura;

#[cfg(windows)]
pub mod ocr;

#[cfg(windows)]
pub mod roda;

#[cfg(windows)]
pub mod sistema;

#[cfg(windows)]
pub mod mundo;

#[cfg(windows)]
pub mod rede;
