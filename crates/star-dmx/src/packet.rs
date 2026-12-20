//! Construction des paquets DMX, sans réseau : fonctions pures.

use std::net::Ipv4Addr;

/// Paquet Art-Net `ArtDmx` : 18 octets d'en-tête puis les canaux (longueur paire, 2 à 512).
pub fn artnet(universe: u16, seq: u8, data: &[u8]) -> Vec<u8> {
    let mut len = data.len().clamp(2, 512);
    if len % 2 == 1 {
        len += 1;
    }
    let mut p = Vec::with_capacity(18 + len);
    p.extend_from_slice(b"Art-Net\0");
    p.extend_from_slice(&0x5000u16.to_le_bytes()); // OpDmx
    p.extend_from_slice(&[0, 14]); // version du protocole
    p.push(seq);
    p.push(0); // port physique
    p.extend_from_slice(&(universe & 0x7fff).to_le_bytes());
    p.extend_from_slice(&(len as u16).to_be_bytes());
    p.extend(data.iter().copied().chain(std::iter::repeat(0)).take(len));
    p
}

/// Adresse de multidiffusion sACN d'un univers : 239.255.<haut>.<bas>.
pub fn sacn_multicast(universe: u16) -> Ipv4Addr {
    Ipv4Addr::new(239, 255, (universe >> 8) as u8, universe as u8)
}

/// Identifiant de l'émetteur sACN (CID) : fixe, tiré du nom (même source = même CID).
fn cid(name: &str) -> [u8; 16] {
    let mut c = [0u8; 16];
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for (i, b) in name.bytes().chain(*b"CueStar").enumerate() {
        h ^= b as u64 + i as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
        c[i % 16] ^= (h >> 24) as u8;
    }
    c[6] = (c[6] & 0x0f) | 0x40; // version 4
    c[8] = (c[8] & 0x3f) | 0x80;
    c
}

/// Paquet sACN (E1.31) de 638 octets : 512 canaux, priorité 100.
pub fn sacn(universe: u16, seq: u8, name: &str, data: &[u8]) -> Vec<u8> {
    let mut p = vec![0u8; 638];
    // Couche racine.
    p[0..2].copy_from_slice(&0x0010u16.to_be_bytes());
    p[4..16].copy_from_slice(b"ASC-E1.17\0\0\0");
    p[16..18].copy_from_slice(&(0x7000u16 | (638 - 16) as u16).to_be_bytes());
    p[18..22].copy_from_slice(&4u32.to_be_bytes()); // VECTOR_ROOT_E131_DATA
    p[22..38].copy_from_slice(&cid(name));
    // Couche de trame.
    p[38..40].copy_from_slice(&(0x7000u16 | (638 - 38) as u16).to_be_bytes());
    p[40..44].copy_from_slice(&2u32.to_be_bytes()); // VECTOR_E131_DATA_PACKET
    let n = name.as_bytes();
    let n = &n[..n.len().min(63)];
    p[44..44 + n.len()].copy_from_slice(n);
    p[108] = 100; // priorité
    p[111] = seq;
    p[113..115].copy_from_slice(&universe.to_be_bytes());
    // Couche DMP.
    p[115..117].copy_from_slice(&(0x7000u16 | (638 - 115) as u16).to_be_bytes());
    p[117] = 2; // VECTOR_DMP_SET_PROPERTY
    p[118] = 0xa1;
    p[121..123].copy_from_slice(&1u16.to_be_bytes()); // incrément d'adresse
    p[123..125].copy_from_slice(&513u16.to_be_bytes()); // compte de propriétés
    p[125] = 0; // code de départ
    // Canaux : p[125] est le code de départ ; le canal 1 est à l'octet 126.
    for (i, v) in data.iter().take(512).enumerate() {
        p[126 + i] = *v;
    }
    p
}

/// Trame « Send DMX » de l'Enttec DMX USB Pro (étiquette 6) : code de départ puis 512 canaux.
pub fn enttec_pro(data: &[u8]) -> Vec<u8> {
    let n = 513u16;
    let mut p = Vec::with_capacity(518);
    p.push(0x7e);
    p.push(6);
    p.extend_from_slice(&n.to_le_bytes());
    p.push(0); // code de départ
    p.extend(data.iter().copied().chain(std::iter::repeat(0)).take(512));
    p.push(0xe7);
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artnet_en_tete_et_longueur_paire() {
        let p = artnet(0x1234, 9, &[1, 2, 3]);
        assert_eq!(&p[..8], b"Art-Net\0");
        assert_eq!(&p[8..10], &[0x00, 0x50]);
        assert_eq!(p[12], 9);
        assert_eq!(&p[14..16], &[0x34, 0x12]);
        assert_eq!(&p[16..18], &[0, 4]); // 3 canaux arrondis à 4
        assert_eq!(&p[18..], &[1, 2, 3, 0]);
        assert_eq!(artnet(0, 0, &[0; 512]).len(), 18 + 512);
    }

    #[test]
    fn sacn_taille_et_champs() {
        let mut d = vec![0u8; 512];
        d[0] = 11;
        d[511] = 99;
        let p = sacn(300, 5, "X", &d);
        assert_eq!(p.len(), 638);
        assert_eq!(&p[113..115], &[1, 44]);
        assert_eq!(p[111], 5);
        assert_eq!(p[126], 11);
        assert_eq!(p[637], 99);
        assert_eq!(sacn_multicast(300), Ipv4Addr::new(239, 255, 1, 44));
        // Même nom, même identifiant ; autre nom, autre identifiant.
        assert_eq!(cid("A"), cid("A"));
        assert_ne!(cid("A"), cid("B"));
    }

    #[test]
    fn enttec_trame() {
        let p = enttec_pro(&[7, 8]);
        assert_eq!(p.len(), 518);
        assert_eq!(&p[..5], &[0x7e, 6, 0x01, 0x02, 0]);
        assert_eq!(&p[5..7], &[7, 8]);
        assert_eq!(p[517], 0xe7);
    }
}
