//! Appels COM en liaison tardive (IDispatch) : pas de bibliothèque de types PowerPoint à
//! embarquer, ça marche avec toutes les versions d'Office.

use windows::core::{Interface, BSTR, GUID, PCWSTR};
use windows::Win32::System::Com::{
    CLSIDFromProgID, CoCreateInstance, CoInitializeEx, IDispatch, CLSCTX_LOCAL_SERVER,
    COINIT_APARTMENTTHREADED, DISPATCH_FLAGS, DISPATCH_METHOD, DISPATCH_PROPERTYGET,
    DISPATCH_PROPERTYPUT, DISPPARAMS, EXCEPINFO,
};
use windows::Win32::System::Ole::{GetActiveObject, DISPID_PROPERTYPUT};
use windows::Win32::System::Variant::VARIANT;

/// À appeler une fois par fil qui utilise COM (le fil de PowerPoint).
pub fn init_thread() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

#[derive(Clone)]
pub struct Disp(pub IDispatch);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

impl Disp {
    /// L'objet déjà lancé de ce ProgID s'il existe, sinon un nouveau.
    pub fn attach_or_create(progid: &str) -> Result<Self, String> {
        unsafe {
            let w = wide(progid);
            let clsid: GUID = CLSIDFromProgID(PCWSTR(w.as_ptr()))
                .map_err(|e| format!("{progid} n'est pas installé ({e})"))?;
            let mut unk = None;
            if GetActiveObject(&clsid, None, &mut unk).is_ok() {
                if let Some(u) = unk {
                    if let Ok(d) = u.cast::<IDispatch>() {
                        return Ok(Self(d));
                    }
                }
            }
            let d: IDispatch = CoCreateInstance(&clsid, None, CLSCTX_LOCAL_SERVER)
                .map_err(|e| format!("{progid} : lancement impossible ({e})"))?;
            Ok(Self(d))
        }
    }

    /// L'objet déjà lancé de ce ProgID, sans jamais lancer le programme.
    pub fn attach(progid: &str) -> Result<Self, String> {
        unsafe {
            let w = wide(progid);
            let clsid: GUID = CLSIDFromProgID(PCWSTR(w.as_ptr()))
                .map_err(|e| format!("{progid} n'est pas installé ({e})"))?;
            let mut unk = None;
            GetActiveObject(&clsid, None, &mut unk).map_err(|_| format!("{progid} n'est pas lancé"))?;
            unk.and_then(|u| u.cast::<IDispatch>().ok())
                .map(Self)
                .ok_or_else(|| format!("{progid} : objet inutilisable"))
        }
    }

    /// Un nouvel objet (jamais celui d'un autre programme déjà lancé) : pour les essais.
    #[cfg(test)]
    pub fn create(progid: &str) -> Result<Self, String> {
        unsafe {
            let w = wide(progid);
            let clsid = CLSIDFromProgID(PCWSTR(w.as_ptr()))
                .map_err(|e| format!("{progid} n'est pas installé ({e})"))?;
            let d: IDispatch = CoCreateInstance(&clsid, None, windows::Win32::System::Com::CLSCTX_ALL)
                .map_err(|e| format!("{progid} : création impossible ({e})"))?;
            Ok(Self(d))
        }
    }

