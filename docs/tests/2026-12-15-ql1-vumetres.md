# QL1 (V5.91a) : vu-mètres, 15/12/2026

Capture de CL/QL Editor (TCP 50000) avec `tools/capture-consoles/capture.bat`, puis essai direct.

- Le protocole texte (TCP 49280) ne connaît que `MIXER:Current/Mix/PostOn` (24 valeurs) et
  `MIXER:Current/Mtrx/PostOn` (8), en hexadécimal, silence = `1f`.
- Les voies d'entrée passent par SysEx sur TCP 50000 : demande `F0 43 30 3E 19 21 <bloc> 7F 00 00 58 F7`
  (bloc 00 ; 1E donne des zéros), à renouveler toutes les 4 à 8 s ; réponse `F0 43 10 3E 19 21 00 7F 00`
  + 88 enregistrements de 10 octets + `F7`, une dizaine de fois par seconde. Aucune ouverture de
  session nécessaire.
- Enregistrement : 8 échantillons de niveau + 2 octets d'état. Voie 1 = enregistrement 0.
  Niveau ≈ 127 + 4/3 × dBFS : rose -12 dB → 0x6d à 0x70, sinusoïde -24 dB → 0x5f, silence 0.
- Pas encore identifié : les enregistrements au-delà des 40 voies (mix, ST ?), le bloc 1E.
- À contrôler : les voies stéréo de la QL1 (positions 33 à 40), pic ou crête.
