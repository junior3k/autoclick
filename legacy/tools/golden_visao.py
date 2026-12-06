"""Gera cena/recortes sintéticos e a resposta do OpenCV para os testes de visão do Rust."""
import json
from pathlib import Path

import cv2
import numpy as np

SAIDA = Path(__file__).resolve().parent.parent.parent / "rust" / "core" / "tests" / "golden" / "visao"
SAIDA.mkdir(parents=True, exist_ok=True)
rng = np.random.default_rng(7)


def cena(w, h):
    img = np.full((h, w, 3), (60, 50, 40), np.uint8)
    for _ in range(40):
        x, y = int(rng.integers(0, w - 40)), int(rng.integers(0, h - 30))
        cv2.rectangle(img, (x, y), (x + int(rng.integers(10, 40)), y + int(rng.integers(8, 30))),
                      tuple(int(v) for v in rng.integers(0, 255, 3)), -1)
    return img


def botao(rot, cor):
    b = np.full((34, 90, 3), cor, np.uint8)
    cv2.rectangle(b, (0, 0), (89, 33), (255, 255, 255), 2)
    cv2.line(b, (10, 8), (80, 26), (0, 0, 0), 3)
    cv2.circle(b, (20 + rot * 15, 17), 6, (0, 200, 255), -1)
    return b


a, b = botao(0, (200, 90, 30)), botao(2, (30, 160, 60))
img = cena(900, 600)
img[100:134, 150:240] = a
img[300:334, 600:690] = b
cv2.imwrite(str(SAIDA / "cena.png"), img)
cv2.imwrite(str(SAIDA / "a.png"), a)
cv2.imwrite(str(SAIDA / "b.png"), b)
peq = cv2.resize(img, None, fx=0.7, fy=0.7, interpolation=cv2.INTER_AREA)
cv2.imwrite(str(SAIDA / "cena07.png"), peq)

def mt(base, t, gray):
    if gray:
        base, t = cv2.cvtColor(base, cv2.COLOR_BGR2GRAY), cv2.cvtColor(t, cv2.COLOR_BGR2GRAY)
    r = cv2.matchTemplate(base, t, cv2.TM_CCOEFF_NORMED)
    _, mx, _, loc = cv2.minMaxLoc(r)
    return {"x": loc[0], "y": loc[1], "score": float(mx), "w": r.shape[1], "h": r.shape[0],
            "amostra": [float(r[loc[1], loc[0]]), float(r[0, 0]), float(r[r.shape[0] // 2, r.shape[1] // 2])]}

out = {"cor_a": mt(img, a, False), "cor_b": mt(img, b, False), "cinza_a": mt(img, a, True),
       "verdade": {"a": [150, 100], "b": [600, 300]}}
(SAIDA / "casos.json").write_text(json.dumps(out, indent=1))
print(out)
