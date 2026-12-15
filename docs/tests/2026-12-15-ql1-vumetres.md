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

## Autres blocs du flux SysEx (sonde du 15/12/2026, lecture seule)

Chaque demande `F0 43 30 3E 19 21 <bloc> 7F 00 00 58 F7` ouvre un flux ; une demande de bloc N
ouvre aussi, sur la même connexion, les blocs de numéro inférieur déjà vus. Blocs qui répondent :
00, 01, 02, 03, 04, 05, 0A, 0E, 0F, 10, 1E, 1F ; les autres ne répondent pas (06 à 09, 0B à 0D,
11, 20, 21, 30).

| Bloc | Longueur | Forme | Contenu probable |
|---|---|---|---|
| 00 | 880 | 88 × 10 octets (8 échantillons + 2 d'état) | enreg. 0-31 : voies mono (état `33 7E`) ; 32-71 : 40 enreg. d'état `7E 7E` (voies stéréo, matrices ?) ; 72-87 : 16 enreg. d'état `33 7E` (les 16 mix ?) |
| 01 | 144 | 24 × 6 octets (5 échantillons + `7E`) | **24 = nombre de valeurs de `MIXER:Current/Mix/PostOn`** (protocole texte) : les mix |
| 02 | 48 | 8 × 6 octets | **8 = nombre de valeurs de `Mtrx/PostOn`** : les matrices |
| 03 | 18 | 3 × 6 octets | 3 sorties stéréo/mono (St L, St R, Mono) : du signal y passe quand une voie est envoyée au stéréo |
| 04 | 4 | 4 octets | même chose, un octet par sortie (`52 52 00 52` pendant un -24 dB) |
| 0F | 128 | octets à `7E`/`7F` constants | états, pas des niveaux |
| 05, 0A, 0E, 10, 1E, 1F | 6, 48, 32, 24, 352, 1408 | tous à 0 sans signal | non identifiés (réduction de gain des dynamiques ?) |

**Certitude** : les longueurs 24 et 8 des blocs 01 et 02 collent exactement aux 24 mix et 8
matrices du protocole texte, et le bloc 03 suit le signal envoyé au stéréo ; l'ordre des
enregistrements (mix 1 = premier) reste à confirmer. **Pas confirmé** : aucun signal sur un mix
pendant les essais (envois de la voie 1 vers les mix à -∞), donc aucun octet des blocs 00 (72-87),
01 et 02 n'a bougé.

**Pour trancher** : avec du bruit rose sur la voie 1, monter son envoi vers le **mix 1** (puis le
mix 3, à un niveau différent), un repère par geste. Il suffira de voir quel enregistrement du
bloc 01 (et du bloc 00) suit chaque envoi. Attention : la console refuse de nouvelles connexions
quand on enchaîne beaucoup de sockets courts ; une seule connexion suffit (jamais plus d'une par
essai).
