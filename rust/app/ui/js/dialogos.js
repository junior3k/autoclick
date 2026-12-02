// Janelas de confirmação e de nome, com o <dialog> nativo.
function abrir(montar) {
  return new Promise((resolver) => {
    const d = document.createElement("dialog");
    montar(d, (v) => { d.close(); d.remove(); resolver(v); });
    d.addEventListener("cancel", (e) => { e.preventDefault(); d.querySelector("[data-cancelar]").click(); });
    document.body.appendChild(d);
    d.showModal();
  });
}

export function confirmar(titulo, texto, { ok = "Confirmar", perigo = false } = {}) {
  return abrir((d, fim) => {
    d.innerHTML = `<h2></h2><p></p><div class="fim"><button class="btn" data-cancelar>Cancelar</button><button class="btn ${perigo ? "perigo" : "pri"}" data-ok></button></div>`;
    d.querySelector("h2").textContent = titulo;
    d.querySelector("p").textContent = texto;
    d.querySelector("[data-ok]").textContent = ok;
    d.querySelector("[data-cancelar]").onclick = () => fim(false);
    d.querySelector("[data-ok]").onclick = () => fim(true);
    d.querySelector("[data-cancelar]").focus();
  });
}

export function pedirNome(titulo, texto, valor = "", { ok: rotuloOk = "Salvar" } = {}) {
  return abrir((d, fim) => {
    d.innerHTML = `<h2></h2><p></p><input class="campo" maxlength="40" aria-label="Nome"><div class="fim"><button class="btn" data-cancelar>Cancelar</button><button class="btn pri" data-ok></button></div>`;
    d.querySelector("h2").textContent = titulo;
    d.querySelector("p").textContent = texto;
    d.querySelector("[data-ok]").textContent = rotuloOk;
    const i = d.querySelector("input");
    i.value = valor;
    const ok = () => { const v = i.value.trim(); if (v) fim(v); };
    d.querySelector("[data-cancelar]").onclick = () => fim(null);
    d.querySelector("[data-ok]").onclick = ok;
    i.addEventListener("keydown", (e) => { if (e.key === "Enter") ok(); });
    i.select();
  });
}