    fn invoke(&self, name: &str, flags: DISPATCH_FLAGS, args: &[VARIANT]) -> Result<VARIANT, String> {
        unsafe {
            let w = wide(name);
            let names = [PCWSTR(w.as_ptr())];
            let mut id = 0i32;
            self.0
                .GetIDsOfNames(&GUID::zeroed(), names.as_ptr(), 1, 0x0409, &mut id)
                .map_err(|e| format!("« {name} » inconnu ({e})"))?;
            // IDispatch veut les arguments dans l'ordre inverse.
            let mut rev: Vec<VARIANT> = args.iter().rev().cloned().collect();
            let mut put = DISPID_PROPERTYPUT;
            let mut params = DISPPARAMS {
                rgvarg: if rev.is_empty() { std::ptr::null_mut() } else { rev.as_mut_ptr() },
                rgdispidNamedArgs: std::ptr::null_mut(),
                cArgs: rev.len() as u32,
                cNamedArgs: 0,
            };
            if flags == DISPATCH_PROPERTYPUT {
                params.rgdispidNamedArgs = &mut put;
                params.cNamedArgs = 1;
            }
            let mut result = VARIANT::default();
            let mut exc = EXCEPINFO::default();
            let mut arg_err = 0u32;
            self.0
                .Invoke(
                    id,
                    &GUID::zeroed(),
                    0x0409,
                    flags,
                    &params,
                    Some(&mut result),
                    Some(&mut exc),
                    Some(&mut arg_err),
                )
                .map_err(|e| {
                    let desc = exc.bstrDescription.to_string();
                    if desc.is_empty() {
                        format!("« {name} » : {e}")
                    } else {
                        format!("« {name} » : {desc}")
                    }
                })?;
            Ok(result)
        }
    }

    pub fn get(&self, name: &str) -> Result<VARIANT, String> {
        self.invoke(name, DISPATCH_PROPERTYGET, &[])
    }

    pub fn get_obj(&self, name: &str) -> Result<Disp, String> {
        to_disp(&self.get(name)?)
    }

    pub fn put(&self, name: &str, v: impl Into<VARIANT>) -> Result<(), String> {
        self.invoke(name, DISPATCH_PROPERTYPUT, &[v.into()]).map(|_| ())
    }

    /// Méthode, ou propriété à paramètres (`Item(1)`).
    pub fn call(&self, name: &str, args: &[VARIANT]) -> Result<VARIANT, String> {
        self.invoke(name, DISPATCH_METHOD | DISPATCH_PROPERTYGET, args)
    }

    pub fn call_obj(&self, name: &str, args: &[VARIANT]) -> Result<Disp, String> {
        to_disp(&self.call(name, args)?)
    }
}

pub fn to_disp(v: &VARIANT) -> Result<Disp, String> {
    IDispatch::try_from(v)
        .map(Disp)
        .map_err(|e| format!("objet attendu ({e})"))
}

pub fn to_i32(v: &VARIANT) -> Result<i32, String> {
    i32::try_from(v).map_err(|e| format!("entier attendu ({e})"))
}

pub fn to_string(v: &VARIANT) -> Result<String, String> {
    BSTR::try_from(v)
        .map(|b| b.to_string())
        .map_err(|e| format!("texte attendu ({e})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le dictionnaire de Windows (Scripting.Dictionary) sert d'objet d'essai : présent partout,
    /// il a des méthodes, des propriétés et une propriété à paramètre, comme PowerPoint.
    #[test]
    fn liaison_tardive() {
        init_thread();
        let d = Disp::create("Scripting.Dictionary").expect("Scripting.Dictionary");
        // Propriété en écriture (permise seulement tant que le dictionnaire est vide).
        d.put("CompareMode", 1i32).unwrap();
        assert_eq!(to_i32(&d.get("CompareMode").unwrap()).unwrap(), 1);
        d.call("Add", &[VARIANT::from("a"), VARIANT::from(12i32)]).unwrap();
        d.call("Add", &[VARIANT::from("b"), VARIANT::from("texte")]).unwrap();
        assert_eq!(to_i32(&d.get("Count").unwrap()).unwrap(), 2);
        assert_eq!(to_i32(&d.call("Item", &[VARIANT::from("a")]).unwrap()).unwrap(), 12);
        assert_eq!(to_string(&d.call("Item", &[VARIANT::from("b")]).unwrap()).unwrap(), "texte");
        // Erreur : nom inconnu.
        assert!(d.get("Nimporte").is_err());
    }
}
