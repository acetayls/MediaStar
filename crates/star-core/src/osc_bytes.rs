//! Contrôle d'un datagramme OSC avant son décodage, sans dépendance OSC.

/// Profondeur maximale de paquets groupés (`#bundle`) acceptée. Les décodeurs OSC descendent
/// récursivement dans les paquets groupés : un datagramme de 64 Ko peut en emboîter des
/// milliers et faire déborder la pile, ce qui arrête tout le processus.
pub const MAX_BUNDLE_DEPTH: usize = 8;

/// Vrai si le datagramme n'emboîte pas plus de [`MAX_BUNDLE_DEPTH`] paquets groupés. Un paquet
/// mal formé passe : le décodeur le refusera lui-même.
pub fn nesting_ok(datagram: &[u8]) -> bool {
    depth_ok(datagram, 0)
}

fn depth_ok(p: &[u8], depth: usize) -> bool {
    if !p.starts_with(b"#bundle\0") {
        return true;
    }
    if depth >= MAX_BUNDLE_DEPTH {
        return false;
    }
    // « #bundle\0 », repère de temps (8 octets), puis éléments : taille sur 4 octets, contenu.
    let mut i = 16;
    while i + 4 <= p.len() {
        let size = u32::from_be_bytes([p[i], p[i + 1], p[i + 2], p[i + 3]]) as usize;
        i += 4;
        let Some(end) = i.checked_add(size).filter(|&e| e <= p.len()) else {
            return true;
        };
        if !depth_ok(&p[i..end], depth + 1) {
            return false;
        }
        i = end;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundle(inner: &[u8]) -> Vec<u8> {
        let mut b = b"#bundle\0".to_vec();
        b.extend([0u8; 8]);
        b.extend((inner.len() as u32).to_be_bytes());
        b.extend(inner);
        b
    }

    #[test]
    fn deep_bundles_are_refused() {
        let msg = b"/go\0,\0\0\0".to_vec();
        assert!(nesting_ok(&msg));
        let mut p = msg.clone();
        for _ in 0..MAX_BUNDLE_DEPTH {
            p = bundle(&p);
        }
        assert!(nesting_ok(&p), "{MAX_BUNDLE_DEPTH} niveaux acceptés");
        assert!(!nesting_ok(&bundle(&p)), "un de plus refusé");
        let mut deep = msg;
        for _ in 0..3000 {
            deep = bundle(&deep);
        }
        assert!(!nesting_ok(&deep));
        assert!(
            nesting_ok(b"#bundle\0\0\0\0\0\0\0\0\0\0\0\0\xff"),
            "mal formé : laissé au décodeur"
        );
    }
}
